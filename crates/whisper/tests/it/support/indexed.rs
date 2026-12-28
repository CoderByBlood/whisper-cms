//! The present index of a site (specs/040-blue-green-swaps research R3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use adapter_index::{SiteIndex, SiteIndexes};

use crate::site_repository::Site;

/// The indexes of `site`.
pub fn indexes(site: &Site) -> SiteIndexes {
    SiteIndexes::new(site.work.join("site").join("index"))
}

/// The present one, whose folder stays for as long as this is held.
pub fn present(site: &Site) -> SiteIndex {
    indexes(site).present().unwrap().unwrap()
}

/// The folder of the present one.
pub fn present_folder(site: &Site) -> PathBuf {
    let folder = site.work.join("site").join("index");
    let number = std::fs::read_to_string(folder.join("present")).unwrap();
    folder.join(number)
}
