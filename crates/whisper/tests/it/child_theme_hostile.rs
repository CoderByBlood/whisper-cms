//! Children that are made to do harm (specs/033-child-themes FR-004, FR-024).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use serde_json::Value;
use testkit::packages::Package;

use crate::child::{CHILD, child};
use crate::extensions::{Shop, acme};
use crate::process::text;
use crate::site_repository::assert_status;

/// The codes of the problems that `package` has together with the default theme.
fn problems(shop: &Shop, package: &Package) -> Vec<String> {
    let package = package.clone().signed(&acme()).unwrap();
    let folder = shop.offer("child", &package);
    let args = ["extension", "validate", &folder, "--format", "json"];
    let output = shop.whisper(&args, &[]);
    assert_status(&output, 65);
    let report: Value = serde_json::from_str(&text(&output.stdout)).unwrap();
    let files = report["files"].as_array().unwrap().iter();
    let problems = files.flat_map(|file| file["problems"].as_array().unwrap());
    let codes = problems.map(|one| one["code"].as_str().unwrap().to_owned());
    codes.collect()
}

/// `parent:` leads to templates of the parent and nowhere else.
#[test]
fn the_name_of_an_original_is_never_a_path() {
    let shop = Shop::new();
    let names = [
        "parent:",
        "parent:nothing",
        "parent:layout.html",
        "parent:../extension",
        "parent:/etc/passwd",
        "parent:parent:layout",
        "PARENT:layout",
        "whispercms/default:layout",
    ];
    for name in names {
        for tag in ["extends", "include"] {
            let page = format!("{{% {tag} \"{name}\" %}}");
            let own = child("").with("templates/page.html", page.as_bytes());
            let found = problems(&shop, &own);
            assert_eq!(found.len(), 1, "{tag} {name}: {found:?}");
        }
    }
    // Each of two needs the other.
    let own = child("").with(
        "templates/parts/footer.html",
        b"{% include \"parent:layout\" %}",
    );
    assert_eq!(problems(&shop, &own), ["template-circle"]);
}

/// What names the parent is a name.
#[test]
fn the_name_of_a_parent_is_never_a_path() {
    let shop = Shop::new();
    for parent in [
        "../default",
        "/etc/passwd",
        "whispercms/../default",
        "",
        "a/b/c",
    ] {
        let own = Package::child(CHILD, "0.1.0", (parent, "^0.1"));
        let found = problems(&shop, &own);
        assert_eq!(found, ["invalid-value"], "{parent}");
    }
}
