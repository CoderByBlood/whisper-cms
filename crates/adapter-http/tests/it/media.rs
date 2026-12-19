//! Contract tests of delivering files (specs/018-server-runtime contracts/http.md, FR-016, FR-017).

use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::media::{MediaPath, MediaType};
use proptest::prelude::*;
use testkit::fakes::FakeAnswers;

use crate::support::Running;

const TEXT: &[u8] = b"0123456789";
const SANDBOX: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox";

/// The type of a file named `name`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn type_of(name: &str) -> MediaType {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let request = RequestPath::parse(&format!("/media/{name}"), &base).unwrap();
    MediaPath::of(&request).unwrap().media_type()
}

fn site() -> Running {
    Running::new(
        FakeAnswers::default()
            .with_file("/t", TEXT, type_of("a.txt"))
            .with_file("/empty", b"", type_of("a.css"))
            .with_file("/a.svg", b"<svg/>", type_of("a.svg")),
    )
}

#[test]
fn a_file_is_delivered_with_its_type_version_and_length() {
    let site = site();
    let reply = site.get("/t");
    assert_eq!((reply.status, reply.body.as_slice()), (200, TEXT));
    let tag = reply.header("etag").unwrap();
    assert!(
        tag.len() > 40 && tag.starts_with('"') && tag.ends_with('"'),
        "{tag}"
    );
    for (name, value) in [
        ("content-type", "text/plain; charset=utf-8"),
        ("content-length", "10"),
        ("accept-ranges", "bytes"),
        ("cache-control", "no-cache"),
        ("x-content-type-options", "nosniff"),
    ] {
        assert_eq!(reply.header(name), Some(value), "{name}");
    }
    assert_eq!(reply.header("content-security-policy"), None);

    let head = site.ask("HEAD", "/t", &["Range: bytes=0-1"]);
    let without = |reply: &testkit::http::Reply| {
        let mut headers = reply.headers.clone();
        headers.retain(|(name, _)| name != "date");
        headers
    };
    assert_eq!(head.status, 200);
    assert_eq!(without(&head), without(&reply));

    let empty = site.get("/empty");
    assert_eq!((empty.status, empty.body.len()), (200, 0));
    assert_eq!(empty.header("content-length"), Some("0"));
}

#[test]
fn a_file_that_could_run_script_gets_an_origin_of_its_own() {
    let site = site();
    for headers in [&[][..], &["Range: bytes=0-0"][..]] {
        let reply = site.ask("GET", "/a.svg", headers);
        assert_eq!(reply.header("content-security-policy"), Some(SANDBOX));
    }
}

#[test]
fn an_unchanged_file_is_not_sent_again() {
    let site = site();
    let tag = site.get("/t").header("etag").unwrap().to_owned();
    for header in [
        format!("If-None-Match: {tag}"),
        format!("If-None-Match: W/{tag}"),
        format!("If-None-Match: \"other\" , {tag}"),
        format!("If-None-Match: \"other\"\r\nIf-None-Match: {tag}"),
        "If-None-Match: *".to_owned(),
    ] {
        for method in ["GET", "HEAD"] {
            let reply = site.ask(method, "/t", &[&header, "Range: bytes=0-1"]);
            assert_eq!((reply.status, reply.body.len()), (304, 0), "{header}");
            assert_eq!(reply.header("etag"), Some(tag.as_str()));
            assert_eq!(reply.header("cache-control"), Some("no-cache"));
            assert_eq!(reply.header("content-length"), None);
        }
    }
    for other in ["\"other\"", "", "other", &tag[1..]] {
        let reply = site.ask("GET", "/t", &[&format!("If-None-Match: {other}")]);
        assert_eq!(reply.status, 200, "{other}");
    }
}

#[test]
fn a_part_is_sent_when_one_is_asked_for() {
    let site = site();
    for (range, part, content) in [
        ("bytes=0-3", "0-3", "0123"),
        ("bytes=4-", "4-9", "456789"),
        ("bytes=-3", "7-9", "789"),
        ("bytes=-99", "0-9", "0123456789"),
        ("bytes=8-99", "8-9", "89"),
        ("bytes=9-18446744073709551615", "9-9", "9"),
        ("bytes=9-99999999999999999999999", "9-9", "9"),
        ("Bytes = 2-2 ", "2-2", "2"),
    ] {
        let reply = site.ask("GET", "/t", &[&format!("Range: {range}")]);
        assert_eq!(
            (reply.status, reply.text().as_str()),
            (206, content),
            "{range}"
        );
        let written = format!("bytes {part}/10");
        assert_eq!(reply.header("content-range"), Some(written.as_str()));
        assert_eq!(reply.header("accept-ranges"), Some("bytes"));
    }
    for (path, range) in [
        ("/t", "10-"),
        ("/t", "99999999999999999999999-"),
        ("/t", "-0"),
        ("/empty", "0-"),
        ("/empty", "-1"),
    ] {
        let reply = site.ask("GET", path, &[&format!("Range: bytes={range}")]);
        assert_eq!(reply.status, 416, "{range}");
        let outside = if path == "/t" {
            "bytes */10"
        } else {
            "bytes */0"
        };
        assert_eq!(reply.header("content-range"), Some(outside));
    }
    for ignored in [
        "bytes=0-1,3-4",
        "bytes=3-1",
        "bytes=-",
        "bytes=a-b",
        "bytes=+1-2",
        "lines=0-1",
        "bytes",
        "bytes=1",
    ] {
        let reply = site.ask("GET", "/t", &[&format!("Range: {ignored}")]);
        assert_eq!((reply.status, reply.body.len()), (200, 10), "{ignored}");
    }
}

#[test]
fn a_part_of_another_version_is_not_mixed_in() {
    let site = site();
    let tag = site.get("/t").header("etag").unwrap().to_owned();
    let with = |version: &str| {
        let header = format!("If-Range: {version}");
        site.ask("GET", "/t", &["Range: bytes=0-1", &header]).status
    };
    assert_eq!(with(&tag), 206);
    for other in [
        "\"other\"",
        &format!("W/{tag}"),
        "Sat, 19 Dec 2026 10:00:00 GMT",
    ] {
        assert_eq!(with(other), 200, "{other}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// Any part of a file of several pieces is exactly those bytes of it.
    #[test]
    fn any_part_is_those_bytes(first in 0_usize..200_100, length in 1_usize..200_000) {
        let file: Vec<u8> = (0_u32..200_000).flat_map(|n| n.to_le_bytes().into_iter().take(1)).collect();
        let site = Running::new(FakeAnswers::default().with_file("/f", &file, MediaType::UNKNOWN));
        let last = first + length - 1;
        let reply = site.ask("GET", "/f", &[&format!("Range: bytes={first}-{last}")]);
        match file.get(first..) {
            Some(rest) if !rest.is_empty() => {
                prop_assert_eq!(reply.status, 206);
                prop_assert_eq!(&reply.body, &rest[..length.min(rest.len())]);
            }
            _ => prop_assert_eq!(reply.status, 416),
        }
    }
}
