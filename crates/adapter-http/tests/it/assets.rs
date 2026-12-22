//! Contract tests of delivering a theme's assets (specs/025-theme-runtime contracts/http.md, FR-024,
//! FR-025). At an address without the version of the file, they are as media is.

use domain::media::MediaType;
use testkit::fakes::FakeAnswers;

use crate::support::Running;

const LASTING: &str = "public, max-age=31536000, immutable";

#[test]
fn an_asset_at_the_address_of_its_version_is_kept_for_a_year() {
    let css = MediaType::of_asset("site.css").unwrap();
    let svg = MediaType::of_asset("a.svg").unwrap();
    let site = Running::new(
        FakeAnswers::default()
            .with_lasting_file("/assets/site.css", b"0123456789", css)
            .with_lasting_file("/assets/a.svg", b"<svg/>", svg),
    );
    let whole = site.get("/assets/site.css");
    assert_eq!(
        (whole.status, whole.body.as_slice()),
        (200, &b"0123456789"[..])
    );
    assert_eq!(
        whole.header("content-type"),
        Some("text/css; charset=utf-8")
    );
    let tag = format!("If-None-Match: {}", whole.header("etag").unwrap());
    for (headers, status, bytes) in [
        (&[][..], 200, 10),
        (&["Range: bytes=2-4"][..], 206, 3),
        (&[tag.as_str()][..], 304, 0),
    ] {
        let reply = site.ask("GET", "/assets/site.css", headers);
        assert_eq!((reply.status, reply.body.len()), (status, bytes));
        assert_eq!(reply.header("cache-control"), Some(LASTING), "{status}");
        assert_eq!(reply.header("etag"), whole.header("etag"));
    }
    // A part that is not there is not kept.
    let outside = site.ask("GET", "/assets/site.css", &["Range: bytes=99-"]);
    assert_eq!(outside.status, 416);
    assert_eq!(outside.header("cache-control"), Some("no-cache"));
    // One that could run script does so in an origin of its own, as media does.
    let picture = site.get("/assets/a.svg");
    let policy = picture.header("content-security-policy").unwrap();
    assert!(policy.ends_with("; sandbox"), "{policy}");
}
