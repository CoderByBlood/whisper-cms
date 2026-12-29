//! Remotes that are silent, slow, or never end (specs/039-live-content-updates research R10; FR-008), and asking a remote
//! what it has (research R11; FR-034).

use std::time::{Duration, Instant};

use adapter_git::GixRepositories;
use application::repository::{GitError, SiteRepositories as _, SiteRepository as _};
use testkit::conformance::repository::RepositoryFixture as _;
use testkit::fakes::FakeCredentials;
use testkit::git::Pace;

use crate::https::{main, served, trusting};

const SOON: Duration = Duration::from_millis(300);
const LATER: Duration = Duration::from_mins(5);

/// Whether an error is what a fetch ends with that takes longer than this limit, and not one that hears nothing.
type Expected = fn(&GitError, Duration) -> bool;

/// A fetch ends soon after its limit, or after the remote fell silent. Nothing that came leads anywhere, and the next one
/// gets everything.
#[test]
fn a_fetch_ends_whatever_the_remote_does() {
    let late: Expected =
        |error, soon| matches!(error, GitError::TooSlow { limit, .. } if *limit == soon);
    let silent: Expected = |error, _| matches!(error, GitError::Unreachable { .. });
    for (pace, expected) in [
        (Pace::Silent, silent),
        (Pace::Halting, silent),
        (Pace::Slow, late),
        (Pace::Endless, late),
    ] {
        let (fixture, server, source) = served(None);
        let credentials = FakeCredentials::default();
        let path = fixture.destination("clone");
        let repositories = trusting(&server);
        drop({ repositories.clone_from(&source, &path, &fixture.start(), &credentials) }.unwrap());
        let next = fixture.commit(&main(), &[("a.md", b"a")]).unwrap();

        server.answer(pace);
        let before = server.fetches();
        let mut soon = SOON;
        let (clone, error) = loop {
            let (silence, whole) = match pace {
                Pace::Silent | Pace::Halting => (soon, LATER),
                _ => (LATER, soon),
            };
            let clone = repositories.clone().with_patience(silence, whole);
            let clone = clone.open(&path).unwrap().unwrap();
            let began = Instant::now();
            let error = clone.fetch(&source, &[main()], &credentials).unwrap_err();
            let took = began.elapsed();
            assert!(expected(&error, soon), "{pace:?}: {error:?}");
            assert!(
                took >= soon && took < soon + Duration::from_secs(20),
                "{pace:?}: {took:?}"
            );
            // On a slow computer the time may be over before the remote is asked for anything that it could send
            // at its pace. One that is silent never gets there.
            if pace == Pace::Silent || server.fetches() > before {
                break (clone, error);
            }
            soon *= 2;
            assert!(soon < Duration::from_secs(30), "{pace:?}: no fetch begins");
        };
        assert!(error.to_string().contains(&server.url("source")), "{error}");
        assert!(!clone.holds(&next).unwrap(), "{pace:?}");
        let tracking = path.join(".git/refs/remotes/origin/main");
        let tracked = std::fs::read_to_string(tracking).unwrap_or_default();
        assert!(!tracked.contains(next.as_str()), "{pace:?}: {tracked}");

        // With the usual patience, as this is to succeed on a slow computer too.
        server.answer(Pace::Whole);
        let again = repositories.open(&path).unwrap().unwrap();
        let fetched = again.fetch(&source, &[main()], &credentials);
        assert_eq!(fetched, Ok(vec![(main(), Some(next.clone()))]));
        let again = repositories.open(&path).unwrap().unwrap();
        assert!(again.holds(&next).unwrap());
    }
}

/// Asking takes no longer than a remote may be silent, and gets nothing.
#[test]
fn asking_a_remote_ends_and_gets_nothing() {
    let (fixture, server, source) = served(None);
    let credentials = FakeCredentials::default();
    let path = fixture.destination("clone");
    // With the usual patience, except where the remote is silent: the others are to succeed on a slow computer too.
    let repositories = trusting(&server);
    let clone = repositories.clone_from(&source, &path, &fixture.start(), &credentials);
    let clone = clone.unwrap();
    let next = fixture.commit(&main(), &[("a.md", b"a")]).unwrap();
    for pace in [Pace::Whole, Pace::Halting, Pace::Slow, Pace::Endless] {
        server.answer(pace);
        let heads = clone.remote_heads(&source, &[main()], &credentials);
        assert_eq!(heads, Ok(vec![(main(), Some(next.clone()))]));
        assert!(!clone.holds(&next).unwrap());
    }
    let impatient = repositories.with_patience(SOON, LATER);
    let clone = impatient.open(&path).unwrap().unwrap();
    server.answer(Pace::Silent);
    let began = Instant::now();
    let error = clone.remote_heads(&source, &[main()], &credentials);
    assert!(
        matches!(error, Err(GitError::Unreachable { .. })),
        "{error:?}"
    );
    let took = began.elapsed();
    assert!(took >= SOON && took < Duration::from_secs(20), "{took:?}");
}

/// Who says nothing of it gets half a minute of silence and ten minutes.
#[test]
fn the_usual_patience_is_that_of_the_specification() {
    let text = format!("{:?}", GixRepositories::default());
    assert!(text.contains("silent: 30s, whole: 600s"), "{text}");
}
