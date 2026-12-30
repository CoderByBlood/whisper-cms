//! Contract tests of `search_site`, the use case of `whisper search` (specs/030-site-search
//! contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::IndexError;
use application::search::{SearchReport, SiteQuestion, SiteSearchError, search_site};
use application::visibility::ListError;
use domain::content::ContentKind;
use domain::repository::CommitId;
use domain::search::Typed;
use testkit::fakes::{FakeIndexStore, FakeMetrics};

use crate::history::{History, SITE, of_another_program, post, published, settings};
use crate::nth::Nth;
use crate::redirect_report::{FailingStore, moment};

/// A site with `more` settings, a post and a page about boats, its index, and its commit.
fn boats(more: &str) -> (String, FakeIndexStore, CommitId) {
    let toml = format!("{SITE}{more}");
    let history = History::of(&[&[
        ("site.toml", &toml),
        ("content/posts/one.md", &post("one", "A boat\n")),
        ("content/pages/about.md", &published("", "Boat boat\n")),
    ]]);
    let (store, _) = history.index(&toml);
    let commit = history.commits().last().unwrap().clone();
    (toml, store, commit)
}

/// What a search for a boat among `kinds` finds, when reads of the index fail after `left`.
fn searched(
    (toml, store, commit): &(String, FakeIndexStore, CommitId),
    kinds: &[ContentKind],
    left: usize,
) -> Result<SearchReport, SiteSearchError> {
    let question = SiteQuestion {
        typed: &Typed::new("boat"),
        kinds,
        limit: 20,
    };
    let store = FailingStore { store, left };
    let site = settings(toml);
    let metrics = FakeMetrics::default();
    search_site(
        &store,
        commit,
        (&site, SiteRules::of(&site)),
        moment(),
        &question,
        &metrics,
    )
}

#[test]
fn a_report_has_what_the_search_page_shows_or_the_kinds_that_are_named() {
    let site = boats("\n[search]\nleave_out = [\"pages\"]\n");
    let paths = |kinds: &[ContentKind]| {
        let report = searched(&site, kinds, usize::MAX).unwrap();
        assert_eq!((&report.commit, report.moment), (&site.2, moment()));
        let items = report.items.iter();
        let paths: Vec<String> = items.map(|one| one.item.path().to_string()).collect();
        (report.total, paths)
    };
    assert_eq!(paths(&[]), (1, vec!["one".to_owned()]));
    assert_eq!(paths(&[ContentKind::Page]), (1, vec!["about".to_owned()]));
}

#[test]
fn each_refusal_has_its_reason() {
    let site = boats("");
    let other = CommitId::from_bytes([7; 20]);
    let program = of_another_program(&site.1);
    let error = searched(&(site.0.clone(), site.1, other), &[], usize::MAX).unwrap_err();
    assert_eq!(error.kind(), "other_commit");
    let error = searched(&(site.0.clone(), program, site.2.clone()), &[], usize::MAX).unwrap_err();
    assert_eq!(error.kind(), "other_program");
    let missing = (site.0, FakeIndexStore::default(), site.2);
    let error = searched(&missing, &[], usize::MAX).unwrap_err();
    assert_eq!(error, SiteSearchError::from(IndexError::Missing));
    let error = searched(&boats("\n[search]\nenabled = false\n"), &[], usize::MAX).unwrap_err();
    assert_eq!(error.kind(), "search_off");
}

#[test]
fn a_read_that_fails_fails_the_search() {
    let site = boats("");
    let failure = SiteSearchError::List(ListError::Index(Nth::<()>::failure()));
    let failed = (0..100)
        .take_while(|left| searched(&site, &[], *left) == Err(failure.clone()))
        .count();
    // The search, and each of the two items.
    assert_eq!(failed, 3);
}
