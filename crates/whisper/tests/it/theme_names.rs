//! `whisper theme names` (specs/032-default-theme FR-020, contracts/whisper-cli.md).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;

use serde_json::{Value, json};
use testkit::packages::Package;

use crate::child::{CHILD, child};
use crate::default_theme::{DEFAULT, copy, packaged, test_site};
use crate::extensions::Shop;
use crate::process::text;
use crate::site_repository::assert_status;
use crate::type_list::conforms;

/// Where the default theme is, in a site.
const THEME: &str = "extensions/whispercms/default";

/// The starter's site as the site of `shop`, with `package` as its theme if there is one.
fn showing(package: Option<&Package>) -> Shop {
    let shop = Shop::new();
    copy(&test_site(), &shop.site());
    if let Some(package) = package {
        package.write(&shop.site().join(THEME)).unwrap();
        let toml = shop.site().join("site.toml");
        let text = fs::read_to_string(&toml).unwrap();
        let named = "[site]\ntheme = \"whispercms/default\"\n";
        fs::write(toml, text.replacen("[site]\n", named, 1)).unwrap();
    }
    shop
}

/// Runs `whisper theme names address` for the site of `shop`, which must end with `status`: what it says, or the errors.
fn names(shop: &Shop, address: &str, status: i32) -> String {
    let output = shop.whisper(&["theme", "names", address], &[]);
    assert_status(&output, status);
    text(if status == 0 {
        &output.stdout
    } else {
        &output.stderr
    })
}

/// The JSON report of the same, checked against its schema.
fn report(shop: &Shop, address: &str, status: i32) -> Value {
    let site = shop.site().display().to_string();
    let args = [
        "theme", "names", address, "--site", &site, "--format", "json",
    ];
    let output = shop.whisper(&args, &[]);
    assert_status(&output, status);
    assert_eq!(text(&output.stderr), "");
    let report: Value = serde_json::from_str(&text(&output.stdout)).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/theme-names.schema.json"
    ))
    .unwrap();
    let part = usize::from(report["outcome"] == "refused");
    conforms(&schema, &schema["oneOf"][part], &report, "$");
    report
}

#[test]
fn an_author_sees_the_names_in_order_and_which_one_is_used() {
    let shop = showing(Some(&packaged()));
    assert_eq!(
        names(&shop, "/category/boats/", 0),
        "-      category-boats\n-      category\nused   archive\nthere  index\n"
    );
    assert_eq!(
        names(&shop, "/nothing/", 0),
        "nothing is at this address\nused   404\nthere  index\n"
    );
    let name = |name: &str, there: bool| {
        let theme = there.then_some("whispercms/default");
        json!({ "name": name, "there": there, "theme": theme })
    };
    assert_eq!(
        report(&shop, "/sail-with-us/", 0),
        json!({
            "format": 1,
            "outcome": "page",
            "address": "/sail-with-us/",
            "theme": "whispercms/default",
            "parent": null,
            "names": [
                name("landing", true),
                name("page-sail-with-us", false),
                name("page", true),
                name("singular", false),
                name("index", true),
            ],
            "used": "landing",
        })
    );
    assert_eq!(report(&shop, "/nothing/", 0)["outcome"], "not-found");
}

#[test]
fn an_address_without_names_says_what_it_is() {
    let own = ["GET fallback", "GET /boats/{name}/"];
    let package = packaged().manifest_with("[\"GET fallback\"]", &format!("{own:?}"));
    let shop = showing(Some(&package));
    let cases = [
        (
            "/feed/",
            "named-by-theme",
            "a feed: the theme names its template",
        ),
        (
            "/boats/tern/",
            "named-by-theme",
            "the theme's own address /boats/{name}/: the theme names its template",
        ),
        ("/about", "redirect", "leads to https://example.com/about/"),
        ("/media/boat.svg", "file", "a file of the site"),
    ];
    for (address, outcome, said) in cases {
        assert_eq!(names(&shop, address, 0), format!("{address}  {said}\n"));
        let report = report(&shop, address, 0);
        assert_eq!(report["outcome"], outcome, "{address}");
        assert_eq!(report["names"], json!([]), "{address}");
    }
    assert_eq!(
        report(&shop, "/about", 0)["to"],
        "https://example.com/about/"
    );
}

/// specs/033-child-themes FR-028: whose each template is.
#[test]
fn the_templates_of_a_child_and_of_its_parent_are_told_apart() {
    let shop = showing(Some(&packaged()));
    let toml = shop.site().join("site.toml");
    let text = fs::read_to_string(&toml).unwrap();
    fs::write(toml, text.replace(DEFAULT, CHILD)).unwrap();
    let place = shop.site().join("extensions").join(CHILD);
    let own = child("").with("templates/category-boats.html", b"boats");
    let own = own.with("templates/index.html", b"all");
    own.write(&place).unwrap();
    assert_eq!(
        names(&shop, "/category/boats/", 0),
        "used   category-boats  from acme/harbour\n-      category\n\
         there  archive  from whispercms/default\nthere  index  from acme/harbour\n"
    );
    let found = report(&shop, "/nothing/", 0);
    assert_eq!(found["theme"], CHILD);
    assert_eq!(found["parent"], DEFAULT);
    let whose = |at: usize| found["names"][at]["theme"].clone();
    assert_eq!([whose(0), whose(1)], [json!(DEFAULT), json!(CHILD)]);
    // What keeps the two from being one theme is told instead.
    let refused = |reason: &str| {
        assert_eq!(report(&shop, "/", 65)["reason"], reason);
    };
    child("[defaults]\nnone = 1\n").write(&place).unwrap();
    refused("unknown-setting");
    child("").with("assets/a.none", b"").write(&place).unwrap();
    refused("asset-type");
    fs::remove_dir_all(&place).unwrap();
    child("").write(&place).unwrap();
    let theirs = shop.site().join(THEME);
    fs::write(theirs.join("templates/home.html"), "{% if %}").unwrap();
    refused("template-syntax");
    fs::remove_dir_all(theirs).unwrap();
    refused("parent-not-installed");
}

/// No template is said to be used that is not.
#[test]
fn a_site_whose_theme_does_not_choose_by_names_is_told_so() {
    let shop = showing(None);
    let said = names(&shop, "/nothing/", 0);
    let end = "-      404\n-      index\nThe site names no theme, so it has none of them.\n";
    assert!(said.ends_with(end), "{said}");
    assert_eq!(report(&shop, "/", 0)["theme"], Value::Null);
    let itself = packaged().manifest_with("hierarchy = true", "hierarchy = false");
    let shop = showing(Some(&itself));
    let said = names(&shop, "/nothing/", 0);
    let end = "there  404\nthere  index\n\
               The site's theme names its templates itself, so which one it uses is not told here.\n";
    assert!(said.ends_with(end), "{said}");
    assert_eq!(report(&shop, "/", 0)["used"], Value::Null);
}

#[test]
fn a_site_that_cannot_be_read_is_refused() {
    let shop = showing(Some(&packaged()));
    let refused = |reason: &str, status: i32| {
        assert_eq!(report(&shop, "/", status)["reason"], reason);
        assert_ne!(names(&shop, "/", status), "");
    };
    let folder = shop.site().join(THEME);
    fs::write(folder.join("templates/home.html"), "{% if %}").unwrap();
    refused("template-syntax", 65);
    fs::remove_dir_all(&folder).unwrap();
    refused("not-found", 66);
    packaged().write(&folder).unwrap();
    fs::write(shop.site().join("content/posts/bad.md"), "---\n---\n").unwrap();
    refused("invalid-site", 65);
    fs::remove_file(shop.site().join("content/posts/bad.md")).unwrap();
    fs::write(shop.site().join("site.toml"), "schema = 1\n").unwrap();
    refused("invalid-site", 65);
    fs::remove_dir_all(shop.site()).unwrap();
    refused("not-found", 66);
    let wrong = ["theme", "names", "/", "--settings", "missing.toml"];
    assert_status(&shop.whisper(&wrong, &[]), 78);
}
