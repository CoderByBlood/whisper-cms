//! Process tests of the theme's last word (specs/026-plugin-response-proposals US3, FR-018).

use domain::proposal::AcceptanceRule;
use testkit::packages::Package;

use crate::extensions::{Shop, acme};
use crate::process::text;
use crate::proposals::{
    ContentResolved, RequestReceived, insert, page_theme, plugin, script, site_of, themed,
};
use crate::serving::Serving;
use crate::site_repository::assert_status;
use crate::themes::{THEME, theme};

/// A plugin with something for each rule of a theme, but for what leads elsewhere.
fn everything() -> Package {
    let place = |place: &str, name: &str| {
        let rest = if place.starts_with("head") {
            format!(r#""meta":{{"name":"{name}","content":"{place}"}}"#)
        } else {
            format!(r#""html":"<p>{place}</p>""#)
        };
        insert(place, &rest)
    };
    let all = [
        r#"{"header":["x-robots-tag","noindex"]}"#.to_owned(),
        r#"{"header":["content-security-policy","img-src 'self'"]}"#.to_owned(),
        script(),
        place("head-start", "author"),
        place("head-end", "description"),
        place("body-start", ""),
        place("body-end", ""),
    ];
    let all: Vec<_> = all
        .iter()
        .map(|one| (RequestReceived, one.as_str()))
        .collect();
    plugin("acme/adds", &all)
}

/// Which of the rules `server` applies to `/about/`.
fn applied(server: &Serving) -> Vec<&'static str> {
    let reply = server.get("/about/");
    let text = reply.text();
    let policy = |(name, value): &(String, String)| {
        name == "content-security-policy" && value == "img-src 'self'"
    };
    [
        ("headers", reply.header("x-robots-tag").is_some()),
        ("content_policy", reply.headers.iter().any(policy)),
        ("scripts", text.contains("<script src")),
        ("head_start", text.contains("content=\"head-start\"")),
        ("head_end", text.contains("content=\"head-end\"")),
        ("body_start", text.contains("<p>body-start</p>")),
        ("body_end", text.contains("<p>body-end</p>")),
    ]
    .into_iter()
    .filter_map(|(key, there)| there.then_some(key))
    .collect()
}

/// Scenarios 1 and 5, each rule switched off alone.
#[test]
fn a_theme_accepts_all_but_what_it_refuses() {
    let plugin = everything();
    let all = [
        "headers",
        "content_policy",
        "scripts",
        "head_start",
        "head_end",
        "body_start",
        "body_end",
    ];
    let server = |more: &str| {
        let site = site_of(&page_theme(more), &[("acme/adds", &plugin)]);
        applied(&Serving::start(&site, &[]))
    };
    assert_eq!(server(""), all);
    for refused in all {
        let mut rest = all.to_vec();
        // The script is at the end of the body.
        rest.retain(|key| *key != refused && !(refused == "body_end" && *key == "scripts"));
        assert_eq!(server(&format!("\n[accepts]\n{refused} = false\n")), rest);
    }
}

#[test]
fn a_theme_refuses_statuses_and_redirects() {
    for (key, proposal, status) in [
        ("status", r#"{"status":410}"#, 410),
        ("redirect", r#"{"redirect":"/"}"#, 302),
    ] {
        let plugin = plugin("acme/leads", &[(ContentResolved, proposal)]);
        for (more, status) in [
            (String::new(), status),
            (format!("\n[accepts]\n{key} = false\n"), 200),
        ] {
            let site = site_of(&page_theme(&more), &[("acme/leads", &plugin)]);
            let server = Serving::start(&site, &[]);
            assert_eq!(server.get("/about/").status, status, "{more}");
        }
    }
}

/// Scenarios 2 and 3.
#[test]
fn the_theme_and_then_the_first_plugin_win() {
    let answer = r#"{"template":"page","headers":[["Content-Language","de"],["Link","</a>; rel=next"],["Cache-Control","max-age=60"]],"context":{"found":{"$value":"found"}}}"#;
    let first = [
        r#"{"header":["content-language","fr"]}"#,
        r#"{"header":["link","</b/>; rel=prefetch"]}"#,
        r#"{"header":["cache-control","max-age=900"]}"#,
        r#"{"header":["x-robots-tag","noindex"]}"#,
    ];
    let first = plugin("acme/a", &first.map(|one| (RequestReceived, one)));
    let second = r#"{"header":["x-robots-tag","nofollow"]}"#;
    let second = plugin("acme/b", &[(RequestReceived, second)]);
    let site = site_of(
        &themed(&[answer], ""),
        &[("acme/a", &first), ("acme/b", &second)],
    );
    let server = Serving::start(&site, &[]);
    let reply = server.get("/about/");
    let all = |name: &str| {
        let named = reply.headers.iter().filter(|(one, _)| one == name);
        named.map(|(_, value)| value.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(all("content-language"), ["de"]);
    assert_eq!(all("link"), ["</a>; rel=next", "</b/>; rel=prefetch"]);
    assert_eq!(all("cache-control"), ["max-age=60"]);
    assert_eq!(all("x-robots-tag"), ["noindex"]);
}

/// FR-018: a package that knows nothing of proposals, for the host interface before them.
#[test]
fn a_theme_made_before_proposals_goes_on_working() {
    let module = testkit::packages::modules::answering(&[], &[&crate::themes::everything("page")]);
    let old = theme(&["GET fallback"], &module)
        .with("templates/page.html", crate::proposals::PAGE.as_bytes())
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^0.3.1\"")
        .signed(&crate::extensions::acme())
        .unwrap();
    let notice = insert("body-end", r#""html":"<p>Notice</p>""#);
    let plugin = plugin("acme/adds", &[(RequestReceived, &notice)]);
    let server = Serving::start(&site_of(&old, &[("acme/adds", &plugin)]), &[]);
    assert!(
        server
            .get("/about/")
            .text()
            .contains("<p>Notice</p></body>")
    );
}

/// Scenario 6.
#[test]
fn reports_say_what_a_theme_accepts_and_whom_it_never_listens_to() {
    let shop = Shop::new();
    let refused = AcceptanceRule::ALL
        .iter()
        .map(|rule| format!("{} = false\n", rule.key()));
    let refused: String = refused.collect();
    let feeds = AcceptanceRule::FEEDS
        .iter()
        .map(|rule| format!("{} = false\n", rule.key()));
    let feeds: String = feeds.collect();
    let deaf = page_theme(&format!("\n[accepts]\n{refused}\n[accepts.feeds]\n{feeds}"))
        .manifest_with("\"^0.3\"", "\"^0.3.12\"")
        .signed(&acme())
        .unwrap();
    let some = page_theme("\n[accepts]\nscripts = false\nbody_start = false\n");
    let folder = shop.offer("some", &some);
    let (output, _) = shop.run(&["validate", &folder], 0);
    let line = "does not accept from plugins\n  scripts, body_start\n";
    assert!(output.contains(line), "{output}");
    let report = shop.report(&["validate", &folder], 0);
    let keys = &report["extension"]["not_accepted"];
    assert_eq!(*keys, serde_json::json!(["scripts", "body_start"]));
    // For feeds it says nothing else, so what both have holds for both (specs/031-feeds).
    assert_eq!(
        report["extension"]["not_accepted_in_feeds"],
        serde_json::json!([])
    );
    let (output, _) = shop.run(&["validate", &shop.offer("deaf", &deaf)], 0);
    let line = "does not accept from plugins for feeds\n  status, redirect, headers, content_policy, feed, entry, \
                entry_text_start, entry_text_end\n";
    assert!(output.contains(line), "{output}");
    let plugin = plugin("acme/adds", &[(RequestReceived, &script())]);
    for (name, package) in [("deaf", &deaf), ("adds", &plugin)] {
        let folder = shop.offer(name, package);
        let (output, _) = shop.run(&["install", &folder], 0);
        assert_eq!(
            output.contains("does not accept"),
            name == "deaf",
            "{output}"
        );
    }
    let site = shop.site();
    let toml = std::fs::read_to_string(site.join("site.toml")).unwrap();
    let named = format!("[site]\ntheme = \"{THEME}\"\n");
    std::fs::write(site.join("site.toml"), toml.replace("[site]\n", &named)).unwrap();
    let grants = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/adds\"]\n\
                  capabilities = [\"observe-requests\", \"propose-responses\"]\n";
    std::fs::write(site.join("policy/grants.toml"), grants).unwrap();
    let output = shop.whisper(&["validate", "--site", "site/repository"], &[]);
    assert_status(&output, 0);
    let told = text(&output.stderr);
    assert!(told.contains("never-accepted"), "{told}");
    assert!(
        told.contains("accepts nothing of what the plugin `acme/adds`"),
        "{told}"
    );
}
