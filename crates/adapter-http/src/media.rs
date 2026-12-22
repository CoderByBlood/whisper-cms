//! The answers that are files, whole or in part (specs/018-server-runtime contracts/http.md).

use std::ops::Range;

use application::serving::MediaFile;
use domain::media::MediaType;
use hyper::body::Bytes;
use hyper::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_SECURITY_POLICY,
    CONTENT_TYPE, ETAG, HeaderValue,
};
use hyper::{Response, StatusCode};

use crate::ingress::Admitted;
use crate::pages::{NO_CACHE, Page, answer, short};
use crate::range::{Part, names, part};
use crate::respond::Outcome;

/// What a browser may do with a file that could run script: show it, with its own styles, in an
/// origin of its own.
const SANDBOX: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox";

/// For the address of one version of a file, which never gives another: a browser may keep it for a year.
const LASTING: &str = "public, max-age=31536000, immutable";

/// How a file is answered.
pub(crate) struct Delivery {
    /// What is recorded of it.
    pub(crate) outcome: Outcome,
    /// The answer, without the file's bytes.
    pub(crate) answer: Page,
    /// The bytes of the file to send after it, if any.
    pub(crate) bytes: Option<Range<u64>>,
}

/// How `file` is answered to what `asking` wants of it. Its version is the blob's id, so it
/// changes exactly when the file does. `lasting` tells that the address names that version.
pub(crate) fn deliver(
    file: &MediaFile,
    media_type: MediaType,
    lasting: bool,
    asking: &Admitted,
) -> Delivery {
    let kept = if lasting { LASTING } else { NO_CACHE };
    let tag = format!("\"{}\"", file.blob);
    if names(asking.known().iter().map(String::as_str), &tag) {
        let mut answer = answer(
            StatusCode::NOT_MODIFIED,
            Bytes::new(),
            &[(CACHE_CONTROL, kept)],
        );
        answer.headers_mut().remove(CONTENT_LENGTH);
        set_tag(&mut answer, &tag);
        return Delivery {
            outcome: Outcome::NotModified,
            answer,
            bytes: None,
        };
    }
    // A part of another version would not fit the part the visitor has.
    let part = asking
        .range()
        .filter(|_| asking.range_of().is_none_or(|version| version == tag))
        .map_or(Part::Whole, |range| part(range, file.size));
    match part {
        Part::Whole => {
            let answer = found(StatusCode::OK, media_type, (&tag, kept), file.size);
            delivery(Outcome::Media, answer, 0..file.size)
        }
        Part::Bytes(bytes) => {
            let length = bytes.end.saturating_sub(bytes.start);
            let mut answer = found(
                StatusCode::PARTIAL_CONTENT,
                media_type,
                (&tag, kept),
                length,
            );
            let last = bytes.end.saturating_sub(1);
            let range = format!("bytes {}-{last}/{}", bytes.start, file.size);
            answer.headers_mut().insert(CONTENT_RANGE, written(&range));
            delivery(Outcome::Partial, answer, bytes)
        }
        Part::Outside => {
            let mut answer = short(
                StatusCode::RANGE_NOT_SATISFIABLE,
                NO_CACHE,
                "Range not satisfiable",
                "The file does not have the part that was asked for.",
            );
            let size = written(&format!("bytes */{}", file.size));
            answer.headers_mut().insert(CONTENT_RANGE, size);
            Delivery {
                outcome: Outcome::BadRange,
                answer,
                bytes: None,
            }
        }
    }
}

/// An answer that the `bytes` of the file follow, unless there are none.
fn delivery(outcome: Outcome, answer: Page, bytes: Range<u64>) -> Delivery {
    Delivery {
        outcome,
        answer,
        bytes: Some(bytes).filter(|bytes| !bytes.is_empty()),
    }
}

/// The head of an answer with `length` bytes of a file, of the version `tag`, which may be `kept`.
fn found(
    status: StatusCode,
    media_type: MediaType,
    (tag, kept): (&str, &'static str),
    length: u64,
) -> Page {
    let mut answer = answer(
        status,
        Bytes::new(),
        &[
            (CONTENT_TYPE, media_type.name()),
            (ACCEPT_RANGES, "bytes"),
            (CACHE_CONTROL, kept),
        ],
    );
    if media_type.runs_script() {
        answer
            .headers_mut()
            .insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(SANDBOX));
    }
    answer
        .headers_mut()
        .insert(CONTENT_LENGTH, HeaderValue::from(length));
    set_tag(&mut answer, tag);
    answer
}

/// Names the file's version.
fn set_tag(answer: &mut Response<Bytes>, tag: &str) {
    answer.headers_mut().insert(ETAG, written(tag));
}

/// `text`, of digits, letters, and spaces, as a header's value.
fn written(text: &str) -> HeaderValue {
    HeaderValue::from_str(text).unwrap_or(HeaderValue::from_static(""))
}
