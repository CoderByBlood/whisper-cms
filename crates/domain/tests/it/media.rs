//! Contract tests for `domain::media` (specs/018-server-runtime data-model.md `MediaPath`,
//! `MediaType`; research R7).

use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::media::{MediaPath, MediaType};
use proptest::prelude::*;

/// The file `request` asks for on a site at `base`.
fn file(request: &str, base: &str) -> Option<MediaPath> {
    let base = BaseAddress::parse(base).ok()?;
    MediaPath::of(&RequestPath::parse(request, &base).ok()?)
}

const ROOT: &str = "https://example.com/";

#[test]
fn an_address_below_media_names_a_file_of_the_repository() {
    for (request, base, path) in [
        ("/media/soup.jpg", ROOT, "media/soup.jpg"),
        ("/media/2026/a/b.pdf?v=2", ROOT, "media/2026/a/b.pdf"),
        (
            "/media/caf%C3%A9%20au%20lait.png",
            ROOT,
            "media/café au lait.png",
        ),
        ("/media/cafe%CC%81.png", ROOT, "media/café.png"),
        ("/media/README", ROOT, "media/README"),
        (
            "/blog/media/x.gif",
            "https://example.com/blog/",
            "media/x.gif",
        ),
    ] {
        let found = file(request, base);
        assert_eq!(found.as_ref().map(ToString::to_string), Some(path.into()));
        assert_eq!(
            found.map(|f| f.path().as_str().to_owned()),
            Some(path.into())
        );
    }
}

#[test]
fn other_addresses_name_no_file() {
    for request in [
        "/",
        "/media",
        "/media/",
        "/media/soup.jpg/",
        "/Media/soup.jpg",
        "/content/posts/hello.md",
        "/media/.gitattributes",
        "/media/.git/config",
        "/media/2026/.hidden/soup.jpg",
        // Names that mean another file on another platform.
        "/media/soup.jpg.",
        "/media/a%5Cb.jpg",
        "/media/c:x.jpg",
    ] {
        assert_eq!(file(request, ROOT), None, "{request}");
    }
}

fn type_of(name: &str) -> Option<MediaType> {
    file(&format!("/media/{name}"), ROOT).map(|path| path.media_type())
}

#[test]
fn the_extension_gives_the_type_in_any_case() {
    for (name, expected) in [
        ("a.jpg", "image/jpeg"),
        ("a.JPEG", "image/jpeg"),
        ("a.min.css", "text/css; charset=utf-8"),
        ("a.tar.gz", "application/gzip"),
        ("a.webm", "video/webm"),
        ("a.mp4", "video/mp4"),
        ("a.mp3", "audio/mpeg"),
        ("a.woff2", "font/woff2"),
        ("a.pdf", "application/pdf"),
        ("a.txt", "text/plain; charset=utf-8"),
        ("a.exe", "application/octet-stream"),
        ("jpg", "application/octet-stream"),
        ("a.jpg.unknown", "application/octet-stream"),
        ("folder.png/file", "application/octet-stream"),
    ] {
        assert_eq!(type_of(name).map(|t| t.name()), Some(expected), "{name}");
    }
}

#[test]
fn only_types_a_browser_runs_script_in_are_marked() {
    for name in [
        "a.html", "a.htm", "a.xhtml", "a.xht", "a.svg", "a.SVG", "a.xml", "a.xsl", "a.xslt",
        "a.rss", "a.atom",
    ] {
        assert_eq!(type_of(name).map(|t| t.runs_script()), Some(true), "{name}");
    }
    for name in [
        "a.jpg", "a.pdf", "a.js", "a.css", "a.json", "a.mp4", "a.bin",
    ] {
        assert_eq!(
            type_of(name).map(|t| t.runs_script()),
            Some(false),
            "{name}"
        );
    }
}

proptest! {
    /// Whatever is asked for, a file is below `media/` and none of its parts is hidden.
    #[test]
    fn no_request_names_a_file_outside_media(
        rest in "[a-zA-Z0-9./%_~ é-]{0,40}",
        start in prop_oneof![Just("/media/"), Just("/"), Just("/media/../"), Just("/media/%2e%2e/")],
    ) {
        if let Some(path) = file(&format!("{start}{rest}"), ROOT) {
            let path = path.to_string();
            prop_assert!(path.starts_with("media/"));
            prop_assert!(path.split('/').all(|part| !part.is_empty() && !part.starts_with('.')));
        }
    }
}
