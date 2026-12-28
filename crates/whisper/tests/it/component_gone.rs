//! Content outlives the plugins whose components it uses (specs/036-content-components US3, SC-003).

use testkit::packages::Package;

use crate::components::{add, add_shop, commit_texts, offering, plain};
use crate::extension_load::commit;
use crate::extensions::acme;
use crate::searching::post;
use crate::serving::Serving;
use crate::site_repository::Site;

/// A site with 200 posts that use components, and without their plugin.
fn site() -> Site {
    let site = plain(&[], &[]);
    let posts = (300..500).map(|n| {
        let body = format!(
            "<acme-shop-notice kind=\"warning\">\n\nWords **w{n}**.\n\n</acme-shop-notice>\n\n\
             <acme-shop-facts time=\"77\" difficulty=\"hard\" />\n\nPress <acme-shop-key>K{n}</acme-shop-key>.\n"
        );
        let text = post(1, &format!("P{n}"), "", &body);
        (format!("content/posts/p{n}.md"), text)
    });
    commit_texts(&site, &posts.collect::<Vec<_>>());
    site
}

/// Checks each post of `site`: it has every word of the insides, and what is `there` of components, but nothing
/// that is `gone`.
fn check(site: &Site, there: &[&str], gone: &[&str]) {
    let server = Serving::pulled(site, &[]);
    for n in 300..500 {
        let page = server.get(&format!("/2025/12/01/p{n}/"));
        assert_eq!(page.status, 200, "{n}");
        let page = page.text();
        assert!(
            page.contains(&format!("Words <strong>w{n}</strong>.")),
            "{page}"
        );
        assert!(page.contains(&format!("K{n}")), "{page}{}", server.log());
        let page = page.replace(&n.to_string(), "");
        for part in there {
            assert!(page.contains(part), "`{part}` in {page}{}", server.log());
        }
        for part in gone.iter().chain(&["acme-shop", "kind"]) {
            assert!(!page.contains(part), "`{part}` in {page}");
        }
    }
}

const SHOWN: [&str; 4] = ["Warning", "Time: 77", "<li>hard</li>", "<kbd>K</kbd>"];

const GONE: [&str; 5] = ["arning", "Time", "77", "hard", "kbd"];

/// Scenarios 1 to 3: no plugin, one that the site does not trust, and the plugin, without a change of content.
#[test]
fn content_is_served_without_the_plugin_and_whole_when_it_is_there() {
    let site = site();
    check(&site, &[], &GONE);
    commit(
        &site,
        "acme/shop",
        &offering("acme/shop").signed(&acme()).unwrap(),
    );
    check(&site, &[], &GONE);
    add_shop(&site);
    check(&site, &SHOWN, &[]);
}

/// FR-012, and scenario 4 of US5: a plugin that was changed by others, and a version with other components.
#[test]
fn content_is_served_with_a_damaged_plugin_and_with_a_newer_one() {
    let site = site();
    add_shop(&site);
    let damaged = offering("acme/shop").signed(&acme()).unwrap();
    commit(&site, "acme/shop", &damaged.with("module.wasm", b"changed"));
    check(&site, &[], &GONE);

    // Without `facts`, and `notice` no longer has the value `kind`.
    let notice = "\n[components.notice]\ndescription = \"A notice\"\ninside = true\nform = \"<blockquote>{{ inside }}</blockquote>\"\n";
    let key = "\n[components.key]\ndescription = \"A key\"\ninside = true\ninline = true\nform = \"<b>{{ inside }}</b>\"\n";
    let newer = Package::plugin("acme/shop", "2.0.0").manifest_with("\"^0.3\"", "\"^0.3.13\"");
    add(&site, "acme/shop", newer.stating(&format!("{notice}{key}")));
    check(
        &site,
        &["<b>K</b>"],
        &[&GONE[..], &["<blockquote"]].concat(),
    );
}
