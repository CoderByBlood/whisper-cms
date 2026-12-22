//! The pages of a site, from its theme or built in (specs/025-theme-runtime contracts/http.md,
//! research R7 and R11).

use std::sync::Arc;

use application::themes::SitePage;
use domain::extension::Digest;
use hyper::StatusCode;
use hyper::body::Bytes;
use hyper::header::{
    CACHE_CONTROL, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, ETAG, HeaderName, HeaderValue, VARY,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::ingress::Admitted;
use crate::pages::{NO_STORE, Page, answer};
use crate::range::names;
use crate::respond::Outcome;

/// The headers that an answer without the page repeats.
const REPEATED: [HeaderName; 4] = [ETAG, CACHE_CONTROL, CONTENT_SECURITY_POLICY, VARY];

/// The head of `page`, with its bytes.
fn of(page: SitePage) -> Page {
    // The status was checked with the page, and a header holds only what one can.
    let status = StatusCode::from_u16(page.status).unwrap_or(StatusCode::OK);
    let headers: Vec<(HeaderName, HeaderValue)> = page
        .sent_headers()
        .filter_map(|(name, value)| {
            let value = HeaderValue::from_str(value).ok();
            value.map(|value| (HeaderName::from_static(name), value))
        })
        .collect();
    let mut answer = answer(status, page.html.into(), &[]);
    answer.headers_mut().extend(headers);
    answer
}

/// The answer that is a `page` of the theme, or that says to who asked `asking` that they have it.
pub(crate) fn themed(page: SitePage, asking: &Admitted) -> (Outcome, Page) {
    let tag = format!("\"{}\"", Digest::of(page.html.as_bytes()));
    let mut whole = of(page);
    let tagged = HeaderValue::from_str(&tag).ok();
    whole
        .headers_mut()
        .extend(tagged.map(|value| (ETAG, value)));
    let known = asking.known().iter().map(String::as_str);
    if whole.status() != StatusCode::OK || !names(known, &tag) {
        return (Outcome::Page, whole);
    }
    let mut unchanged = answer(StatusCode::NOT_MODIFIED, Bytes::new(), &[]);
    let headers = unchanged.headers_mut();
    headers.remove(CONTENT_LENGTH);
    for name in REPEATED {
        for value in whole.headers().get_all(&name) {
            headers.append(name.clone(), value.clone());
        }
    }
    (Outcome::NotModified, unchanged)
}

/// The answer that is a built-in `page`. Nobody keeps it, so that the theme's is seen as soon as there
/// is one.
pub(crate) fn built_in(page: SitePage) -> (Outcome, Page) {
    let mut whole = of(page);
    let never = HeaderValue::from_static(NO_STORE);
    whole.headers_mut().insert(CACHE_CONTROL, never);
    (Outcome::BuiltIn, whole)
}

/// The memory that pages may take while they are sent. Others wait, so that visitors who read slowly
/// cannot fill it.
pub(crate) struct Room {
    bytes: Arc<Semaphore>,
    all: usize,
}

/// A page's bytes, and the room they take until nothing uses them.
struct Held {
    bytes: Bytes,
    _room: Option<OwnedSemaphorePermit>,
}

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

impl Room {
    /// Room for `all` bytes.
    pub(crate) fn new(all: usize) -> Self {
        Self {
            bytes: Arc::new(Semaphore::new(all)),
            all,
        }
    }

    /// The same `bytes` once there is room for them, which they take until they are dropped. What is
    /// larger than all of it waits for all of it.
    pub(crate) async fn take(&self, bytes: Bytes) -> Bytes {
        if bytes.is_empty() {
            return bytes;
        }
        let size = u32::try_from(bytes.len().min(self.all)).unwrap_or(u32::MAX);
        let room = Arc::clone(&self.bytes).acquire_many_owned(size).await.ok();
        Bytes::from_owner(Held { bytes, _room: room })
    }
}
