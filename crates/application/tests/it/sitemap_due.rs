//! When a sitemap is written: the table of research R2, what the key is made of, and the pauses between
//! tries (specs/038-sitemaps-discovery FR-030).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;

use application::discovery::{Due, Made, Sources, due, pauses};
use domain::configuration::{EnvironmentName, Fingerprint};
use jiff::Timestamp;

use crate::history::{SITE, settings};

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// What was made for `key` at 10 and holds until `until`.
fn made(key: &str, until: Option<i64>) -> Made {
    Made {
        key: Fingerprint::of(key.as_bytes()),
        at: at(10),
        until: until.map(at),
        entries: 1,
        without: Vec::new(),
    }
}

#[test]
fn each_row_of_the_table() {
    let key = Fingerprint::of(b"now");
    let due = |made: Option<Made>, now| due(made.as_ref(), &key, at(now));
    // The same key, and it still holds: also at the very moment that it is for.
    for now in [10, 15, 19] {
        let until = Some(at(20));
        assert_eq!(due(Some(made("now", Some(20))), now), Due::Nothing(until));
    }
    assert_eq!(due(Some(made("now", None)), 1_000), Due::Nothing(None));
    // A moment has passed.
    assert_eq!(due(Some(made("now", Some(20))), 20), Due::Refresh);
    assert_eq!(due(Some(made("now", Some(20))), 21), Due::Refresh);
    // Another key, none, and a clock that went back.
    assert_eq!(due(Some(made("before", None)), 15), Due::Make);
    assert_eq!(due(Some(made("before", Some(20))), 25), Due::Make);
    assert_eq!(due(None, 15), Due::Make);
    assert_eq!(due(Some(made("now", None)), 9), Due::Make);
}

#[test]
fn every_source_changes_the_key() {
    let plain = settings(SITE);
    let titled = settings(&SITE.replace("Example", "Other"));
    let smaller = settings(&format!("{SITE}[sitemap]\nauthors = false\n"));
    let [one, two] = [b"one", b"two"].map(|text| Fingerprint::of(text));
    let [here, there] = ["production", "staging"].map(|name| EnvironmentName::new(name).unwrap());
    let sources = Sources {
        site: &plain,
        environment: &here,
        extensions: &one,
        content: &one,
        version: "1.0.0",
    };
    let others = [
        sources,
        Sources {
            site: &titled,
            ..sources
        },
        Sources {
            site: &smaller,
            ..sources
        },
        Sources {
            environment: &there,
            ..sources
        },
        Sources {
            extensions: &two,
            ..sources
        },
        Sources {
            content: &two,
            ..sources
        },
        Sources {
            version: "1.0.1",
            ..sources
        },
    ];
    let keys: BTreeSet<_> = others.iter().map(Sources::key).collect();
    assert_eq!(keys.len(), others.len());
    assert_eq!(sources.key(), others[0].key());
}

#[test]
fn the_pauses_double_up_to_ten_minutes() {
    let seconds: Vec<_> = pauses().take(9).map(|pause| pause.as_secs()).collect();
    assert_eq!(seconds, [10, 20, 40, 80, 160, 320, 600, 600, 600]);
}
