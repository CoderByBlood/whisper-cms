//! Process tests of a plugin that adds to feeds, in both languages (specs/031-feeds US9, SC-010).

#![expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::collections::BTreeSet;

use domain::extension::Health;
use domain::feed::ELEMENTS;
use serde_json::Value;
use testkit::http::Reply;
use testkit::packages::Package;

use crate::extension_load::commit;
use crate::extensions::Shop;
use crate::proposals::{RequestReceived, insert, plugin};
use crate::sdk::{build, fixture, test_report, tests_project};
use crate::sdk_serve::{built, said_by};
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::Site;
use crate::subscribing::{Subscribed, subscribed};
use crate::theme_parity::{example, site_of};

const ID: &str = "fixtures/feeds";
const LANGUAGES: [&str; 2] = ["rust", "assemblyscript"];

/// The grants of the theme `name` and of `plugins`, each of all that it asks for.
fn granted(name: &str, plugins: &[(&str, &Package)]) -> String {
    let theme = (format!("fixtures/{name}"), "\"log\", \"read-content\"");
    let all = "\"log\", \"observe-requests\", \"propose-responses\"";
    let plugins = plugins.iter().map(|(id, _)| ((*id).to_owned(), all));
    let tables = Some(theme).into_iter().chain(plugins);
    tables.fold(
        "schema = 1\nkind = \"grants\"\n".to_owned(),
        |text, (id, grants)| format!("{text}\n[grants.\"{id}\"]\ncapabilities = [{grants}]\n"),
    )
}

/// The example site through `theme`, the fixture `name`, with `plugins`.
fn site(name: &str, theme: &Package, plugins: &[(&str, &Package)]) -> Site {
    let site = site_of(
        &example(),
        &format!("fixtures/{name}"),
        theme,
        "\"log\", \"read-content\"",
    );
    let grants = granted(name, plugins);
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    for (id, package) in plugins {
        commit(&site, id, package);
    }
    site
}

/// The feed at `path`, and what a developer is told of the proposals for it.
fn feed(server: &Serving, path: &str) -> (Subscribed, String, String) {
    assert_eq!(
        server.report["theme"]["state"], "active",
        "{}",
        server.report
    );
    let reply = server.get_in_time(path, |reply| {
        let told = reply.header("x-whisper-proposals");
        told.is_some_and(|told| told.contains(" applied"))
    });
    let told = reply.header("x-whisper-proposals").unwrap_or_default();
    let feed = subscribed(&reply);
    assert_eq!(
        reply.header("x-robots-tag").is_some(),
        told.contains("x-robots-tag applied"),
        "{path}"
    );
    (feed, reply.text(), told.to_owned())
}

#[test]
fn both_languages_have_every_element_and_the_host_takes_each() {
    let shop = Shop::new();
    let parts: Vec<String> = (0..4)
        .map(|part| {
            format!("\n[[test.step]]\nsend = \"request.received\"\npath = \"/every/{part}/\"\n")
        })
        .collect();
    let steps = format!("format = 1\n\n[[test]]\nname = \"t\"\n{}", parts.concat());
    let proposed = LANGUAGES.map(|language| {
        let out = format!("feeds-{language}");
        let report = build(&shop, &fixture(language, "feeds"), &out, 0);
        // On a host of before feeds, it works without them.
        assert_eq!(report["manifest"]["requires_host_interface"], "^0.3.2");
        let project = tests_project(&shop, &format!("all-{language}"), &[("t.toml", &steps)]);
        let package = arg(&shop.work().join(out));
        let report = test_report(&shop, &[&arg(&project), "--package", &package], 0);
        let steps = report["files"][0]["tests"][0]["steps"].as_array().unwrap();
        let proposals = steps.iter().flat_map(|step| {
            assert_eq!(step["refused"], serde_json::json!({}), "{step}");
            step["proposals"].as_array().unwrap().clone()
        });
        proposals.collect::<Vec<Value>>()
    });
    assert_eq!(proposed[0], proposed[1]);
    let named = |one: &Value| {
        let part = |name| one[name].as_str().unwrap().to_owned();
        (part("insert"), part("element"))
    };
    let found: BTreeSet<_> = proposed[0].iter().map(named).collect();
    let all = ELEMENTS.iter().flat_map(|rule| {
        let places = rule.places.iter();
        places.map(|place| (place.as_str().to_owned(), rule.name.to_owned()))
    });
    assert_eq!(found, all.collect());
    // With every attribute that there is.
    for rule in ELEMENTS {
        let of_it = proposed[0].iter().filter(|one| one["element"] == rule.name);
        let given: BTreeSet<_> = of_it
            .filter_map(|one| one["attributes"].as_object())
            .flat_map(|attributes| attributes.keys().cloned())
            .collect();
        let has = rule.attributes.iter().map(|one| one.name.to_owned());
        assert_eq!(given, has.collect(), "{}", rule.name);
    }
}

#[test]
fn a_plugin_in_rust_adds_to_every_feed() {
    adds_to_every_feed("rust");
}

#[test]
fn a_plugin_in_assemblyscript_adds_to_every_feed() {
    adds_to_every_feed("assemblyscript");
}

fn adds_to_every_feed(language: &str) {
    let theme = built("rust", "theme-feeds");
    let own = built(language, "feeds");
    // One that knows only pages, as those of before feeds.
    let html = insert("body-end", "\"html\":\"<p>PAGE</p>\"");
    let old = plugin("fixtures/old", &[(RequestReceived, &html)]);
    let with = site("theme-feeds", &theme, &[(ID, &own), ("fixtures/old", &old)]);
    let server = Serving::start(&with, &["--development", "--log", "info"]);
    let plain = Serving::start(&site("theme-feeds", &theme, &[]), &["--development"]);

    // What the theme makes, also at an address of its own.
    for path in ["/feed/", "/podcast/"] {
        let ((feed, text, told), (without, ..)) = (feed(&server, path), feed(&plain, path));
        assert!(feed.about.title.starts_with("Mine: "));
        assert_eq!(told.matches(" applied").count(), 6, "{path}: {told}");
        assert!(
            told.contains("fixtures/old html body-end not-here"),
            "{told}"
        );
        assert!(!text.contains("PAGE"), "{text}");
        assert_eq!(text.matches("<category>everything</category>").count(), 1);
        assert_eq!(text.matches("<ttl>60</ttl>").count(), 1);
        let entries = feed.entries.len();
        assert_eq!(text.matches(">Ada</dc:creator>").count(), entries);
        assert_eq!(text.matches("<category>a post</category>").count(), entries);
        assert!(!text.contains("a page"));
        for (one, before) in feed.entries.iter().zip(&without.entries) {
            let end = "<p>Thank you, <a href=\"https://example.com/about/\">all</a></p>";
            assert_eq!(one.body, format!("{}\n{end}", before.body));
            assert_eq!(one.summary, before.summary);
            assert_eq!(one.identity, before.identity);
        }
    }
    let (atom, text, told) = feed(&server, "/category/guides/feed/atom/");
    assert!(told.contains("element feed not-here"), "{told}");
    assert!(text.contains("<category term=\"everything\"/>") && !text.contains("ttl"));
    let good = |body: &str| body.starts_with("<p>Hello</p>") && body.contains("Thank you, ");
    assert!(atom.entries.iter().all(|one| good(&one.body)), "{text}");

    // A page has nothing of it, and a plugin that fails adds nothing.
    let page = server.get("/about/");
    assert!(page.text().contains("PAGE") && page.header("x-robots-tag").is_none());
    let trapped = feed(&server, "/feed/?do=trap");
    let theirs = trapped.2.replace("fixtures/old html body-end not-here", "");
    assert_eq!(theirs, "", "the plugin and the theme both fail");
    let built_in = trapped.0;
    assert!(!built_in.about.title.starts_with("Mine: "));

    let log = server.log_with(&["sent=null", "answering=rss", "answering=atom"]);
    let said = said_by(&log, ID);
    for line in [
        "request=rss",
        "request=atom",
        "request=null",
        "answering=null",
        "sent=rss",
    ] {
        assert!(said.iter().any(|one| one == line), "{line}: {said:?}");
    }
    let refused = said.iter().find(|line| line.contains("refused")).unwrap();
    assert!(
        refused.contains("begin with `/` or `https://`"),
        "{refused}"
    );
    assert!(!log.contains("an addition is refused"), "{log}");
}

/// The built-in feed of a theme that makes none has what a plugin adds, until the site takes the plugin's grant back.
#[test]
fn a_built_in_feed_has_what_plugins_add_until_they_may_not() {
    let theme = built("rust", "theme-small");
    let ttl = insert("feed", r#""element":"ttl","text":"7""#);
    let plugin = plugin("fixtures/ttl", &[(RequestReceived, &ttl)]);
    let site = site("theme-small", &theme, &[("fixtures/ttl", &plugin)]);
    let shown = || feed(&Serving::pulled(&site, &[]), "/feed/");
    let (with, text, _) = shown();
    assert_ne!(with.entries.len(), 0);
    assert_eq!(text.matches("<ttl>7</ttl>").count(), 1, "{text}");
    let grants = granted("theme-small", &[]);
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let (without, plain, _) = shown();
    assert_eq!(without, with);
    assert_eq!(plain, text.replace("<ttl>7</ttl>", ""));
}

/// A plugin that failed too often is left out of the built-in feed, which others still add to.
#[test]
fn a_built_in_feed_has_nothing_of_a_plugin_in_quarantine() {
    let theme = built("rust", "theme-small");
    let own = built("rust", "feeds");
    let ttl = insert("feed", r#""element":"ttl","text":"7""#);
    let other = plugin("fixtures/ttl", &[(RequestReceived, &ttl)]);
    let plugins = [(ID, &own), ("fixtures/ttl", &other)];
    let server = Serving::start(&site("theme-small", &theme, &plugins), &["--development"]);
    let of_it = |reply: &Reply| {
        let told = reply.header("x-whisper-proposals");
        told.is_some_and(|told| told.contains("fixtures/feeds element"))
    };
    // The other one adds also when a busy machine is too slow for this one.
    let first = server.get_in_time("/feed/", of_it);
    assert!(of_it(&first), "{:?}: {}", first.headers, server.log());
    let adds = |path| {
        let (_, text, told) = feed(&server, path);
        assert!(text.contains("<ttl>"), "{text}");
        told.contains("fixtures/feeds element")
    };
    for _ in 0..Health::FAILURES {
        assert!(!adds("/feed/?do=trap"));
    }
    // Now it is not even asked.
    let (_, text, told) = feed(&server, "/feed/");
    assert!(text.contains("<ttl>7</ttl>"), "{text}");
    assert_eq!(told, "fixtures/ttl element feed applied");
}
