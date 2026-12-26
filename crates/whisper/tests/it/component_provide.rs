//! What a plugin with components is to its owners: in the reports, without code that runs, and without a grant
//! (specs/036-content-components US5; the starters with their component are in `starter.rs`).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use serde_json::Value;
use testkit::packages::Package;

use crate::components::{add_shop, offering, plain};
use crate::extension_load::codes;
use crate::extensions::{Shop, acme};
use crate::serve::follows_the_schema;
use crate::serving::Serving;

/// What the reports show of two of the components.
const LINES: [&str; 3] = [
    "\ncomponents for content\n  acme-shop-button  For tests\n    to              address, as of a link, required\n",
    "\n  acme-shop-facts  For tests\n    time           whole number, from 1 to 100, required\n    \
     difficulty     easy or hard\n",
    "\n  acme-shop-notice  For tests\n    kind            note or warning; \"note\" if left out\n",
];

/// The tags of the components in `listed`.
fn tags(listed: &Value) -> Vec<&str> {
    let all = listed.as_array().unwrap().iter();
    all.map(|one| one["tag"].as_str().unwrap()).collect()
}

/// FR-016: owners see the components when they check a plugin, install it, and start the site.
#[test]
fn the_reports_list_the_components_of_a_plugin() {
    let shop = Shop::new();
    let signed = offering("acme/shop").signed(&acme());
    let folder = shop.offer("some", &signed.unwrap());
    let of_site = ["--site", "site/repository"];
    let expected = [
        "acme-shop-button",
        "acme-shop-day",
        "acme-shop-facts",
        "acme-shop-key",
        "acme-shop-notice",
        "acme-shop-picture",
    ];
    for (command, more) in [("validate", &[][..]), ("install", &of_site[..])] {
        let args = [&[command, &folder], more].concat();
        let (output, _) = shop.run(&args, 0);
        for lines in LINES {
            assert!(output.contains(lines), "{command}: {lines} in {output}");
        }
        let report = shop.report(&args, 0);
        let listed = &report["extension"]["components"];
        assert_eq!(tags(listed), expected, "{command}");
        assert_eq!(listed[2]["example"], "<acme-shop-facts time=\"1\" />");
    }
    let without = shop.offer(
        "without",
        &Package::plugin("acme/none", "1.0.0")
            .signed(&acme())
            .unwrap(),
    );
    let (output, _) = shop.run(&["validate", &without], 0);
    assert!(!output.contains("components"), "{output}");

    let site = plain(
        &[("a", "<acme-shop-notice>\n\nHot\n\n</acme-shop-notice>\n")],
        &[],
    );
    add_shop(&site);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    // It has no grant, asks for none, and handles nothing, and its component is shown.
    let loaded = &server.report["extensions"]["loaded"][0];
    assert_eq!(tags(&loaded["components"]), expected);
    for none in ["capabilities", "denied", "events"] {
        assert_eq!(loaded[none].as_array().unwrap().len(), 0, "{none}");
    }
    let page = server.get("/2025/12/28/a/").text();
    assert!(page.contains("<strong>Note</strong>"), "{page}");
}

/// A mistake in a form is told at its place, before anybody installs it.
#[test]
fn a_mistake_in_a_form_is_told_at_its_place() {
    let shop = Shop::new();
    let notice =
        "\n[components.notice]\ndescription = \"x\"\nform = '''\n<p>x</p>\n<p>{{ knid }}</p>'''\n";
    let plugin = Package::plugin("acme/odd", "1.0.0");
    let plugin = plugin
        .manifest_with("\"^0.3\"", "\"^0.3.13\"")
        .stating(notice);
    let folder = shop.offer("odd", &plugin.signed(&acme()).unwrap());
    let (_, told) = shop.run(&["validate", &folder], 65);
    assert!(told.contains("error[component-form]"), "{told}");
    assert!(
        told.contains("`components.\"notice\".form`, line 2, column 4: `knid` is not a value of this component"),
        "{told}"
    );
    assert_eq!(codes(&shop), [""; 0]);
}
