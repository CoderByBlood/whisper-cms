//! Every request that is answered from the site is driven through its phases once, in order, and
//! finalized after its body (specs/022-event-bus-phases US1, research R9).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::time::Duration;

use application::extensions::SentFacts;
use application::serving::{Answer, FoundItem};
use domain::address::HEALTH_ADDRESS;
use domain::content::ContentKind;
use domain::media::MediaType;
use testkit::fakes::{Driven, FakeAnswers};
use testkit::http::Connection;

use crate::support::Running;

const TEXT: &[u8] = b"0123456789";

/// The longest wait for a request to be finalized.
const WAIT: Duration = Duration::from_secs(20);

fn site() -> Running {
    let item = FoundItem {
        kind: ContentKind::Post,
        address: "/post/".to_owned(),
    };
    Running::new(
        FakeAnswers::default()
            .with("/post/", Answer::NoTheme { item: Some(item) })
            .with(
                "/old/",
                Answer::Redirect {
                    location: "/new/".to_owned(),
                    permanent: true,
                },
            )
            .with_file("/t", TEXT, MediaType::UNKNOWN)
            .with("/missing/", Answer::NotFound)
            .with("/bad/", Answer::Malformed)
            .failing("/damaged/"),
    )
}

/// The phases of request `number`, once it was finalized: what it was observed with, and what was
/// sent.
fn phases(site: &Running, number: usize) -> (Driven, SentFacts) {
    let driven = site.phases.after(number + 1, WAIT);
    let mine = driven.get(4 * number..4 * number + 4).unwrap().to_vec();
    let [observed, proposed, applied, finalized] = <[Driven; 4]>::try_from(mine).unwrap();
    assert_eq!(
        (proposed, applied),
        (Driven::Proposed(number), Driven::Applied(number))
    );
    let Driven::Finalized(finalized, sent) = finalized else {
        panic!("{finalized:?}");
    };
    assert_eq!(finalized, number);
    (observed, sent)
}

#[test]
fn every_answer_drives_each_phase_once_in_order() {
    let site = site();
    let targets = [
        "/post/?a=1",
        "/old/",
        "/t",
        "/missing/",
        "/bad/",
        "/damaged/",
    ];
    for (number, target) in targets.into_iter().enumerate() {
        let reply = site.ask("GET", target, &["User-Agent: Tester", "Cookie: secret=1"]);
        let (observed, sent) = phases(&site, number);
        let Driven::Observed { request, answer } = observed else {
            panic!("{observed:?}");
        };
        let (path, query) = target
            .split_once('?')
            .map_or((target, None), |(p, q)| (p, Some(q)));
        assert_eq!(
            (
                request.method.as_str(),
                request.path.as_str(),
                request.query.as_deref()
            ),
            ("GET", path, query)
        );
        assert!(
            request
                .headers
                .contains(&("user-agent".to_owned(), b"Tester".to_vec()))
        );
        assert_eq!(answer.status, reply.status, "{target}");
        let header = if number == 1 {
            "location"
        } else {
            "content-type"
        };
        let named = answer.headers.iter().any(|(name, _)| name == header);
        assert!(named, "{target}");
        assert_eq!(answer.item.is_some(), number == 0, "{target}");
        assert_eq!(
            (sent.status, sent.bytes, sent.complete),
            (reply.status, reply.body.len() as u64, true),
            "{target}"
        );
        assert!(sent.time < WAIT);
    }
    let statuses: Vec<_> = site
        .phases
        .driven()
        .iter()
        .filter_map(|one| match one {
            Driven::Finalized(_, sent) => Some(sent.status),
            _ => None,
        })
        .collect();
    assert_eq!(statuses.len(), targets.len());
    assert!(statuses.contains(&500) && statuses.contains(&404));
}

#[test]
fn heads_and_parts_report_the_bytes_that_were_written() {
    let site = site();
    let head = site.ask("HEAD", "/t", &[]);
    assert_eq!(head.status, 200);
    let (observed, sent) = phases(&site, 0);
    assert!(matches!(observed, Driven::Observed { request, .. } if request.method == "HEAD"));
    assert_eq!((sent.bytes, sent.complete), (0, true));
    let part = site.ask("GET", "/t", &["Range: bytes=2-4"]);
    assert_eq!((part.status, part.body.as_slice()), (206, &b"234"[..]));
    let (_, sent) = phases(&site, 1);
    assert_eq!((sent.status, sent.bytes, sent.complete), (206, 3, true));
}

#[test]
fn a_body_that_is_not_read_to_its_end_is_finalized_as_incomplete() {
    let large = vec![7; 32 << 20];
    let site = Running::new(FakeAnswers::default().with_file("/large", &large, MediaType::UNKNOWN));
    let mut connection = Connection::open(site.address).unwrap();
    connection
        .send("GET /large HTTP/1.1\r\nHost: example.com\r\n\r\n")
        .unwrap();
    assert_eq!(connection.head().unwrap().status, 200);
    let _ = connection.bytes(1_000).unwrap();
    drop(connection);
    let (_, sent) = phases(&site, 0);
    assert!(
        !sent.complete && sent.bytes < large.len() as u64,
        "{sent:?}"
    );
}

#[test]
fn a_file_that_ends_too_early_is_finalized_as_incomplete() {
    let file = vec![7; 200_000];
    let site = Running::new(FakeAnswers::default().with_cut_file(
        "/cut",
        &file,
        150_000,
        MediaType::UNKNOWN,
    ));
    let mut connection = site.asking("/cut");
    assert_eq!(connection.head().unwrap().status, 200);
    let _ = connection.rest();
    let (_, sent) = phases(&site, 0);
    assert!(!sent.complete && sent.bytes <= 150_000, "{sent:?}");
}

#[test]
fn refused_requests_and_health_drive_nothing() {
    let site = site();
    assert_eq!(site.ask("POST", "/t", &[]).status, 405);
    assert_eq!(site.get(HEALTH_ADDRESS).status, 200);
    assert_eq!(site.ask("GET", "/t", &["Host: a b"]).status, 400);
    assert_eq!(site.get("/t").status, 200);
    let driven = site.phases.after(1, WAIT);
    assert_eq!(driven.len(), 4, "{driven:?}");
    assert!(matches!(&driven[0], Driven::Observed { request, .. } if request.path == "/t"));
}
