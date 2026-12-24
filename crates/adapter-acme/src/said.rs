//! What the authority says, in the words of `application`.

use std::error::Error as _;
use std::hash::{DefaultHasher, Hash, Hasher};

use application::certificates::AuthorityError;
use domain::certificate::CertificatePair;
use instant_acme::{Error, Problem, SuggestedWindow};
use jiff::Timestamp;

/// What comes before a kind of problem (RFC 8555, section 6.7).
const KIND: &str = "urn:ietf:params:acme:error:";

/// What Let's Encrypt writes before the time from which it may be asked again. The same time is in a header,
/// which the library does not pass on.
const RETRY_AFTER: &str = "retry after ";

/// What the library writes before why a proxy opened no tunnel. It has no type for it that others can name.
const TUNNEL: &str = "tunnel error: ";

/// The error for an answer that cannot be used for `reason`.
pub(crate) fn unusable(reason: &str) -> AuthorityError {
    AuthorityError::Invalid {
        reason: reason.to_owned(),
    }
}

/// What `error` means. None of its texts holds a key or an account.
pub(crate) fn said(error: &Error) -> AuthorityError {
    match error {
        Error::Api(problem) if is(problem, "accountDoesNotExist") => AuthorityError::UnknownAccount,
        Error::Api(problem) => {
            let reason = text(problem);
            AuthorityError::Refused {
                not_before: not_before(&reason),
                reason,
            }
        }
        Error::Hyper(_) | Error::Other(_) | Error::Http(_) | Error::InvalidUri(_) => {
            let reason = causes(error);
            match reason.split_once(TUNNEL) {
                Some((_, reason)) => AuthorityError::Proxy {
                    reason: reason.to_owned(),
                },
                None => AuthorityError::Unreachable { reason },
            }
        }
        error => unusable(&error.to_string()),
    }
}

/// Whether `problem` is of `kind`.
pub(crate) fn is(problem: &Problem, kind: &str) -> bool {
    problem
        .r#type
        .as_deref()
        .and_then(|named| named.strip_prefix(KIND))
        == Some(kind)
}

/// What `problem` says, without anything that a terminal would act on.
pub(crate) fn text(problem: &Problem) -> String {
    let text = problem.detail.as_deref().or(problem.r#type.as_deref());
    text.unwrap_or("it gives no reason")
        .chars()
        .filter(|c| !c.is_control())
        .take(500)
        .collect()
}

/// `error` with its causes: the first only says that something failed.
fn causes(error: &Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text = format!("{text}: {error}");
        cause = error.source();
    }
    text
}

/// The time after which the authority may be asked again, if `reason` says so, such as
/// `retry after 2026-12-19 20:05:00 UTC`.
fn not_before(reason: &str) -> Option<Timestamp> {
    reason
        .split_once(RETRY_AFTER)
        .and_then(|(_, rest)| rest.get(..19))
        .and_then(|time| format!("{time}Z").parse().ok())
}

/// A moment in `window`, always the same for `pair` and another for other certificates, so that not everyone
/// comes at once (RFC 9773, section 4.2).
pub(crate) fn moment(window: &SuggestedWindow, pair: &CertificatePair) -> Option<Timestamp> {
    let (start, end) = (window.start.unix_timestamp(), window.end.unix_timestamp());
    let length = u64::try_from(end.saturating_sub(start)).unwrap_or_default();
    let mut hasher = DefaultHasher::new();
    pair.chain().hash(&mut hasher);
    let after = hasher.finish() % length.max(1);
    i64::try_from(after)
        .ok()
        .and_then(|after| Timestamp::from_second(start.saturating_add(after)).ok())
}
