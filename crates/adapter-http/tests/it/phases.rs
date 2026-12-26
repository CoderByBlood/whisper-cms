//! Every request that is answered from the site is driven through its phases once, in order, and
//! finalized after its body (specs/022-event-bus-phases US1, research R9).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::time::Duration;

use application::extensions::{AnswerFacts, SentFacts};
use application::serving::{Answer, FoundItem};
use domain::address::HEALTH_ADDRESS;
use domain::content::ContentKind;
use domain::media::MediaType;
use domain::proposal::{AddedHeader, Detour, ErrorStatus};
use domain::theme::SitePath;
use testkit::fakes::{Doing, Driven, FakeAnswers, Gate, menu_entry, page, plugin_widget};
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
            .with("/post/", page("hello"))
            .finding("/post/", item)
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

/// The phases of request `number`, once it was finalized: what it was observed with, what it was
/// answered, and what was sent. Another request may be driven through phases in between: one is only
/// finalized after its answer was sent, when the next may be on its way already.
fn phases(site: &Running, number: usize) -> (Driven, AnswerFacts, SentFacts) {
    let driven = site.phases.after(number + 1, WAIT);
    let mut observed = 0;
    let mine = driven.into_iter().filter(|one| {
        let of = match one {
            Driven::Observed { .. } => {
                observed += 1;
                observed - 1
            }
            Driven::Proposed(of)
            | Driven::Served(of, _)
            | Driven::Answered(of, _)
            | Driven::Applied(of)
            | Driven::Finalized(of, _) => *of,
            Driven::Closing => return false,
        };
        of == number
    });
    let mine: Vec<_> = mine.collect();
    let [observed, proposed, answered, applied, finalized] = <[Driven; 5]>::try_from(mine).unwrap();
    assert_eq!(
        (proposed, applied),
        (Driven::Proposed(number), Driven::Applied(number))
    );
    let (Driven::Answered(answered, answer), Driven::Finalized(finalized, sent)) =
        (answered, finalized)
    else {
        panic!("request {number}");
    };
    assert_eq!((answered, finalized), (number, number));
    (observed, answer, sent)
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
        let (observed, answer, sent) = phases(&site, number);
        let Driven::Observed {
            request,
            item,
            feed: None,
        } = observed
        else {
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
        assert_eq!(item.is_some(), number == 0, "{target}");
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
fn a_request_is_finalized_the_same_when_that_takes_no_time() {
    let site = site();
    site.phases.finalize_quickly();
    for (number, target) in ["/post/", "/t", "/missing/"].into_iter().enumerate() {
        let reply = site.ask("GET", target, &[]);
        let (_, _, sent) = phases(&site, number);
        assert_eq!(
            (sent.status, sent.bytes, sent.complete),
            (reply.status, reply.body.len() as u64, true),
            "{target}"
        );
    }
}

/// More of them than the server has threads for.
#[test]
fn requests_that_are_not_finalized_keep_nobody_waiting() {
    const MANY: usize = 100;
    let site = site();
    let gate = Gate::default();
    site.phases.hold(&gate);
    for _ in 0..MANY {
        assert_eq!(site.get("/post/").status, 200);
    }
    gate.open();
    let driven = site.phases.after(MANY, WAIT);
    let finalized = driven
        .iter()
        .filter(|one| matches!(one, Driven::Finalized(..)));
    assert_eq!(finalized.count(), MANY);
}

#[test]
fn heads_and_parts_report_the_bytes_that_were_written() {
    let site = site();
    let head = site.ask("HEAD", "/t", &[]);
    assert_eq!(head.status, 200);
    let (observed, _, sent) = phases(&site, 0);
    assert!(matches!(observed, Driven::Observed { request, .. } if request.method == "HEAD"));
    assert_eq!((sent.bytes, sent.complete), (0, true));
    let part = site.ask("GET", "/t", &["Range: bytes=2-4"]);
    assert_eq!((part.status, part.body.as_slice()), (206, &b"234"[..]));
    let (_, _, sent) = phases(&site, 1);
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
    let (_, _, sent) = phases(&site, 0);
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
    let (_, _, sent) = phases(&site, 0);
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
    assert_eq!(driven.len(), 5, "{driven:?}");
    assert!(matches!(&driven[0], Driven::Observed { request, .. } if request.path == "/t"));
}

/// The site answers a request only after its handlers were told that it came, and which content it
/// found (specs/025-theme-runtime FR-023).
#[test]
fn an_answer_is_made_after_the_request_was_proposed() {
    let gate = Gate::default();
    let item = FoundItem {
        kind: ContentKind::Post,
        address: "/slow/".to_owned(),
    };
    let answers = FakeAnswers::default().finding("/slow/", item.clone());
    let site = Running::new(answers.waiting("/slow/", &gate));
    let mut connection = site.asking("/slow/");
    gate.reached(1);
    let driven = site.phases.driven();
    let [Driven::Observed { item: found, .. }, Driven::Proposed(0)] = driven.as_slice() else {
        panic!("{driven:?}");
    };
    assert_eq!(found, &Some(item));
    gate.open();
    assert_eq!(connection.head().unwrap().status, 200);
    let (_, answer, _) = phases(&site, 0);
    assert_eq!(answer.status, 200);
}

/// What a visitor got besides its status: the tag, the length, and the caching.
fn told(reply: &testkit::http::Reply) -> [Option<&str>; 3] {
    ["etag", "content-length", "cache-control"].map(|name| reply.header(name))
}

/// specs/026-plugin-response-proposals FR-017: what is applied is in everything that is said of the
/// page, and those who only watch are told of the page before.
#[test]
fn a_page_is_sent_as_it_is_after_it_was_changed() {
    let site = site();
    let plain = site.get("/post/");
    let header = |name, value| AddedHeader::new(name, value).unwrap();
    site.phases.doing(Doing {
        html: " world".to_owned(),
        headers: vec![
            header("cache-control", "max-age=60"),
            header("vary", "accept-language"),
        ],
        trace: vec![("x-whisper-route", "post".to_owned())],
        ..Doing::default()
    });
    let changed = site.get("/post/");
    assert_eq!(
        (changed.status, changed.text().as_str()),
        (200, "hello world")
    );
    let [tag, length, caching] = told(&changed);
    assert_eq!((length, caching), (Some("11"), Some("max-age=60")));
    assert!(tag.is_some() && tag != plain.header("etag"), "{tag:?}");
    assert_eq!(changed.header("vary"), Some("accept-language"));
    assert_eq!(changed.header("x-whisper-route"), Some("post"));
    let (_, answer, _) = phases(&site, 1);
    let (_, before, _) = phases(&site, 0);
    assert_eq!(answer, before);

    let head = site.ask("HEAD", "/post/", &[]);
    assert_eq!((told(&head), head.body.len()), (told(&changed), 0));

    // Who has the page before does not have this one.
    let asked = |tag: Option<&str>| {
        let header = format!("If-None-Match: {}", tag.unwrap());
        site.ask("GET", "/post/", &[&header])
    };
    assert_eq!(asked(plain.header("etag")).status, 200);
    let known = asked(tag);
    assert_eq!((known.status, told(&known)), (304, [tag, None, caching]));
    assert_eq!(known.header("x-whisper-route"), Some("post"));
}

#[test]
fn only_a_page_of_the_theme_is_changed() {
    let site = site();
    let targets = ["/old/", "/t", "/missing/", "/bad/", "/damaged/"];
    let before: Vec<_> = targets.map(|target| site.get(target)).into();
    site.phases.doing(Doing {
        detour: Some(Detour::Status(ErrorStatus::new(410).unwrap())),
        html: "more".to_owned(),
        trace: vec![("x-whisper-route", "post".to_owned())],
        ..Doing::default()
    });
    for (target, before) in targets.into_iter().zip(before) {
        let reply = site.get(target);
        assert_eq!((reply.status, told(&reply)), (before.status, told(&before)));
        assert_eq!(reply.header("x-whisper-route"), None, "{target}");
        // The page of an error has a number of its own.
        if target != "/damaged/" {
            assert_eq!(reply.body, before.body, "{target}");
        }
    }
}

#[test]
fn a_detour_is_answered_instead_of_the_page() {
    let site = site();
    site.phases.doing(Doing {
        detour: Some(Detour::Status(ErrorStatus::new(410).unwrap())),
        ..Doing::default()
    });
    let gone = site.get("/post/");
    assert_eq!((gone.status, gone.text().as_str()), (410, "missing"));
    for (permanent, status) in [(true, 301), (false, 302)] {
        site.phases.doing(Doing {
            detour: Some(Detour::Redirect {
                to: SitePath::new("/new/?a=1").unwrap(),
                permanent,
            }),
            trace: vec![("x-whisper-proposals", "seen".to_owned())],
            ..Doing::default()
        });
        let moved = site.get("/post/");
        assert_eq!(
            (moved.status, moved.header("location")),
            (status, Some("/new/?a=1"))
        );
        assert_eq!(moved.header("x-whisper-proposals"), Some("seen"));
        if permanent {
            // As the site's other redirects.
            let caching = |reply: &testkit::http::Reply| told(reply)[2].map(str::to_owned);
            assert_eq!(caching(&moved), caching(&site.get("/old/")));
        }
    }
}

/// specs/034-navigation-menus FR-034: what plugins proposed for menus before the page is there when it is made.
#[test]
fn entries_for_menus_are_there_when_the_page_is_made() {
    let site = site();
    let plain = site.get("/post/").text();
    site.phases.doing(Doing {
        entries: vec![menu_entry("Shop"), menu_entry("Cart")],
        ..Doing::default()
    });
    assert_eq!(site.get("/post/").text(), format!("{plain}ShopCart"));
}

/// specs/035-theme-regions-widgets FR-030: and what they gave for their widgets.
#[test]
fn widgets_of_plugins_are_there_when_the_page_is_made() {
    let site = site();
    let plain = site.get("/post/").text();
    site.phases.doing(Doing {
        widgets: vec![plugin_widget("<p>Rope</p>"), plugin_widget("<p>Sail</p>")],
        ..Doing::default()
    });
    let page = format!("{plain}<p>Rope</p><p>Sail</p>");
    assert_eq!(site.get("/post/").text(), page);
}
