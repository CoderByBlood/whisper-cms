//! How long checking extensions takes (specs/020-extension-packages SC-005, SC-006, SC-008).

use std::time::{Duration, Instant};

use crate::extensions::Shop;
use crate::many_extensions::{MANY, damaged, install, largest, ordinary, start};
use crate::measuring::site_with;
use crate::site_repository::{ONE, site_toml};

#[test]
fn twenty_extensions_lengthen_a_start_by_less_than_a_fifth_of_a_second() {
    let toml = site_toml(ONE);
    let (without, with) = (site_with(&toml, 1_000, 10), site_with(&toml, 1_000, 10));
    install(&without, &[]);
    install(&with, &ordinary(MANY));
    let _ = (start(&without), start(&with));
    let (plain, extended) = (start(&without), start(&with));
    println!("a start takes {plain:?}, and with {MANY} extensions {extended:?}");
    assert!(extended < plain + Duration::from_millis(200));
    assert!(extended < Duration::from_secs(1));
}

#[test]
fn the_largest_package_is_validated_in_two_seconds() {
    let shop = Shop::new();
    let folder = largest(&shop);
    let started = Instant::now();
    shop.run(&["validate", &folder], 0);
    let elapsed = started.elapsed();
    println!("the largest package: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}

#[test]
fn no_damaged_package_of_a_million_takes_a_second() {
    let slowest = damaged();
    println!("the slowest of a million damaged packages: {slowest:?}");
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
}
