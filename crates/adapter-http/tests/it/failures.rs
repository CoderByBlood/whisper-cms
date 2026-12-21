//! Contract tests of requests that fail (specs/018-server-runtime FR-019).

use application::serving::{Answer, MediaFile};
use domain::media::MediaType;
use domain::repository::BlobId;
use testkit::fakes::FakeAnswers;

use crate::support::Running;

/// The reference on the page `text`.
fn reference(text: &str) -> &str {
    text.split("Reference: ")
        .nth(1)
        .and_then(|rest| rest.split('<').next())
        .unwrap_or_default()
}

#[test]
fn an_error_or_a_panic_ends_one_request_without_saying_why() {
    let missing = Answer::Media {
        file: MediaFile {
            blob: BlobId::from_bytes([3; 20]),
            size: 5,
        },
        media_type: MediaType::UNKNOWN,
    };
    let misdirected = Answer::Redirect {
        location: "/a\nb".to_owned(),
        permanent: true,
    };
    let site = Running::new(
        FakeAnswers::default()
            .failing("/damaged")
            .panicking("/panic")
            .with("/missing", missing)
            .with_cut_file("/cut", b"0123", 3, MediaType::UNKNOWN)
            .with("/misdirected", misdirected)
            .with("/", Answer::NoTheme { item: None }),
    );
    let mut references = Vec::new();
    for path in ["/damaged", "/panic", "/missing", "/cut", "/misdirected"] {
        let reply = site.get(path);
        assert_eq!(reply.status, 500, "{path}");
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        let text = reply.text();
        assert!(!text.contains("fake") && !text.contains("panic"), "{text}");
        references.push(reference(&text).to_owned());
        assert_eq!(
            site.ask("HEAD", path, &[]).status == 500,
            !["/missing", "/cut"].contains(&path)
        );
        assert_eq!(site.get("/").status, 503);
    }
    let (process, first) = references[0].split_once('-').unwrap();
    assert_eq!((process.len(), first), (8, "1"));
    assert!(references.iter().all(|one| one.starts_with(process)));
    references.sort_unstable();
    references.dedup();
    assert_eq!(references.len(), 5);
}

#[test]
fn a_file_that_ends_too_early_ends_the_connection() {
    let file = vec![7; 200_000];
    let site = Running::new(
        FakeAnswers::default()
            .with_cut_file("/cut", &file, 150_000, MediaType::UNKNOWN)
            .with("/", Answer::NoTheme { item: None }),
    );
    let mut connection = site.asking("/cut");
    assert_eq!(connection.head().unwrap().status, 200);
    // So the visitor's browser sees that the file is not complete.
    assert!(connection.rest().unwrap().len() <= 150_000);
    assert_eq!(site.get("/").status, 503);
}
