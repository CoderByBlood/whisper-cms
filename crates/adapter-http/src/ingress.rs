//! The ingress controller: the one way into the server (specs/019-ingress-controller). It decides
//! whether a request is admitted before anything is looked up for it, in one fixed order
//! (contracts/http.md), and which headers for other websites its answer gets.
//!
//! The code that answers takes only [`Admitted`], which nothing but this module can make, so no
//! address can be reached around the checks.

mod check;
mod cors;
mod visitors;

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use domain::address::HEALTH_ADDRESS;
use domain::configuration::BaseAddress;
use domain::endpoint::{EndpointTable, Found};
use domain::ingress::{CorsRules, RateLimit, TrustedProxies, Visitor, VisitorAddress};
use domain::serving_way::{HostName, HostRole, SiteHosts};
use hyper::body::Body;
use hyper::header::{
    AsHeaderName, HeaderMap, HeaderName, HeaderValue, IF_NONE_MATCH, IF_RANGE, RANGE,
    STRICT_TRANSPORT_SECURITY,
};
use hyper::{Method, Request};

use crate::notice::Receiving;
use crate::pages::{self, Page};
use crate::plain;
use crate::respond::Outcome;
use crate::server::{Limits, Port};
use check::Against;
use cors::Sharing;
use visitors::{Allowances, Connections, Shares};
pub(crate) use visitors::{Forgetting, Place, Preparing, Share};

/// Where proxies say whom they pass a request on for.
const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");

/// For how long browsers come back over HTTPS only.
const ONE_YEAR: HeaderValue = HeaderValue::from_static("max-age=31536000");

/// Tells search engines what to do with an answer.
pub(crate) const X_ROBOTS_TAG: HeaderName = HeaderName::from_static("x-robots-tag");

/// Not to list an answer, and not to follow its links.
const NOTHING: HeaderValue = HeaderValue::from_static("noindex, nofollow");

/// What the ingress controller goes by, of one site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IngressRules {
    /// How often one visitor may ask; `None` for no limit.
    pub rate_limit: Option<RateLimit>,
    /// Which other websites may read the answers.
    pub cors: CorsRules,
    /// The base address of the site, below which the paths of `cors` are.
    pub base_address: BaseAddress,
    /// The hosts besides that of the base address, from which visitors are sent there.
    pub additional_hosts: Vec<HostName>,
    /// Whether search engines are asked not to list anything of the site.
    pub kept_out: bool,
}

/// How a request asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Get,
    Head,
    Other,
}

impl Way {
    fn of(method: &Method) -> Self {
        match *method {
            Method::GET => Self::Get,
            Method::HEAD => Self::Head,
            _ => Self::Other,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Head => "head",
            Self::Other => "other",
        }
    }
}

/// What a request that passed every check asks for. Unless it is for the server's own addresses, its other headers
/// have no effect, and its body is not read.
pub(crate) struct Admitted {
    /// Whether only the head of the answer is wanted.
    head_only: bool,
    path: String,
    query: Option<String>,
    known: Vec<String>,
    range: Option<String>,
    range_of: Option<String>,
}

impl Admitted {
    /// The request, which the checks have found to be a `GET` or `HEAD`, or for an endpoint.
    fn of<B>(request: &Request<B>, way: Way) -> Self {
        let head_only = way == Way::Head;
        Self {
            head_only,
            path: request.uri().path().to_owned(),
            query: request.uri().query().map(str::to_owned),
            known: values(request, IF_NONE_MATCH),
            // The standard defines parts for `GET` only.
            range: values(request, RANGE).pop().filter(|_| !head_only),
            range_of: values(request, IF_RANGE).pop(),
        }
    }

    pub(crate) const fn head_only(&self) -> bool {
        self.head_only
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    /// The versions of a file that the visitor has: the values of `If-None-Match`.
    pub(crate) fn known(&self) -> &[String] {
        &self.known
    }

    /// The part of a file that is wanted.
    pub(crate) fn range(&self) -> Option<&str> {
        self.range.as_deref()
    }

    /// The version that the part must be of.
    pub(crate) fn range_of(&self) -> Option<&str> {
        self.range_of.as_deref()
    }
}

/// The values of `name` that are text, in order.
fn values<B>(request: &Request<B>, name: impl AsHeaderName) -> Vec<String> {
    request
        .headers()
        .get_all(name)
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect()
}

/// Why a request is answered without asking the site.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Refusal {
    /// The visitor has used their allowance up, and may ask again after this time.
    RateLimited(Duration),
    BadHost,
    RepeatedHeader,
    AddressTooLong,
    BodyTooLarge,
    /// Not a refusal, but a browser's question whether another website may ask.
    Preflight,
    BadMethod,
    /// The endpoints there have these methods.
    OtherMethod(String),
    /// Nothing is at this address of the server.
    Nothing,
    /// The host is not the site's.
    Misdirected,
    TooManyHeaders,
}

impl Refusal {
    const fn outcome(&self) -> Outcome {
        match self {
            Self::RateLimited(_) => Outcome::RateLimited,
            Self::BadHost => Outcome::BadHost,
            Self::RepeatedHeader => Outcome::RepeatedHeader,
            Self::AddressTooLong => Outcome::AddressTooLong,
            Self::BodyTooLarge => Outcome::BodyTooLarge,
            Self::Preflight => Outcome::Preflight,
            Self::BadMethod | Self::OtherMethod(_) => Outcome::BadMethod,
            Self::Nothing => Outcome::NotFound,
            Self::Misdirected => Outcome::Misdirected,
            Self::TooManyHeaders => Outcome::HeadTooLarge,
        }
    }

    fn page(self) -> Page {
        match self {
            Self::RateLimited(wait) => pages::rate_limited(wait),
            Self::BadHost => pages::bad_request("The request does not name one valid host."),
            Self::RepeatedHeader => {
                pages::bad_request("The request has a header twice that it may have once.")
            }
            Self::AddressTooLong => pages::address_too_long(),
            Self::BodyTooLarge => pages::body_too_large(),
            Self::Preflight => pages::nothing(),
            Self::BadMethod => pages::bad_method(),
            Self::OtherMethod(methods) => pages::other_method(&methods),
            Self::Nothing => pages::not_found(),
            Self::Misdirected => pages::misdirected(),
            Self::TooManyHeaders => pages::too_many_headers(),
        }
    }
}

/// What was decided of a request.
pub(crate) struct Decided<'a> {
    pub(crate) way: Way,
    /// Whether it has a body. Unless that is read, its connection cannot be used again.
    pub(crate) has_body: bool,
    /// What its answer tells browsers.
    pub(crate) telling: Telling,
    /// Whose share of the server it is answered with, if that is known.
    pub(crate) visitor: Option<VisitorAddress>,
    /// The request, or its answer when it is not admitted.
    pub(crate) admitted: Result<Admitted, (Outcome, Page)>,
    /// Who answers it when it is admitted.
    pub(crate) goal: Goal<'a>,
}

/// Who answers a request.
pub(crate) enum Goal<'a> {
    Site,
    /// The handler of this endpoint.
    Endpoint(Found<'a>),
    /// What takes notices.
    Notice(&'a Receiving),
}

/// What the answer to one request tells browsers besides itself.
pub(crate) struct Telling {
    /// About other websites.
    sharing: Option<Sharing>,
    /// Whether to come back over HTTPS only.
    encrypted_only: bool,
    /// Whether search engines are not to list it.
    kept_out: bool,
}

impl Telling {
    /// Adds it to the `headers` of the answer.
    pub(crate) fn tell(self, headers: &mut HeaderMap) {
        if self.encrypted_only {
            headers.insert(STRICT_TRANSPORT_SECURITY, ONE_YEAR);
        }
        if let Some(sharing) = self.sharing {
            sharing.tell(headers);
        }
        if self.kept_out {
            // Beside what a theme or a plugin says: of several, search engines follow each.
            headers.append(X_ROBOTS_TAG, NOTHING);
        }
    }
}

/// The ingress controller of one server: what stays when the site and its rules are exchanged.
pub(crate) struct Ingress {
    /// The machines whose word about the visitor is taken.
    trusted_proxies: TrustedProxies,
    address_bytes: usize,
    body_bytes: u64,
    allowances: Arc<Allowances>,
    connections: Arc<Connections>,
    shares: Arc<Shares>,
    /// Interior mutability: whether the operator was told, by whichever request came first, that a
    /// trusted proxy does not say whom it passes requests on for.
    warned: AtomicBool,
}

impl Ingress {
    pub(crate) fn new(trusted_proxies: TrustedProxies, limits: &Limits) -> Self {
        Self {
            trusted_proxies,
            address_bytes: limits.address_bytes,
            body_bytes: limits.body_bytes,
            allowances: Arc::new(Allowances::new(limits.visitors)),
            connections: Arc::new(Connections::new(limits.visitor_connections)),
            shares: Arc::new(Shares::new(
                limits.visitor_answers,
                limits.visitor_unfinished,
            )),
            warned: AtomicBool::new(false),
        }
    }

    /// A place for a connection from `peer` to `port`, held as long as it is open; or why there is none:
    /// the port is not for that machine, or that visitor has as many as one may. A trusted proxy has
    /// one for every visitor, so it may have any number.
    pub(crate) fn place(&self, peer: IpAddr, port: &Port) -> Result<Place, &'static str> {
        let trusted = self.trusted_proxies.trusts(peer);
        let welcome = match port {
            Port::Plain { proxies } => (trusted && *proxies) || peer.to_canonical().is_loopback(),
            Port::Encrypted { .. } | Port::Redirect { .. } => true,
        };
        welcome.then_some(()).ok_or("not_a_proxy").and_then(|()| {
            if trusted {
                Ok(Place::unlimited())
            } else {
                Connections::place(&self.connections, VisitorAddress::of(peer)).ok_or("too_many")
            }
        })
    }

    /// Waits until `visitor` may begin another answer.
    pub(crate) async fn share(&self, visitor: VisitorAddress) -> Share {
        Shares::take(&self.shares, visitor).await
    }

    /// What has to be done from time to time.
    pub(crate) fn forgetting(&self) -> Forgetting {
        Forgetting::of(&self.allowances)
    }

    /// Decides by the `rules` of a site with these `hosts` whether `request`, which came from the machine `peer` to `port`,
    /// is admitted, where there are these `endpoints`, on a server that may be `receiving` notices.
    pub(crate) fn decide<'a, B: Body>(
        &self,
        (rules, hosts): (&IngressRules, &SiteHosts),
        (peer, port): (IpAddr, &Port),
        (endpoints, receiving): (&'a EndpointTable, Option<&'a Receiving>),
        request: &Request<B>,
    ) -> Decided<'a> {
        let way = Way::of(request.method());
        let visitor = self.visitor(peer, request);
        let against = Against {
            address_bytes: self.address_bytes,
            body_bytes: self.body_bytes,
            port,
            hosts,
            endpoints,
            receiving,
        };
        let checked = self
            .within_allowance(rules.rate_limit, visitor)
            .and_then(|()| check::check(request, way, &against));
        let base = &rules.base_address;
        let preflight = matches!(checked, Err(Refusal::Preflight));
        let redirects = matches!(port, Port::Redirect { .. });
        let telling = Telling {
            sharing: (!redirects).then(|| Sharing::of(&rules.cors, base, request, preflight)),
            encrypted_only: !redirects && base.is_encrypted(),
            kept_out: rules.kept_out,
        };
        let (checked, goal) = match checked {
            Ok((role, goal)) => (Ok(role), goal),
            Err(refusal) => (Err(refusal), Goal::Site),
        };
        Decided {
            way,
            goal,
            has_body: !request.body().is_end_stream(),
            telling,
            visitor,
            admitted: match (checked, port) {
                (Err(refusal), _) => Err((refusal.outcome(), refusal.page())),
                (Ok(_), Port::Redirect { certificates }) => {
                    Err(plain::answer(request, certificates, base))
                }
                (Ok(HostRole::Additional), _) if request.uri().path() != HEALTH_ADDRESS => {
                    Err((Outcome::OtherHost, plain::to_site(request, base)))
                }
                (Ok(_), _) => Ok(Admitted::of(request, way)),
            },
        }
    }

    /// Uses one request of the allowance of `visitor`, if there is a `limit`.
    fn within_allowance(
        &self,
        limit: Option<RateLimit>,
        visitor: Option<VisitorAddress>,
    ) -> Result<(), Refusal> {
        limit.zip(visitor).map_or(Ok(()), |(limit, visitor)| {
            let admitted = self.allowances.admit(limit, visitor);
            admitted.map_err(Refusal::RateLimited)
        })
    }

    /// Who sent `request`, which came from the machine `peer`; `None` when a trusted proxy does not say,
    /// and at the health address, for which nobody is limited.
    fn visitor<B>(&self, peer: IpAddr, request: &Request<B>) -> Option<VisitorAddress> {
        if request.uri().path() == HEALTH_ADDRESS {
            return None;
        }
        let stated: Vec<&str> = request
            .headers()
            .get_all(X_FORWARDED_FOR)
            .iter()
            // One that is not text is an entry that cannot be read.
            .map(|line| line.to_str().unwrap_or_default())
            .collect();
        match self.trusted_proxies.visitor(peer, &stated) {
            Visitor::Known(visitor) => Some(visitor),
            Visitor::Unknown => {
                if !self.warned.swap(true, Ordering::Relaxed) {
                    tracing::warn!(
                        "a trusted proxy does not say for whom it passes a request on, so visitors \
                         are not limited; set it up to send X-Forwarded-For, or leave it out of \
                         server.trusted_proxies"
                    );
                }
                None
            }
        }
    }
}
