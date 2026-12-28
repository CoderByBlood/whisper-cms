//! Process tests of the order of plugins (specs/026-plugin-response-proposals US5, research R11).

use serde_json::json;

use crate::extension_load::told;
use crate::extensions::Shop;
use crate::process::text;
use crate::proposals::{RequestReceived, ResponseAnswering, insert, page_theme, plugin, site};
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, configuration};

/// Two plugins that want the same header, `beta/b` with an earlier event, and add to one place.
fn rivals() -> Site {
    let says = |value: &str| {
        (
            format!(r#"{{"header":["x-robots-tag","{value}"]}}"#),
            insert("body-end", &format!(r#""html":"<p>{value}</p>""#)),
        )
    };
    let ((a, a_html), (b, b_html)) = (says("noindex"), says("nofollow"));
    // Packages are of one publisher here, so the second is named to come later.
    let first = plugin(
        "acme/a",
        &[(ResponseAnswering, &a), (ResponseAnswering, &a_html)],
    );
    let second = plugin(
        "acme/b",
        &[(RequestReceived, &b), (RequestReceived, &b_html)],
    );
    site(&[("acme/a", &first), ("acme/b", &second)])
}

/// Names `order` in the configuration of `site`.
fn ordered(site: &Site, order: &str) {
    let toml = configuration(Some(THEME));
    let toml = toml.replace("[site]\n", &format!("[site]\nplugin_order = [{order}]\n"));
    site.commit("main", &[("site.toml", toml.as_bytes())]);
}

/// Scenarios 1 and 2: the plugins' order decides, whatever the order of their events is.
#[test]
fn the_order_of_the_site_decides_which_plugin_wins() {
    let site = rivals();
    for (order, winner, html) in [
        (None, "noindex", "<p>noindex</p><p>nofollow</p>"),
        (
            Some("\"acme/b\""),
            "nofollow",
            "<p>nofollow</p><p>noindex</p>",
        ),
    ] {
        if let Some(order) = order {
            ordered(&site, order);
        }
        let server = Serving::pulled(&site, &[]);
        let reply = server.get("/about/");
        assert_eq!(reply.header("x-robots-tag"), Some(winner));
        let page = reply.text();
        assert!(page.contains(&format!("{html}</body>")), "{page}");
        follows_the_schema(&server.report);
        // Each handles an event of its own here.
        assert_eq!(
            server.report["extensions"]["handlers"],
            json!([
                { "event": "request.received", "extensions": ["acme/b"] },
                { "event": "response.answering", "extensions": ["acme/a"] },
            ])
        );
    }
}

#[test]
fn a_start_says_in_which_order_handlers_run() {
    let notice = insert("body-end", r#""html":"<p>A</p>""#);
    let [a, b] = ["acme/a", "acme/b"].map(|id| plugin(id, &[(RequestReceived, &notice)]));
    let site = site(&[("acme/a", &a), ("acme/b", &b)]);
    let (output, errors) = told(&site);
    let line = "\nhandlers    request.received acme/a acme/b\n";
    assert!(output.contains(line), "{output}{errors}");
    ordered(&site, "\"acme/b\", \"acme/a\"");
    assert_status(&site.pull(&[]), 0);
    let (output, errors) = told(&site);
    let line = "\nhandlers    request.received acme/b acme/a\n";
    assert!(output.contains(line), "{output}{errors}");
}

/// Scenario 3.
#[test]
fn an_order_that_names_what_cannot_run_is_reported_at_its_place() {
    let shop = Shop::new();
    let notice = insert("body-end", r#""html":"<p>A</p>""#);
    let plugin = plugin("acme/a", &[(RequestReceived, &notice)]);
    for (name, package) in [("theme", &page_theme("")), ("a", &plugin)] {
        let folder = shop.offer(name, package);
        shop.run(&["install", &folder], 0);
    }
    let file = shop.site().join("site.toml");
    let toml = std::fs::read_to_string(&file).unwrap();
    let validate = |order: &str| {
        let named = format!("[site]\nplugin_order = [{order}]\n");
        std::fs::write(&file, toml.replace("[site]\n", &named)).unwrap();
        let output = shop.whisper(&["validate", "--site", "site/repository"], &[]);
        assert_status(&output, 78);
        text(&output.stderr) + &text(&output.stdout)
    };
    let twice = validate("\"acme/a\", \"acme/a\"");
    assert!(twice.contains("site.plugin_order"), "{twice}");
    // The plugin requires a grant, which is another problem.
    let wrong = validate("\"acme/a\", \"acme/plain\", \"acme/gone\"");
    for part in [
        "not-a-plugin",
        "plugin-not-installed",
        "`acme/plain`",
        "`acme/gone`",
    ] {
        assert!(wrong.contains(part), "{part}: {wrong}");
    }
}
