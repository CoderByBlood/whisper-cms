//! A plugin that looks up published content in every phase that can, once in each language: both give the same
//! manifest, the same answers, and the same pages (specs/038-sitemaps-discovery US10, FR-032, FR-034).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::path::Path;

use serde_json::{Value, json};
use testkit::packages::Package;

use crate::callers::call;
use crate::extensions::Shop;
use crate::proposals::page_theme;
use crate::sdk::{build, fixture, test_report, tests_project};
use crate::sdk_serve::built;
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::Site;
use crate::theme_parity::{example, site_with};
use crate::themes::THEME;

pub const ID: &str = "fixtures/content";
const AT: &str = "/_whisper/plugins/fixtures/content/ask/";

/// A page that shows nothing of what was found, so that a listing has it too.
pub const PAGE: &str = "<!DOCTYPE html>\n<html lang=\"en\"><head><title>{{ found.kind }}</title></head>\n<body></body></html>\n";

/// The languages, as the fixtures' folders name them.
pub const LANGUAGES: [&str; 2] = ["rust", "assemblyscript"];

/// The manifest that the build writes.
const MANIFEST: &str = r#"schema = 1
id = "fixtures/content"
version = "0.1.0"
kind = "plugin"
host_interface = "^0.3.15"
name = "Content"
description = "Looks up published content in every phase that can."
license = "Apache-2.0"
events = ["request.received", "content.resolved", "response.answering"]

[capabilities.log]
need = "optional"

[capabilities.observe-requests]
need = "required"

[capabilities.propose-responses]
need = "required"

[capabilities.read-content]
need = "optional"

[capabilities.serve-endpoints]
need = "required"

[endpoints.ask]
method = "GET"
path = "ask/{what}"
description = "Answers with what a lookup gave."
"#;

/// Everything that the plugin can be asked, and that it answers.
pub const ASKED: [&str; 12] = [
    "item", "text", "missing", "hidden", "posts", "recipes", "words", "pages", "around",
    "listings", "shown", "often",
];

/// `value` without what is `null`, `false`, or empty, which one SDK writes and the other leaves out.
fn told(value: Value) -> Value {
    let empty = |value: &Value| {
        let none = value.as_object().is_some_and(serde_json::Map::is_empty);
        value.is_null() || *value == json!(false) || *value == json!([]) || none
    };
    match value {
        Value::Object(fields) => {
            let fields = fields.into_iter().map(|(name, value)| (name, told(value)));
            Value::Object(fields.filter(|(_, value)| !empty(value)).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(told).collect()),
        value => value,
    }
}

/// A theme whose pages show nothing of what was found.
pub fn theme() -> Package {
    page_theme("").with("templates/page.html", PAGE.as_bytes())
}

/// What the plugin needs, as policy writes it.
pub const NEEDS: &str = "\"observe-requests\", \"propose-responses\", \"serve-endpoints\"";

/// A server of the site in `folder` with `package`, which is granted `read-content` or not.
pub fn serving(folder: &Path, package: &Package, granted: bool) -> (Site, Serving) {
    let grants = if granted {
        format!("{NEEDS}, \"read-content\"")
    } else {
        NEEDS.to_owned()
    };
    let theme = theme();
    let extensions = [(THEME, &theme, "\"log\""), (ID, package, &grants)];
    let site = site_with(folder, THEME, &extensions);
    let server = Serving::start(&site, &[]);
    (site, server)
}

/// The bytes that the plugin on `server` answers when it is asked for `what`.
pub fn at(server: &Serving, what: &str) -> Vec<u8> {
    let reply = call(server.address, "GET", &format!("{AT}{what}"), &[], b"");
    assert_eq!(reply.status, 200, "{what}: {}", server.log());
    reply.body
}

/// What the plugin on `server` answers when it is asked for `what`.
fn answer(server: &Serving, what: &str) -> Value {
    told(serde_json::from_slice(&at(server, what)).unwrap())
}

/// The content of the element `name` that the plugin adds to `page`.
fn meta<'a>(page: &'a str, name: &str) -> &'a str {
    let start = format!("<meta name=\"{name}\" content=\"");
    let (_, rest) = page.split_once(&start).unwrap_or(("", "none\""));
    rest.split('"').next().unwrap_or_default()
}

#[test]
fn both_languages_read_the_same_in_every_phase() {
    let packages = LANGUAGES.map(|language| built(language, "content"));
    let mut answers = Vec::new();
    for (language, package) in LANGUAGES.iter().zip(&packages) {
        assert_eq!(package.text("extension.toml"), MANIFEST, "{language}");
        let (_site, server) = serving(&example(), package, true);
        let page = server.get("/recipes/soup/").text();
        // Before the content is found, nobody knows what the page shows.
        assert_eq!(meta(&page, "received"), "nothing", "{language}: {page}");
        assert_eq!(meta(&page, "resolved"), "Soup: Hot", "{language}");
        assert_eq!(meta(&page, "answering"), "Soup: Hot", "{language}");
        let listing = server.get("/").text();
        assert_eq!(meta(&listing, "answering"), "nothing", "{language}");
        answers.push(ASKED.map(|what| (what, answer(&server, what))));
        // What a plugin may not ask ends its call.
        let body = call(server.address, "GET", &format!("{AT}body"), &[], b"");
        assert_eq!(body.status, 500, "{language}");
    }
    assert_eq!(answers[0], answers[1]);
    let of = |what: &str| {
        let mut all = answers[0].iter();
        &all.find(|(asked, _)| *asked == what).unwrap().1
    };
    let soup = of("item");
    let expected = [
        ("/title", json!("Soup")),
        ("/address", json!("/recipes/soup/")),
        ("/type", json!("recipes")),
        ("/author", json!("ana")),
        ("/date", json!("2026-12-10T00:00:00Z")),
        ("/fields/servings", json!(4)),
        ("/fields/steps", json!(["Cut", "Cook & <stir>"])),
        ("/fields/goes_with/title", json!("Bread")),
        ("/media/photo/alt", json!("Soup")),
    ];
    for (at, value) in expected {
        assert_eq!(soup.pointer(at), Some(&value), "{at}: {soup}");
    }
    assert_eq!((soup.get("text"), soup.get("body")), (None, None));
    assert_eq!(of("text")["text"], json!("Hot"));
    for nothing in ["missing", "hidden", "shown"] {
        assert_eq!(*of(nothing), Value::Null, "{nothing}");
    }
    let titles = |what: &str| -> Vec<&str> {
        let items = of(what)["items"].as_array().unwrap().iter();
        items.map(|item| item["title"].as_str().unwrap()).collect()
    };
    assert_eq!(titles("recipes"), ["Soup", "Bread"]);
    assert_eq!(titles("posts").len(), 1);
    assert_eq!(of("posts")["page"], json!(2));
    assert!(titles("words").contains(&"Soup"));
    assert!(titles("pages").contains(&"About"));
    assert!(of("around").get("older").is_some() && of("around").get("newer").is_some());
    assert_eq!(of("listings")[1]["address"], json!("/recipes/"));
    assert_eq!(
        *of("often"),
        json!("the handler looked up as much as it may")
    );
}

/// A site that does not grant it gets a plugin that is told so, and the page is as ever (FR-034).
#[test]
fn a_plugin_without_the_grant_is_told_so() {
    for language in LANGUAGES {
        let (_site, server) = serving(&example(), &built(language, "content"), false);
        let denied = "the site does not grant `read-content`";
        for what in ["item", "posts", "around", "listings", "shown"] {
            assert_eq!(answer(&server, what), json!(denied), "{language} {what}");
        }
        let page = server.get("/recipes/soup/");
        assert_eq!(page.status, 200, "{language}");
        assert_eq!(meta(&page.text(), "resolved"), denied, "{language}");
    }
}

/// A test file gives a plugin a site, and says what the page shows (contracts/sdk.md, *Test files*).
#[test]
fn a_test_gives_a_plugin_a_site() {
    let shop = Shop::new();
    let folder = serde_json::to_string(&example().display().to_string()).unwrap();
    let meta = |name: &str, content: &str| {
        format!(
            "[{{ insert = \"head-end\", meta = {{ name = \"{name}\", content = \"{content}\" }} }}]"
        )
    };
    let head = |site: &str| {
        format!("format = 1\n{site}\n[[test]]\nname = \"t\"\nmoment = 2026-12-21T09:00:00Z\n")
    };
    let step = |event: &str, shows: &str, proposals: &str| {
        format!("[[test.step]]\nsend = \"{event}\"\n{shows}\nexpect.proposals = {proposals}\n")
    };
    let soup = "shows = \"/recipes/soup/\"";
    let call = |what: &str, content: &str| {
        format!("[[test.step]]\ncall = \"/ask/{what}\"\nexpect.content = '{content}'\n")
    };
    let good = [
        head(&format!("site = {folder}")),
        step("request.received", "", &meta("received", "nothing")),
        step("content.resolved", soup, &meta("resolved", "Soup: Hot")),
        step("response.answering", soup, &meta("answering", "Soup: Hot")),
        step("response.answering", "", &meta("answering", "nothing")),
        call("hidden", "null"),
    ];
    let empty = [
        head(""),
        step("content.resolved", "", &meta("resolved", "nothing")),
        call("item", "null"),
        call("listings", "[]"),
    ];
    let wrong = [
        head(&format!("site = {folder}")),
        step("content.resolved", "shows = \"/2026/12/later/\"", "[]"),
    ];
    let files = [good.concat(), empty.concat(), wrong.concat()];
    let named = [("good.toml", &*files[0]), ("empty.toml", &*files[1])];
    let holds = tests_project(&shop, "holds", &named);
    let fails = tests_project(&shop, "fails", &[("wrong.toml", &files[2])]);
    for language in LANGUAGES {
        build(&shop, &fixture(language, "content"), language, 0);
        let package = arg(&shop.work().join(language));
        test_report(&shop, &[&arg(&holds), "--package", &package], 0);
        let report = test_report(&shop, &[&arg(&fails), "--package", &package], 1);
        let why = "visitors find no item at `/2026/12/later/`, which `shows` names";
        assert!(report.to_string().contains(why), "{language}: {report}");
    }
}
