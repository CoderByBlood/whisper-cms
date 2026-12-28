//! Contract tests of the places that searches and feeds share (specs/031-feeds research R15).

use std::thread;
use std::time::Duration;

use application::places::{CostlyPlaces, Places as _};
use std::sync::Arc;
use testkit::fakes::FakePlaces;

#[test]
fn whatever_holds_a_place_needs_no_second_one() {
    let places = Arc::new(FakePlaces::one());
    let place = places.take(CostlyPlaces::PATIENCE).unwrap();
    assert_eq!(places.busy(), (1, 0));
    // Another one has no turn, and what is part of the first has.
    assert!(places.turn().take(CostlyPlaces::PATIENCE).is_none());
    assert!(matches!(place.turn().take(Duration::ZERO), Some(None)));
    assert_eq!(places.busy(), (1, 0));
    drop(place);
    assert_eq!(places.busy(), (0, 0));
    let turn = places.turn().take(Duration::ZERO);
    assert!(matches!(turn, Some(Some(_))));
    assert_eq!(places.busy(), (1, 0));
}

#[test]
fn who_waits_gets_the_place_that_is_given_back() {
    let places = FakePlaces::new(1, 1, Duration::from_mins(5));
    let first = places.take(CostlyPlaces::PATIENCE).unwrap();
    thread::scope(|scope| {
        let second = scope.spawn(|| places.take(Duration::from_mins(5)).is_some());
        while places.busy() != (1, 1) {
            thread::yield_now();
        }
        // No more may wait.
        assert!(places.take(Duration::from_mins(5)).is_none());
        drop(first);
        assert!(second.join().unwrap());
    });
    assert_eq!(places.busy(), (0, 0));
}

#[test]
fn nobody_waits_longer_than_asked_or_allowed() {
    let patient = FakePlaces::new(1, 1, Duration::from_mins(5));
    let _place = patient.take(Duration::ZERO).unwrap();
    assert!(patient.take(Duration::ZERO).is_none());
    let hurried = FakePlaces::new(1, 1, Duration::ZERO);
    let _place = hurried.take(Duration::ZERO).unwrap();
    assert!(hurried.take(Duration::from_mins(5)).is_none());
}

#[test]
fn a_turn_can_be_given_to_several() {
    let places = Arc::new(FakePlaces::one());
    for turn in std::iter::repeat_n(places.turn(), 2) {
        assert!(turn.take(Duration::ZERO).is_some());
    }
}
