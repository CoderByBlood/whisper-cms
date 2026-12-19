//! The answers that are not files: short pages, redirects, and the server's health
//! (specs/018-server-runtime contracts/http.md). None tells more than it has to.

use hyper::body::Bytes;
use hyper::header::{
    ALLOW, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderName,
    HeaderValue, LOCATION, X_CONTENT_TYPE_OPTIONS,
};
use hyper::{Response, StatusCode};

/// An answer whose body is all there.
pub(crate) type Page = Response<Bytes>;

/// Never kept.
const NO_STORE: &str = "no-store";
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

/// The answer where visitors see something, until a theme can show it.
pub(crate) fn no_theme() -> Page {
    short(
        StatusCode::SERVICE_UNAVAILABLE,
        NO_STORE,
        "No theme installed",
        "This site has no theme installed yet.",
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
