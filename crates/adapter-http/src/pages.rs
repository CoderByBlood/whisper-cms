//! The answers that are not files: short pages, redirects, and the server's health
//! (specs/018-server-runtime contracts/http.md). None tells more than it has to.

use std::time::Duration;

use domain::proposal::ErrorStatus;
use hyper::body::Bytes;
use hyper::header::{
    ALLOW, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderName,
    HeaderValue, LOCATION, RETRY_AFTER, WWW_AUTHENTICATE, X_CONTENT_TYPE_OPTIONS,
};
use hyper::{Response, StatusCode};

/// An answer whose body is all there.
pub(crate) type Page = Response<Bytes>;

/// Never kept.
pub(crate) const NO_STORE: &str = "no-store";
/// Kept, but asked for again each time.
pub(crate) const NO_CACHE: &str = "no-cache";

/// An answer of `status` with `body`, the `headers`, its length, and the header that stops browsers
/// from guessing another type.
pub(crate) fn answer(
    status: StatusCode,
    body: Bytes,
    headers: &[(HeaderName, &'static str)],
) -> Page {
    let length = HeaderValue::from(body.len());
    let mut answer = Response::new(body);
    *answer.status_mut() = status;
    let fields = answer.headers_mut();
    fields.insert(CONTENT_LENGTH, length);
    fields.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    for (name, value) in headers {
        fields.insert(name, HeaderValue::from_static(value));
    }
    answer
}

/// A short page that says `title` and `text`, which hold no markup.
pub(crate) fn short(status: StatusCode, cache: &'static str, title: &str, text: &str) -> Page {
    let page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n\
         <title>{title}</title>\n<h1>{title}</h1>\n<p>{text}</p>\n</html>\n"
    );
    answer(
        status,
        page.into(),
        &[
            (CONTENT_TYPE, "text/html; charset=utf-8"),
            (CONTENT_SECURITY_POLICY, "default-src 'none'"),
            (CACHE_CONTROL, cache),
        ],
    )
}

/// The server's health: well until it is `finishing`.
pub(crate) fn health(finishing: bool) -> Page {
    let (status, text) = if finishing {
        (StatusCode::SERVICE_UNAVAILABLE, "unhealthy")
    } else {
        (StatusCode::OK, "healthy")
    };
    answer(
        status,
        Bytes::from_static(text.as_bytes()),
        &[
            (CONTENT_TYPE, "text/plain; charset=utf-8"),
            (CACHE_CONTROL, NO_STORE),
        ],
    )
}

/// `page`, which says to ask again after `wait`.
fn after(mut page: Page, wait: Duration) -> Page {
    // Rounded up, so that asking after it succeeds.
    let rest = u64::from(wait.subsec_nanos() > 0);
    let seconds = wait.as_secs().saturating_add(rest);
    page.headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(seconds));
    page
}

/// The answer to a visitor who has asked too often, and may ask again after `wait`.
pub(crate) fn rate_limited(wait: Duration) -> Page {
    let page = short(
        StatusCode::TOO_MANY_REQUESTS,
        NO_STORE,
        "Too many requests",
        "You have asked for too much in a short time. Please wait a moment.",
    );
    after(page, wait)
}

/// The answer to a request that is not written correctly, as `text` says.
pub(crate) fn bad_request(text: &str) -> Page {
    short(StatusCode::BAD_REQUEST, NO_STORE, "Bad request", text)
}

/// The answer to an address longer than any here.
pub(crate) fn address_too_long() -> Page {
    short(
        StatusCode::URI_TOO_LONG,
        NO_STORE,
        "Address too long",
        "This address is longer than any address here.",
    )
}

/// The answer to a request with a body larger than any that is needed here.
pub(crate) fn body_too_large() -> Page {
    short(
        StatusCode::PAYLOAD_TOO_LARGE,
        NO_STORE,
        "Request too large",
        "This request sends more than is accepted here.",
    )
}

/// An answer that is in its headers alone.
pub(crate) fn nothing() -> Page {
    let mut page = answer(
        StatusCode::NO_CONTENT,
        Bytes::new(),
        &[(CACHE_CONTROL, NO_STORE)],
    );
    page.headers_mut().remove(CONTENT_LENGTH);
    page
}

/// The answer to a notice that was taken, which says nothing more.
pub(crate) fn taken() -> Page {
    answer(
        StatusCode::ACCEPTED,
        Bytes::new(),
        &[(CACHE_CONTROL, NO_STORE)],
    )
}

/// The answer to a method that nothing here has.
pub(crate) fn bad_method() -> Page {
    let mut page = short(
        StatusCode::METHOD_NOT_ALLOWED,
        NO_STORE,
        "Method not allowed",
        "This address can only be read.",
    );
    page.headers_mut()
        .insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
    page
}

/// The answer to a method that none of the endpoints at an address has, which have `methods`.
pub(crate) fn other_method(methods: &str) -> Page {
    let mut page = short(
        StatusCode::METHOD_NOT_ALLOWED,
        NO_STORE,
        "Method not allowed",
        "This address is asked in another way.",
    );
    let methods = HeaderValue::from_str(methods).ok();
    page.headers_mut()
        .extend(methods.map(|methods| (ALLOW, methods)));
    page
}

/// The answer to a request without the right proof, always the same, whatever is wrong with it.
pub(crate) fn unproven() -> Page {
    let mut page = short(
        StatusCode::UNAUTHORIZED,
        NO_STORE,
        "Not accepted",
        "This request does not prove who sent it.",
    );
    page.headers_mut()
        .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Proof"));
    page
}

/// The answer to a message that did not arrive in time.
pub(crate) fn message_too_slow() -> Page {
    short(
        StatusCode::REQUEST_TIMEOUT,
        NO_STORE,
        "Request took too long",
        "This request did not arrive in time.",
    )
}

/// The answer to a request that nothing can answer now. It may be sent again after `wait`, if that is
/// known.
pub(crate) fn not_now(wait: Option<Duration>) -> Page {
    let page = short(
        StatusCode::SERVICE_UNAVAILABLE,
        NO_STORE,
        "Not available now",
        "This request cannot be answered at the moment. Please try again later.",
    );
    match wait {
        Some(wait) => after(page, wait),
        None => page,
    }
}

/// The answer to an address that no site can have.
pub(crate) fn malformed() -> Page {
    short(
        StatusCode::BAD_REQUEST,
        NO_CACHE,
        "Bad request",
        "This address is not written correctly.",
    )
}

/// The answer where visitors see nothing, always the same, whatever the reason.
pub(crate) fn not_found() -> Page {
    short(
        StatusCode::NOT_FOUND,
        NO_CACHE,
        "Not found",
        "There is nothing at this address.",
    )
}

/// The answer at an address of the theme's own, which may be asked again after `wait`.
pub(crate) fn unavailable(wait: Duration) -> Page {
    let page = short(
        StatusCode::SERVICE_UNAVAILABLE,
        NO_STORE,
        "Not available now",
        "This page cannot be shown at the moment. Please try again later.",
    );
    after(page, wait)
}

/// The answer to a search while too many others are searching, which may be asked again after `wait`.
pub(crate) fn search_busy(wait: Duration) -> Page {
    let page = short(
        StatusCode::SERVICE_UNAVAILABLE,
        NO_STORE,
        "Too many searches",
        "Many people are searching at the moment. Please try again in a moment.",
    );
    after(page, wait)
}

/// The answer to a request for a feed while too many others are asked for, which may be asked for again
/// after `wait`.
pub(crate) fn feed_busy(wait: Duration) -> Page {
    let page = short(
        StatusCode::SERVICE_UNAVAILABLE,
        NO_STORE,
        "Too many feeds",
        "Many readers are asking for feeds at the moment. Please try again in a moment.",
    );
    after(page, wait)
}

/// The answer to a crawler that asks for the sitemap while it is written, which may ask again after
/// `wait`.
pub(crate) fn unwritten(wait: Duration) -> Page {
    let page = short(
        StatusCode::SERVICE_UNAVAILABLE,
        NO_STORE,
        "Not ready",
        "The sitemap is being written. Please try again in a moment.",
    );
    after(page, wait)
}

/// The answer where a plugin says that a feed has only this `status`, which readers understand by it.
pub(crate) fn no_feed(status: ErrorStatus) -> Page {
    let status = StatusCode::from_u16(status.get()).unwrap_or(StatusCode::NOT_FOUND);
    short(
        status,
        NO_CACHE,
        "No feed",
        "There is no feed at this address.",
    )
}

/// The answer to a request that failed, with the `reference` that the log has too.
pub(crate) fn failed(reference: &str) -> Page {
    short(
        StatusCode::INTERNAL_SERVER_ERROR,
        NO_STORE,
        "Internal error",
        &format!("Something went wrong. Reference: {reference}"),
    )
}

/// The answer to a request for a host that is not the site's.
pub(crate) fn misdirected() -> Page {
    short(
        StatusCode::MISDIRECTED_REQUEST,
        NO_STORE,
        "Misdirected request",
        "This server has no site with this name.",
    )
}

/// The answer to a request with more headers than any that is needed here.
pub(crate) fn too_many_headers() -> Page {
    short(
        StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
        NO_STORE,
        "Request too large",
        "This request has more headers than are accepted here.",
    )
}

/// The answer to an authority that looks for a proof, which is `text`.
pub(crate) fn proof(text: String) -> Page {
    answer(
        StatusCode::OK,
        text.into(),
        &[
            (CONTENT_TYPE, "application/octet-stream"),
            (CACHE_CONTROL, NO_STORE),
        ],
    )
}

/// The answer at an address that has moved to `location`, which is made of the site's own address and
/// one that was asked for, and so fits into a header. What was `sent` there is sent again, which other
/// redirects do not ask for.
pub(crate) fn moved(location: &str, sent: bool) -> Page {
    let status = if sent {
        StatusCode::PERMANENT_REDIRECT
    } else {
        StatusCode::MOVED_PERMANENTLY
    };
    let mut page = short(
        status,
        "max-age=3600",
        "Moved",
        "This page is at the address of the site.",
    );
    let location = HeaderValue::from_bytes(location.as_bytes()).ok();
    page.headers_mut()
        .extend(location.map(|location| (LOCATION, location)));
    page
}

/// A redirect to `location`, or why it cannot be one.
pub(crate) fn redirect(location: &str, permanent: bool) -> Result<Page, String> {
    let (status, cache) = if permanent {
        (StatusCode::MOVED_PERMANENTLY, "max-age=3600")
    } else {
        (StatusCode::FOUND, NO_CACHE)
    };
    HeaderValue::from_bytes(location.as_bytes())
        .map(|location| {
            let mut answer = answer(status, Bytes::new(), &[(CACHE_CONTROL, cache)]);
            answer.headers_mut().insert(LOCATION, location);
            answer
        })
        .map_err(|_| "a redirect leads to an address that a header cannot hold".to_owned())
}
