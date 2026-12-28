//! What a server that starts compares with what it serves (specs/039-live-content-updates research R14).

use application::live::{Before, Told};
use domain::configuration::EnvironmentName;
use testkit::conformance::told_store::{first, second};

#[test]
fn a_note_says_with_what_to_compare() {
    let told = first();
    let Told {
        environment,
        commit,
        moment,
    } = told.clone();
    let Told {
        environment: elsewhere,
        commit: later,
        ..
    } = second();
    let of =
        |noted, environment: &EnvironmentName, commit: &_| Before::of(noted, environment, commit);
    assert_eq!(of(None, &environment, &commit), Before::Nothing);
    let same = of(Some(told.clone()), &environment, &commit);
    assert_eq!(same, Before::Same(moment));
    let other = of(Some(told.clone()), &environment, &later);
    assert_eq!(other, Before::Other(commit.clone(), moment));
    // The other environment has content of its own.
    let there = of(Some(told), &elsewhere, &commit);
    assert_eq!(there, Before::Nothing);
}
