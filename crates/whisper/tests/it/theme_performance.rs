//! What memory a theme takes that is installed and not named (specs/025-theme-runtime SC-010). Unix only, for `ps`.
#![cfg(unix)]

use crate::large_theme::{install, large, started};
use crate::measuring::site_with;
use crate::site_repository::{ONE, site_toml};

/// SC-010: a theme that is installed and not named takes no memory once it was checked.
#[test]
fn a_site_without_an_active_theme_holds_nothing_of_the_installed_ones() {
    let site = site_with(&site_toml(ONE), 1_000, 300);
    let (_, none, without) = started(&site);
    install(&site, &large(200_000));
    let (_, state, with) = started(&site);
    println!("{without} KB, and {with} KB with an installed theme");
    assert_eq!([none, state], ["none", "none"]);
    // The assets alone are 20 MB.
    assert!(with < without + 10 * 1024, "{without} KB, {with} KB");
}
