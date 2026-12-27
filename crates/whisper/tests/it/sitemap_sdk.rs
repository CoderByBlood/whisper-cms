//! The SEO plugin of the guide, and a theme that decides about the sitemap, once in each language
//! (specs/038-sitemaps-discovery research R8, SC-014).

use std::fs;
use std::path::Path;

use domain::extension::PackagePath;

use crate::extensions::Shop;
use crate::plugin_content::LANGUAGES;
use crate::sdk::{build, fixture, test_report};
use crate::site::arg;

/// Both languages give the same manifest and hold the same tests.
#[test]
fn both_languages_decide_the_same() {
    for (name, tests) in [("seo", "seo.toml"), ("theme-seo", "sitemap.toml")] {
        let shop = Shop::new();
        let of = |language: &str| {
            build(&shop, &fixture(language, name), language, 0);
            let package = shop.work().join(language);
            let project = arg(&fixture(language, name));
            test_report(&shop, &[&project, "--package", &arg(&package)], 0);
            let read = |path: &Path| fs::read_to_string(path).unwrap();
            let tests = read(&fixture(language, name).join("tests").join(tests));
            (read(&package.join(PackagePath::MANIFEST)), tests)
        };
        let [rust, assemblyscript] = LANGUAGES.map(of);
        assert_eq!(rust, assemblyscript, "{name}");
        assert!(
            rust.0.contains("[capabilities.guide-crawlers]"),
            "{}",
            rust.0
        );
    }
}
