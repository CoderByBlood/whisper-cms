//! Contract tests of the files for crawlers (specs/038-sitemaps-discovery contracts/http.md).

use std::num::NonZeroU32;
use std::time::Duration;

use application::discovery::{RobotsFile, StoredFile};
use application::serving::{Answer, TextFile};
use domain::configuration::Fingerprint;
use domain::content::ContentKind;
use domain::discovery::{Section, SitemapFile};
use testkit::fakes::FakeAnswers;

use crate::support::Running;

const SITEMAP: &str = "<?xml version=\"1.0\"?><urlset/>";
const ROBOTS: &str = "User-agent: *\n";

fn robots() -> Answer {
    Answer::Text(TextFile::Robots(RobotsFile {
        tag: Fingerprint::of(ROBOTS.as_bytes()),
        text: ROBOTS.to_owned(),
    }))
}

/// The first part of the posts.
fn posts() -> SitemapFile {
    SitemapFile::Part {
        section: Section::Items(ContentKind::Post),
        number: NonZeroU32::MIN,
    }
}

/// A text of several pieces.
fn large() -> String {
    "<url/>\n".repeat(50_000)
}

fn site() -> Running {
    let retry = Duration::from_secs(10);
    let answers = FakeAnswers::default()
        .with_sitemap("/sitemap.xml", SitemapFile::Whole, Some(SITEMAP))
        .with_sitemap("/large.xml", posts(), Some(&large()))
        .with_sitemap("/gone.xml", SitemapFile::Whole, None)
        .with("/robots.txt", robots())
        .with("/later.xml", Answer::Unwritten { retry });
    Running::new(answers)
}

#[test]
fn each_file_has_its_type_version_and_length() {
    let site = site();
    for (path, media_type, body) in [
        ("/sitemap.xml", "application/xml; charset=utf-8", SITEMAP),
        ("/robots.txt", "text/plain; charset=utf-8", ROBOTS),
    ] {
        let reply = site.get(path);
        assert_eq!((reply.status, reply.text().as_str()), (200, body), "{path}");
        let length = body.len().to_string();
        for (name, value) in [
            ("content-type", media_type),
            ("content-length", length.as_str()),
            ("cache-control", "no-cache"),
            ("x-content-type-options", "nosniff"),
        ] {
            assert_eq!(reply.header(name), Some(value), "{path} {name}");
        }
        let tag = reply.header("etag").unwrap().to_owned();
        assert!(tag.starts_with('"') && tag.ends_with('"'), "{tag}");

        let head = site.ask("HEAD", path, &[]);
        assert_eq!((head.status, head.body.len()), (200, 0));
        for name in ["content-type", "content-length", "etag", "cache-control"] {
            assert_eq!(head.header(name), reply.header(name), "{path} {name}");
        }

        for method in ["GET", "HEAD"] {
            for known in [tag.clone(), format!("W/{tag}"), "*".to_owned()] {
                let same = site.ask(method, path, &[&format!("If-None-Match: {known}")]);
                assert_eq!((same.status, same.body.len()), (304, 0), "{known}");
                assert_eq!(same.header("etag"), Some(tag.as_str()));
                assert_eq!(same.header("cache-control"), Some("no-cache"));
                assert_eq!(same.header("content-length"), None);
            }
        }
        let other = site.ask("GET", path, &["If-None-Match: \"other\""]);
        assert_eq!((other.status, other.text().as_str()), (200, body));

        let post = site.ask("POST", path, &["Content-Length: 0"]);
        assert_eq!(post.status, 405);
        // A part is not given: the file is small.
        let part = site.ask("GET", path, &["Range: bytes=0-1"]);
        assert_eq!((part.status, part.text().as_str()), (200, body));
    }
}

#[test]
fn a_large_file_is_sent_whole() {
    let site = site();
    let reply = site.get("/large.xml");
    assert_eq!(reply.header("content-length"), Some("350000"));
    assert_eq!(reply.text(), large());
}

#[test]
fn a_file_of_a_sitemap_that_was_replaced_is_asked_for_again() {
    let site = site();
    let reply = site.get("/gone.xml");
    assert_eq!(reply.status, 503);
    assert_eq!(reply.header("retry-after"), Some("10"));
    assert_eq!(reply.header("etag"), None);
}

/// Who does not want its text is answered without it: the file is not opened.
#[test]
fn a_file_is_not_opened_for_who_does_not_want_it() {
    let site = site();
    let head = site.ask("HEAD", "/gone.xml", &[]);
    assert_eq!(head.status, 200);
    let known = format!("If-None-Match: {}", head.header("etag").unwrap());
    for method in ["GET", "HEAD"] {
        assert_eq!(site.ask(method, "/gone.xml", &[&known]).status, 304);
    }
}

/// There is always a sitemap when one takes the place of another, so no crawler is sent away for it: neither one
/// whose file was replaced before it was opened, nor one who asked before the moment of the new one.
#[test]
fn a_sitemap_that_takes_the_place_of_another_is_given_at_once() {
    let former = TextFile::Sitemap {
        file: SitemapFile::Whole,
        stored: StoredFile {
            tag: Fingerprint::of(b"the former one"),
            length: 14,
        },
    };
    let retry = Duration::from_secs(10);
    for former in [Answer::Text(former), Answer::Unwritten { retry }] {
        let answers = FakeAnswers::default()
            .with_sitemap("/sitemap.xml", SitemapFile::Whole, Some(SITEMAP))
            .after("/sitemap.xml", former);
        let reply = Running::new(answers).get("/sitemap.xml");
        assert_eq!((reply.status, reply.text()), (200, SITEMAP.to_owned()));
    }
}

#[test]
fn while_it_is_written_a_crawler_is_asked_to_come_back() {
    let site = site();
    for method in ["GET", "HEAD"] {
        let reply = site.ask(method, "/later.xml", &["If-None-Match: *"]);
        assert_eq!(reply.status, 503);
        assert_eq!(reply.header("retry-after"), Some("10"));
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        assert_eq!(reply.header("etag"), None);
    }
    assert!(site.get("/later.xml").text().contains("sitemap"));
}

/// Nothing of why is told, and a file that is shorter than it was is not sent as if it were whole.
#[test]
fn a_file_that_cannot_be_read_is_an_error() {
    let short = TextFile::Sitemap {
        file: SitemapFile::Whole,
        stored: StoredFile {
            tag: Fingerprint::of(SITEMAP.as_bytes()),
            length: SITEMAP.len() as u64 + 1,
        },
    };
    let answers = FakeAnswers::default()
        .with_sitemap("/sitemap.xml", SitemapFile::Whole, Some(SITEMAP))
        .with("/short.xml", Answer::Text(short))
        .with_unreadable_sitemap("/broken.xml", posts());
    let site = Running::new(answers);
    assert_eq!(site.get("/sitemap.xml").status, 200);
    for path in ["/short.xml", "/broken.xml"] {
        let reply = site.get(path);
        assert_eq!(reply.status, 500, "{path}");
        assert_eq!(reply.header("etag"), None);
        assert!(!reply.text().contains("told to fail"));
    }
}
