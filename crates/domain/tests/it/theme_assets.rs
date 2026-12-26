//! Contract tests of a theme's assets (specs/025-theme-runtime data-model.md `AssetPath`, `Assets`, and
//! `MediaType`, research R12, FR-024, FR-025).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::extension::{Digest, FileList, PackagePath};
use domain::media::MediaType;
use domain::theme::{AssetPath, Assets};
use proptest::prelude::*;

fn assets(files: &[(&str, &str)]) -> Assets {
    let files = files
        .iter()
        .map(|(path, bytes)| {
            let digest = Digest::of(bytes.as_bytes());
            (PackagePath::new(path).unwrap(), digest)
        })
        .collect();
    Assets::of(&FileList::new(files).unwrap())
}

fn base(text: &str) -> BaseAddress {
    BaseAddress::parse(text).unwrap()
}

/// The name and the version of the asset at `request` on the site at `base`.
fn at(assets: &Assets, request: &str, base: &BaseAddress) -> Option<(String, String)> {
    let request = RequestPath::parse(request, base).unwrap();
    let found = assets.at(&request);
    found.map(|(path, version, _)| (path.name().to_owned(), version.to_owned()))
}

#[test]
fn an_asset_has_a_type_that_its_name_says() {
    let of = |path: &str| AssetPath::of(&PackagePath::new(path).unwrap());
    for (path, name, runs_script) in [
        ("assets/site.css", "text/css; charset=utf-8", false),
        ("assets/js/a.js", "text/javascript; charset=utf-8", false),
        ("assets/a.mjs", "text/javascript; charset=utf-8", false),
        ("assets/a.js.map", "application/json", false),
        ("assets/a.wasm", "application/wasm", false),
        ("assets/a.webmanifest", "application/manifest+json", false),
        ("assets/a.woff2", "font/woff2", false),
        ("assets/A.PNG", "image/png", false),
        ("assets/a.svg", "image/svg+xml", true),
    ] {
        let asset = of(path).unwrap();
        let media_type = asset.media_type();
        assert_eq!(
            (media_type.name(), media_type.runs_script()),
            (name, runs_script)
        );
        assert_eq!(asset.path().as_str(), path);
        assert_eq!(asset.name(), path.strip_prefix("assets/").unwrap());
    }
    for path in [
        "assets/page.html",
        "assets/page.HTM",
        "assets/page.xhtml",
        "assets/LICENSE",
        "assets/a.exe",
        "assets/a.css/none",
        "templates/a.css",
        "module.wasm",
    ] {
        assert_eq!(of(path), None, "{path}");
    }
    assert_eq!(MediaType::of_asset("a.html"), None);
}

#[test]
fn an_asset_is_found_only_at_its_own_address() {
    let found = assets(&[
        ("assets/css/site.css", "p {}"),
        ("assets/page.html", ""),
        ("module.wasm", ""),
        ("templates/page.html", ""),
    ]);
    assert_eq!((found.len(), found.is_empty()), (1, false));
    let site = base("https://example.com/");
    let version: String = Digest::of(b"p {}").to_string().chars().take(16).collect();
    let expected = Some(("css/site.css".to_owned(), version));
    assert_eq!(at(&found, "/assets/css/site.css", &site), expected);
    assert_eq!(at(&found, "/assets/css/site.css?v=1", &site), expected);
    let blog = base("https://example.com/blog/");
    assert_eq!(at(&found, "/blog/assets/css/site.css", &blog), expected);
    for request in [
        "/",
        "/assets/",
        "/assets/css/site.css/",
        "/assets/css/Site.css",
        "/assets/css",
        "/assets/page.html",
        "/css/site.css",
        "/module.wasm",
        "/assets/%C3%A9.css",
    ] {
        assert_eq!(at(&found, request, &site), None, "{request}");
    }
    assert!(assets(&[]).is_empty());
}

proptest! {
    /// FR-025: the address changes with the file, and with nothing else.
    #[test]
    fn an_address_changes_only_with_its_own_file(
        first in ".{0,20}",
        changed in ".{0,20}",
        other in ".{0,20}",
        path in prop::sample::select(vec!["", "blog/", "a/b/"]),
    ) {
        let site = base(&format!("https://example.com/{path}"));
        let addresses = |one: &str, two: &str| {
            assets(&[("assets/a-1.css", one), ("assets/x/b.js", two)]).addresses(site.path())
        };
        let before = addresses(&first, "same");
        let after = addresses(&changed, &other);
        let same = before.get("a-1.css") == after.get("a-1.css");
        prop_assert_eq!(same, first == changed);
        // The address leads to the asset, with the version that it names.
        let address = before.get("x/b.js").unwrap();
        let begins = address.starts_with(&format!("/{path}assets/x/b.js?v="));
        prop_assert!(begins, "{}", address);
        let found = at(&assets(&[("assets/x/b.js", "same")]), address, &site).unwrap();
        prop_assert!(address.ends_with(&found.1));
        prop_assert_eq!(found.0, "x/b.js");
    }
}
