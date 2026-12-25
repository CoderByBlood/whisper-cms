//! The pages of a site, from its theme or built in (specs/025-theme-runtime contracts/http.md,
//! research R7 and R11).

use std::cell::OnceCell;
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

/// The head of `page`, for as many bytes as it has, and no body.
fn of(page: &SitePage) -> Page {
    // The status was checked with the page, and a header holds only what one can.
    let status = StatusCode::from_u16(page.status).unwrap_or(StatusCode::OK);
    let headers = page.sent_headers().filter_map(|(name, value)| {
        let value = HeaderValue::from_str(value).ok();
        value.map(|value| (HeaderName::from_static(name), value))
    });
    let mut answer = answer(status, Bytes::new(), &[]);
    let all = answer.headers_mut();
    all.insert(CONTENT_LENGTH, HeaderValue::from(page.html.len()));
    // Those with the same name are sent beside each other.
    headers.for_each(|(name, value)| {
        all.append(name, value);
    });
    answer
}

/// The head of the answer that is a `page` of the theme or a feed, or that says to who asked `asking` that
/// they have it. Only the built-in feed has no route here.
pub(crate) fn themed(page: &SitePage, asking: &Admitted) -> (Outcome, Page) {
    let tag = format!("\"{}\"", Digest::of(page.html.as_bytes()));
    let mut whole = of(page);
    let tagged = HeaderValue::from_str(&tag).ok();
    whole
        .headers_mut()
        .extend(tagged.map(|value| (ETAG, value)));
    let outcome = if page.route.is_some() {
        Outcome::Page
    } else {
        Outcome::BuiltIn
    };
    let known = asking.known().iter().map(String::as_str);
    if whole.status() != StatusCode::OK || !names(known, &tag) {
        return (outcome, whole);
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
    let mut whole = of(&page);
    let never = HeaderValue::from_static(NO_STORE);
    whole.headers_mut().insert(CACHE_CONTROL, never);
    (Outcome::BuiltIn, whole.map(|_| page.html.into()))
}

/// A page of the theme, or a feed, that can still be changed, and its head once someone was told of it.
pub(crate) struct Pending {
    page: SitePage,
    told: OnceCell<(Outcome, Page)>,
}

impl Pending {
    pub(crate) const fn new(page: SitePage) -> Self {
        Self {
            page,
            told: OnceCell::new(),
        }
    }

    /// The head of the answer as it is now, for who asked `asking`.
    pub(crate) fn told(&self, asking: &Admitted) -> &Page {
        let (_, page) = self.told.get_or_init(|| themed(&self.page, asking));
        page
    }

    /// What `change` gives, which may add to the page.
    pub(crate) fn change<R>(&mut self, change: impl FnOnce(&mut SitePage) -> R) -> R {
        let size = |page: &SitePage| (page.html.len(), page.added.len());
        let before = size(&self.page);
        let result = change(&mut self.page);
        if size(&self.page) != before {
            self.told.take();
        }
        result
    }

    /// The answer to who asked `asking`: from now on, nothing changes it.
    pub(crate) fn finish(mut self, asking: &Admitted) -> (Outcome, Page) {
        let told = self.told.take();
        let (outcome, head) = told.unwrap_or_else(|| themed(&self.page, asking));
        let body = if outcome == Outcome::NotModified {
            Bytes::new()
        } else {
            self.page.html.into()
        };
        (outcome, head.map(|_| body))
    }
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
