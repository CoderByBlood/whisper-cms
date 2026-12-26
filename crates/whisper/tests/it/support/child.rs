//! Sites that show a child of the default theme (specs/033-child-themes).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;

use serde_json::Value;
use testkit::packages::Package;

use crate::default_theme::DEFAULT;
use crate::extension_load;
use crate::extensions::{acme, publishers};
use crate::process::{command, text};
use crate::site_repository::{Site, assert_status};

/// The child of these tests.
pub const CHILD: &str = "acme/harbour";

/// A child of the default theme without anything of its own, with `more` at the end of its manifest.
pub fn child(more: &str) -> Package {
    Package::child(CHILD, "0.1.0", (DEFAULT, "^0.1")).stating(more)
}

/// Has `site`, which shows the default theme, show `package` instead, which is signed.
pub fn show(site: &Site, package: Package) {
    let trusted = publishers(&[("acme", &acme())]);
    extension_load::commit(site, CHILD, &package.signed(&acme()).unwrap());
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let named = settings.replace(DEFAULT, CHILD);
    assert_ne!(named, settings);
    site.commit(
        "main",
        &[
            ("policy/acme.toml", trusted.as_bytes()),
            ("site.toml", named.as_bytes()),
        ],
    );
    assert_status(&site.pull(&[]), 0);
}

/// What `whisper validate` says of the working copy of `site`, in words and in JSON; it ends with `status`.
pub fn validated(site: &Site, status: i32) -> (String, Value) {
    let origin = site.origin.display().to_string();
    let reset = ["reset", "--hard", "--quiet"];
    site.git.run(&site.origin, &reset).unwrap();
    let run = |more: &[&str]| {
        let args = [&["validate", "--site", &origin], more].concat();
        let output = command(&args, &[]).output().unwrap();
        assert_status(&output, status);
        output
    };
    let words = run(&[]);
    let words = text(&words.stdout) + &text(&words.stderr);
    let report = run(&["--format", "json"]).stdout;
    (words, serde_json::from_slice(&report).unwrap())
}
