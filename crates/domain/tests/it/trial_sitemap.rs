//! What a test expects an extension to decide about the sitemap (specs/038-sitemaps-discovery contracts/sdk.md,
//! *Test files*).

use std::collections::{BTreeMap, BTreeSet};

use domain::discovery::NotAdded;
use domain::extension::trial::{
    Expectation, ExpectedSitemap, Outcome, Sent, SitemapChanges, Step, StepResult, TestFile, Trial,
};

fn addresses(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

fn found() -> StepResult {
    let not_added = [
        ("/no/", NotAdded::Nothing),
        ("/nor/", NotAdded::Nothing),
        ("/a/", NotAdded::Own),
    ];
    StepResult {
        sitemap: Some(SitemapChanges {
            adds: addresses(&["/shop/"]),
            leaves_out: addresses(&["/thanks/", "/old/"]),
            not_added: not_added
                .map(|(address, reason)| (address.to_owned(), reason))
                .into(),
        }),
        ..StepResult::not_run(Outcome::Completed)
    }
}

/// What differs, as people read it, when `sitemap` is expected of `found`.
fn differs(sitemap: ExpectedSitemap, found: &StepResult) -> Vec<String> {
    let expected = Expectation {
        sitemap,
        ..Expectation::default()
    };
    let differences = expected.compare(found);
    differences.iter().map(ToString::to_string).collect()
}

#[test]
fn what_is_expected_of_the_sitemap_is_compared_exactly() {
    let none: [&str; 0] = [];
    assert_eq!(differs(ExpectedSitemap::default(), &found()), none);
    let right = ExpectedSitemap {
        adds: Some(addresses(&["/shop/"])),
        leaves_out: Some(addresses(&["/old/", "/thanks/"])),
        not_added: Some([(NotAdded::Nothing, 2), (NotAdded::Own, 1)].into()),
    };
    assert_eq!(differs(right, &found()), none);
    let wrong = ExpectedSitemap {
        adds: Some(BTreeSet::new()),
        leaves_out: Some(addresses(&["/old/"])),
        not_added: Some([(NotAdded::Twice, 1), (NotAdded::Own, 1)].into()),
    };
    assert_eq!(
        differs(wrong, &found()),
        [
            "adds: expected [], found [\"/shop/\"]",
            "leaves_out: expected [\"/old/\"], found [\"/old/\", \"/thanks/\"]",
            "not_added.nothing: expected 0, found 2",
            "not_added.twice: expected 1, found 0",
        ]
    );
}

#[test]
fn who_was_not_asked_changes_nothing() {
    let not_asked = StepResult::not_run(Outcome::NotSubscribed);
    let nothing = ExpectedSitemap {
        adds: Some(BTreeSet::new()),
        leaves_out: Some(BTreeSet::new()),
        not_added: Some(BTreeMap::new()),
    };
    assert_eq!(differs(nothing, &not_asked), [""; 0]);
    let something = ExpectedSitemap {
        adds: Some(addresses(&["/shop/"])),
        ..ExpectedSitemap::default()
    };
    let differences = differs(something, &not_asked);
    assert_eq!(differences, ["adds: expected [\"/shop/\"], found []"]);
}

#[test]
fn every_reason_has_a_name_of_its_own() {
    for reason in NotAdded::ALL {
        assert_eq!(NotAdded::named(reason.as_str()), Some(*reason));
    }
    let names: BTreeSet<_> = NotAdded::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(names.len(), NotAdded::ALL.len());
}

#[test]
fn a_test_knows_whether_it_writes_the_sitemap() {
    let step = Step {
        shows: None,
        sent: Sent::Sitemap,
        services: Vec::new(),
        expect: Expectation::default(),
    };
    let trial = Trial {
        steps: vec![step],
        ..Trial::default()
    };
    assert!(trial.writes_sitemap() && !trial.asks() && !trial.calls());
    assert!(!Trial::default().writes_sitemap());
    let tests = vec![trial];
    assert!(!TestFile { site: None, tests }.asks());
}
