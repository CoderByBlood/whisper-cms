//! The files for crawlers (specs/038-sitemaps-discovery contracts/http.md).

use application::serving::TextFile;
use hyper::StatusCode;
use hyper::body::Bytes;
use hyper::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HeaderValue};

use crate::ingress::Admitted;
use crate::pages::{NO_CACHE, Page, answer};
use crate::range::names;
use crate::respond::Outcome;

/// How `file` is answered to who asked `asking`: whole, or that they have it. The body of a file of the
/// sitemap is not in it yet, though its length is.
pub(crate) fn deliver(file: &TextFile, asking: &Admitted) -> (Outcome, Page) {
    let (outcome, media_type, tag, length, body) = match file {
        TextFile::Sitemap { stored, .. } => {
            let media_type = "application/xml; charset=utf-8";
            let (tag, length) = (stored.tag, stored.length);
            (Outcome::Sitemap, media_type, tag, length, Bytes::new())
        }
        TextFile::Robots(robots) => {
            let body = Bytes::from(robots.text.clone());
            let media_type = "text/plain; charset=utf-8";
            let length = body.len() as u64;
            (Outcome::Robots, media_type, robots.tag, length, body)
        }
    };
    let tag = format!("\"{tag}\"");
    let known = asking.known().iter().map(String::as_str);
    let (outcome, mut page) = if names(known, &tag) {
        let headers = [(CACHE_CONTROL, NO_CACHE)];
        let mut unchanged = answer(StatusCode::NOT_MODIFIED, Bytes::new(), &headers);
        unchanged.headers_mut().remove(CONTENT_LENGTH);
        (Outcome::NotModified, unchanged)
    } else {
        let headers = [(CONTENT_TYPE, media_type), (CACHE_CONTROL, NO_CACHE)];
        let mut whole = answer(StatusCode::OK, body, &headers);
        whole.headers_mut().insert(CONTENT_LENGTH, length.into());
        (outcome, whole)
    };
    let tag = HeaderValue::from_str(&tag).ok();
    page.headers_mut().extend(tag.map(|tag| (ETAG, tag)));
    (outcome, page)
}
