//! What an answer tells browsers about other websites (specs/019-ingress-controller research R8).

use domain::address::{Address, Malformed, RequestPath};
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRule, CorsRules, Permission};
use hyper::Request;
use hyper::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_MAX_AGE, HeaderMap, HeaderName, HeaderValue,
    ORIGIN, VARY,
};

/// What a permitted website may read besides the body and the headers it always may.
const EXPOSED: (HeaderName, &str) = (
    ACCESS_CONTROL_EXPOSE_HEADERS,
    "Accept-Ranges, Content-Range, ETag, Retry-After",
);

/// What a permitted website may do, and how long a browser may remember it, in seconds.
const PERMITTED: [(HeaderName, &str); 3] = [
    (ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD"),
    (
        ACCESS_CONTROL_ALLOW_HEADERS,
        "If-None-Match, If-Range, Range",
    ),
    (ACCESS_CONTROL_MAX_AGE, "600"),
];

/// What the answer to one request tells browsers about other websites.
pub(crate) struct Sharing {
    /// The origin that may read it.
    permitted: Option<HeaderValue>,
    /// Whether it is different for other origins, so that caches must keep them apart.
    varies: bool,
    /// Whether it answers the question of a browser in advance.
    preflight: bool,
}

impl Sharing {
    /// What `rules`, on a site at `base`, say for `request`.
    pub(super) fn of<B>(
        rules: &CorsRules,
        base: &BaseAddress,
        request: &Request<B>,
        preflight: bool,
    ) -> Self {
        let mut origins = request.headers().get_all(ORIGIN).iter();
        // Several name no one website.
        let origin = origins.next().filter(|_| origins.next().is_none());
        let permission = covering(rules, base, request.uri().path())
            .map(|rule| rule.permits(origin.and_then(|origin| origin.to_str().ok())));
        Self {
            permitted: match permission {
                Some(Permission::Everyone) => Some(HeaderValue::from_static("*")),
                Some(Permission::This) => origin.cloned(),
                Some(Permission::No) | None => None,
            },
            varies: matches!(permission, Some(Permission::This | Permission::No)),
            preflight,
        }
    }

    /// Adds it to the `headers` of the answer.
    pub(crate) fn tell(self, headers: &mut HeaderMap) {
        if self.varies {
            // A page may vary by more.
            headers.append(VARY, HeaderValue::from_static("Origin"));
        }
        if let Some(origin) = self.permitted {
            headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
            let more = if self.preflight {
                &PERMITTED[..]
            } else {
                std::slice::from_ref(&EXPOSED)
            };
            headers.extend(
                more.iter()
                    .map(|(name, value)| (name.clone(), HeaderValue::from_static(value))),
            );
        }
    }
}

/// The rule of `rules` that covers `path`. A path that cannot be read is nowhere in particular, so
/// only a rule for the whole site covers it.
fn covering<'a>(rules: &'a CorsRules, base: &BaseAddress, path: &str) -> Option<&'a CorsRule> {
    if rules.is_empty() {
        return None;
    }
    match RequestPath::parse(path, base) {
        Ok(path) => rules.of(&path.address()),
        Err(Malformed::OutsideBase) => None,
        Err(_) => rules.of(&Address::home()),
    }
}
