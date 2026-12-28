//! The states of the records of an index and their digest (specs/039-live-content-updates research R3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use application::index::{RecordName, digest_of};
use domain::address::{Address, Segment, Target};
use domain::configuration::Fingerprint;
use domain::content::PatternName;
use testkit::content::sample_indexed_items;

fn state(stored: &str) -> Fingerprint {
    Fingerprint::of(stored.as_bytes())
}

/// One record of each sort, all of whose names are as alike as they can be.
fn records() -> Vec<(RecordName, Fingerprint)> {
    let id = sample_indexed_items().first().unwrap().item.id();
    let key = Address::new(["note".to_owned()]).unwrap().key();
    let names = [
        RecordName::Item(id.clone()),
        RecordName::Former(Target::Item(id)),
        RecordName::Pattern(PatternName::new("note").unwrap()),
        RecordName::Address(key.clone()),
        RecordName::Redirect(key),
    ];
    names.map(|name| (name, state("one"))).to_vec()
}

fn digest(records: impl IntoIterator<Item = (RecordName, Fingerprint)>) -> Fingerprint {
    digest_of(&records.into_iter().collect(), &[])
}

#[test]
fn the_order_of_writing_changes_nothing() {
    let records = records();
    let backwards = records.iter().rev().cloned();
    assert_eq!(digest(backwards), digest(records.clone()));
}

#[test]
fn each_changed_added_or_missing_record_changes_it() {
    let records = records();
    let whole = digest(records.clone());
    let mut seen = BTreeSet::from([whole.to_string()]);
    for at in 0..records.len() {
        let mut changed = records.clone();
        changed.get_mut(at).unwrap().1 = state("two");
        let mut fewer = records.clone();
        fewer.remove(at);
        assert!(seen.insert(digest(changed).to_string()), "{at} changed");
        assert!(seen.insert(digest(fewer).to_string()), "{at} missing");
        let alone = records.get(at).cloned();
        assert!(seen.insert(digest(alone).to_string()), "{at} alone");
    }
}

#[test]
fn each_former_page_base_changes_it() {
    let states: BTreeMap<_, _> = records().into_iter().collect();
    let base = |name: &str| Segment::new(name).unwrap();
    let of = |bases: &[Segment]| digest_of(&states, bases);
    let both = of(&[base("page"), base("seite")]);
    assert_ne!(of(&[]), of(&[base("page")]));
    assert_ne!(of(&[base("page")]), both);
    assert_ne!(both, of(&[base("seite"), base("page")]));
}
