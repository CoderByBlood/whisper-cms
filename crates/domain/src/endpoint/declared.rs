//! What a manifest declares of a plugin's endpoints (contracts/configuration.md, *Manifest*).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{EndpointName, EndpointPath, HeaderName, SeenHeader};
use crate::configuration::InvalidValue;
use crate::extension::ShownText;
use crate::policy::ExtensionId;
use crate::proof::{Form, ProofKind, ProofNeed, SecretLabel};
use crate::secrets::SecretName;

/// The method of an endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EndpointMethod {
    /// `GET`, which also answers `HEAD`: something is read.
    Get,
    /// `POST`: a message is received.
    Post,
}

impl EndpointMethod {
    /// Every method there is.
    pub const ALL: [Self; 2] = [Self::Get, Self::Post];

    /// The method as manifests and HTTP write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }

    /// The methods of HTTP that it answers.
    #[must_use]
    pub const fn answers(self) -> &'static [&'static str] {
        match self {
            Self::Get => &["GET", "HEAD"],
            Self::Post => &["POST"],
        }
    }

    /// The method that a manifest names `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }
}

impl fmt::Display for EndpointMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The most bytes of a message that an endpoint takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageLimit(usize);

impl MessageLimit {
    /// The most that an endpoint may take: 1 MiB.
    pub const MAX: usize = 1 << 20;
    /// What an endpoint takes that says nothing about it: 64 KiB.
    pub const STANDARD: Self = Self(64 << 10);
    /// What an endpoint takes that only is read from.
    pub const NONE: Self = Self(0);

    /// Checks a limit.
    ///
    /// ```
    /// use domain::endpoint::MessageLimit;
    ///
    /// assert_eq!(MessageLimit::new(16_384).map(MessageLimit::bytes), Ok(16_384));
    /// assert!(MessageLimit::new(0).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for less than 1 and more than [`Self::MAX`].
    pub fn new(bytes: i64) -> Result<Self, InvalidValue> {
        usize::try_from(bytes)
            .ok()
            .filter(|bytes| (1..=Self::MAX).contains(bytes))
            .map(Self)
            .ok_or(InvalidValue::Malformed {
                reason: "must be a number of bytes from 1 to 1048576",
            })
    }

    /// The bytes.
    #[must_use]
    pub const fn bytes(self) -> usize {
        self.0
    }
}

/// How a proof is asked for, as a manifest writes it, before it is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WrittenProof<'a> {
    /// The form of a signature.
    pub signature: Option<&'a str>,
    /// The header of a token.
    pub token: Option<&'a str>,
    /// The name of the secret.
    pub secret: Option<&'a str>,
}

/// An endpoint as a manifest or a project writes it, before it is checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrittenEndpoint<'a> {
    /// The method.
    pub method: Option<&'a str>,
    /// The path.
    pub path: Option<&'a str>,
    /// What it is for.
    pub description: Option<&'a str>,
    /// The headers that it asks to be given.
    pub headers: Vec<&'a str>,
    /// The most bytes of a message.
    pub largest_message: Option<i64>,
    /// The proof that it needs.
    pub proof: Option<WrittenProof<'a>>,
}

/// A field of an endpoint in a manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EndpointField {
    /// `method`.
    Method,
    /// `path`.
    Path,
    /// `description`.
    Description,
    /// `headers`.
    Headers,
    /// `largest_message`.
    LargestMessage,
    /// `proof`.
    Proof,
}

impl EndpointField {
    /// Every field, in the order in which a manifest is written.
    pub const ALL: [Self; 6] = [
        Self::Method,
        Self::Path,
        Self::Description,
        Self::Headers,
        Self::LargestMessage,
        Self::Proof,
    ];

    /// Its key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Method => "method",
            Self::Path => "path",
            Self::Description => "description",
            Self::Headers => "headers",
            Self::LargestMessage => "largest_message",
            Self::Proof => "proof",
        }
    }
}

/// Why an endpoint cannot be declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointProblem {
    /// Where.
    pub at: EndpointField,
    /// What is wrong.
    pub error: InvalidValue,
}

impl EndpointProblem {
    const fn new(at: EndpointField, error: InvalidValue) -> Self {
        Self { at, error }
    }

    const fn says(at: EndpointField, reason: &'static str) -> Self {
        Self::new(at, InvalidValue::Malformed { reason })
    }
}

impl fmt::Display for EndpointProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` {}", self.at.as_str(), self.error)
    }
}

/// An endpoint that a plugin declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    method: EndpointMethod,
    path: EndpointPath,
    description: Option<ShownText>,
    headers: BTreeSet<SeenHeader>,
    limit: MessageLimit,
    proof: Option<ProofNeed>,
}

impl Endpoint {
    /// The most headers that an endpoint may ask for.
    pub const HEADERS: usize = 20;

    /// Checks an endpoint.
    ///
    /// ```
    /// use domain::endpoint::{Endpoint, WrittenEndpoint, WrittenProof};
    ///
    /// let written = WrittenEndpoint {
    ///     method: Some("POST"),
    ///     path: Some("orders/{number}/paid"),
    ///     proof: Some(WrittenProof {
    ///         signature: Some("stripe"),
    ///         secret: Some("signing"),
    ///         ..WrittenProof::default()
    ///     }),
    ///     ..WrittenEndpoint::default()
    /// };
    /// assert_eq!(Endpoint::read(&written).map(|one| one.limit().bytes()), Ok(65_536));
    /// let read = WrittenEndpoint { method: Some("GET"), ..written };
    /// assert!(Endpoint::read(&read).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// Every problem, at most one of each field, in the order of [`EndpointField::ALL`]: a method
    /// or path that is missing or wrong, a description that cannot be shown, more than
    /// [`Self::HEADERS`] headers, one that no plugin sees or that is the endpoint's own token, a
    /// limit that is not one or is of a `GET`, and a proof that is not one, or a signature of a
    /// `GET`.
    pub fn read(written: &WrittenEndpoint<'_>) -> Result<Self, Vec<EndpointProblem>> {
        let method = method(written.method);
        let reads = method == Ok(EndpointMethod::Get);
        let path = written
            .path
            .ok_or_else(|| EndpointProblem::says(EndpointField::Path, "is missing"))
            .and_then(|path| {
                EndpointPath::parse(path)
                    .map_err(|error| EndpointProblem::new(EndpointField::Path, error))
            });
        let description = written
            .description
            .map(|text| ShownText::new(text, ShownText::DESCRIPTION))
            .transpose()
            .map_err(|error| EndpointProblem::new(EndpointField::Description, error));
        let limit = limit(written.largest_message, reads);
        let proof = written.proof.map(|proof| need(proof, reads)).transpose();
        let headers = headers(
            &written.headers,
            written.proof.and_then(|proof| proof.token),
        );
        match (method, path, description, headers, limit, proof) {
            (Ok(method), Ok(path), Ok(description), Ok(headers), Ok(limit), Ok(proof)) => {
                Ok(Self {
                    method,
                    path,
                    description,
                    headers,
                    limit,
                    proof,
                })
            }
            (method, path, description, headers, limit, proof) => Err([
                method.err(),
                path.err(),
                description.err(),
                headers.err(),
                limit.err(),
                proof.err(),
            ]
            .into_iter()
            .flatten()
            .collect()),
        }
    }

    /// Its method.
    #[must_use]
    pub const fn method(&self) -> EndpointMethod {
        self.method
    }

    /// Its path below the plugin's address.
    #[must_use]
    pub const fn path(&self) -> &EndpointPath {
        &self.path
    }

    /// What it is for, for people.
    #[must_use]
    pub const fn description(&self) -> Option<&ShownText> {
        self.description.as_ref()
    }

    /// The headers that its handler is given, if a request has them.
    #[must_use]
    pub const fn headers(&self) -> &BTreeSet<SeenHeader> {
        &self.headers
    }

    /// The most bytes of a message; [`MessageLimit::NONE`] for a `GET`.
    #[must_use]
    pub const fn limit(&self) -> MessageLimit {
        self.limit
    }

    /// The proof without which its handler does not run.
    #[must_use]
    pub const fn proof(&self) -> Option<&ProofNeed> {
        self.proof.as_ref()
    }

    /// Whether a request could be to it and to `another`.
    fn shares(&self, another: &Self) -> bool {
        self.method == another.method && self.path.overlaps(&another.path)
    }
}

/// Reads the method of an endpoint.
fn method(written: Option<&str>) -> Result<EndpointMethod, EndpointProblem> {
    written
        .and_then(EndpointMethod::named)
        .ok_or(EndpointProblem::says(
            EndpointField::Method,
            "must be `GET` or `POST`",
        ))
}

/// Reads the most bytes of a message of an endpoint, which `reads` when it is a `GET`.
fn limit(written: Option<i64>, reads: bool) -> Result<MessageLimit, EndpointProblem> {
    let at = EndpointField::LargestMessage;
    match written {
        Some(_) if reads => Err(EndpointProblem::says(
            at,
            "is only for `POST`, as a `GET` has no message",
        )),
        Some(bytes) => MessageLimit::new(bytes).map_err(|error| EndpointProblem::new(at, error)),
        None if reads => Ok(MessageLimit::NONE),
        None => Ok(MessageLimit::STANDARD),
    }
}

/// Reads the headers that an endpoint asks for, whose own token is in the header `token`.
fn headers(written: &[&str], token: Option<&str>) -> Result<BTreeSet<SeenHeader>, EndpointProblem> {
    let at = EndpointField::Headers;
    let headers = written
        .iter()
        .map(|name| SeenHeader::new(name))
        .collect::<Result<BTreeSet<_>, _>>()
        .map_err(|error| EndpointProblem::new(at, error))?;
    let own =
        |header: &SeenHeader| token.is_some_and(|own| own.eq_ignore_ascii_case(header.as_str()));
    if written.len() > Endpoint::HEADERS {
        let max = Endpoint::HEADERS;
        Err(EndpointProblem::new(at, InvalidValue::TooMany { max }))
    } else if headers.iter().any(own) {
        Err(EndpointProblem::says(
            at,
            "must not have the header of the endpoint's own token",
        ))
    } else {
        Ok(headers)
    }
}

/// Reads the proof that an endpoint needs, which `reads` when it is a `GET`.
fn need(written: WrittenProof<'_>, reads: bool) -> Result<ProofNeed, EndpointProblem> {
    let says = |reason| EndpointProblem::says(EndpointField::Proof, reason);
    let wrong = |error| EndpointProblem::new(EndpointField::Proof, error);
    let secret = written
        .secret
        .ok_or(says("needs `secret`, the name of the secret"))?;
    let secret = SecretLabel::new(secret).map_err(wrong)?;
    let by = match (written.signature, written.token) {
        (Some(_), None) if reads => {
            return Err(says(
                "may be a signature only for `POST`, as a `GET` has no message",
            ));
        }
        (Some(form), None) => ProofKind::Signature(Form::named(form).ok_or(says(
            "must have as `signature` one of `github`, `forgejo`, `stripe`, `shopify`, `slack`, \
             and `standard-webhooks`",
        ))?),
        (None, Some(header)) => ProofKind::Token(HeaderName::new(header).map_err(wrong)?),
        _ => return Err(says("must have either `signature` or `token`")),
    };
    Ok(ProofNeed { by, secret })
}

/// Why endpoints cannot be declared together.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Conflict {
    /// There are more than [`Endpoints::MAX`].
    #[error("a plugin may have at most {} endpoints", Endpoints::MAX)]
    TooMany,
    /// Two of them have the same method, and there is an address that is both's.
    #[error("the endpoint `{name}` has some of the addresses of `{first}`, with the same method")]
    Overlap {
        /// The later one, in the order of the names.
        name: EndpointName,
        /// The first one.
        first: EndpointName,
    },
}

/// How an endpoint of a new version of a plugin differs from what was there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndpointChange {
    /// It is new.
    Added,
    /// It has the name of one that was different.
    Changed,
    /// Anybody can send messages where a proof was needed before.
    Unproven,
    /// It is gone.
    Removed,
}

impl EndpointChange {
    /// The stable name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Unproven => "unproven",
            Self::Removed => "removed",
        }
    }
}

/// The endpoints of a plugin. The number of each is its place in the order of the names, from 0,
/// which the host passes to `whispercms_endpoint`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Endpoints(BTreeMap<EndpointName, Endpoint>);

impl Endpoints {
    /// The most endpoints of a plugin.
    pub const MAX: usize = 50;

    /// Checks the endpoints of a plugin together.
    ///
    /// # Errors
    ///
    /// [`Conflict::TooMany`], or [`Conflict::Overlap`] of each with the first before it that it has
    /// an address in common with.
    pub fn new(endpoints: BTreeMap<EndpointName, Endpoint>) -> Result<Self, Vec<Conflict>> {
        if endpoints.len() > Self::MAX {
            return Err(vec![Conflict::TooMany]);
        }
        let conflicts = endpoints
            .iter()
            .enumerate()
            .filter_map(|(at, (name, one))| {
                let mut before = endpoints.iter().take(at);
                let (first, _) = before.find(|(_, first)| first.shares(one))?;
                Some(Conflict::Overlap {
                    name: name.clone(),
                    first: first.clone(),
                })
            });
        let conflicts: Vec<_> = conflicts.collect();
        if conflicts.is_empty() {
            Ok(Self(endpoints))
        } else {
            Err(conflicts)
        }
    }

    /// The endpoints, in the order of their numbers.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<EndpointName, Endpoint> {
        &self.0
    }

    /// How these differ from those of the version `before`, in the order of their names.
    #[must_use]
    pub fn changes(&self, before: &Self) -> Vec<(EndpointName, EndpointChange)> {
        let change = |name: &EndpointName| {
            let (old, new) = (before.0.get(name), self.0.get(name));
            let Some(new) = new else {
                return Some(EndpointChange::Removed);
            };
            // Another name does not hide it.
            let mut proven = before.0.values().filter(|old| old.proof.is_some());
            let was =
                old.is_some_and(|old| old.proof.is_some()) || proven.any(|old| old.shares(new));
            match old {
                _ if was && new.proof.is_none() => Some(EndpointChange::Unproven),
                None => Some(EndpointChange::Added),
                Some(old) if old != new => Some(EndpointChange::Changed),
                Some(_) => None,
            }
        };
        let names: BTreeSet<_> = before.0.keys().chain(self.0.keys()).collect();
        let names = names.into_iter();
        names
            .filter_map(|name| Some((name.clone(), change(name)?)))
            .collect()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The names of the secrets that these endpoints of the plugin `id` need, by what the plugin
    /// calls them.
    ///
    /// # Errors
    ///
    /// The first whose name would be too long, and why, as [`SecretName::of_plugin`].
    pub fn secrets(
        &self,
        id: &ExtensionId,
    ) -> Result<BTreeMap<SecretLabel, SecretName>, (EndpointName, InvalidValue)> {
        self.0
            .iter()
            .filter_map(|(name, one)| one.proof.as_ref().map(|need| (name, &need.secret)))
            .map(|(name, label)| {
                SecretName::of_plugin(id, label)
                    .map(|secret| (label.clone(), secret))
                    .map_err(|error| (name.clone(), error))
            })
            .collect()
    }
}
