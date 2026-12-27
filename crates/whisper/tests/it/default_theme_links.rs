//! Where the links of the default theme lead (specs/032-default-theme US5).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::accessibility::{elements, pages};
use crate::default_theme::{add_to, commit_files, shown_by_default, test_site};
use crate::extension_load::commit;
use crate::extensions::{acme, publishers};
use crate::proposals::{RequestReceived, plugin};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// The site whose owner chose a front page and a posts page.
fn front_page() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("starters/theme/tests/front-page")
}

/// The addresses that `page` leads to, for people and for programs.
fn leads_to(page: &str) -> BTreeSet<String> {
    let links = elements(page).into_iter();
    let links = links.filter(|one| one.name == "a" || one.get("rel") == Some("alternate"));
    let addresses = links.filter_map(|one| one.get("href").map(str::to_owned));
    addresses.filter(|to| !to.starts_with('#')).collect()
}

/// The addresses of all items of `site` that visitors see, without its host.
fn visible(site: &Site) -> Vec<String> {
    let listed = site.whisper(&["content", "list", "--format", "json"], &[], None);
    assert_status(&listed, 0);
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    let own = ["posts", "pages"].map(|kind| listed.get(kind).unwrap());
    let custom = listed.get("custom").unwrap().as_object().unwrap();
    let items = own.into_iter().chain(custom.values());
    let items = items.flat_map(|kind| kind.as_array().unwrap());
    let shown = items.filter(|item| item["visible"] == true);
    let addresses = shown.map(|item| item["address"].as_str().unwrap());
    let paths = addresses.map(|address| address.strip_prefix("https://example.com").unwrap());
    paths.map(str::to_owned).collect()
}

/// SC-007: every link leads to a page, and links alone lead to everything there is.
#[test]
fn links_lead_to_every_item_and_to_nothing_that_is_missing() {
    for (folder, items) in [(test_site(), 11), (front_page(), 4)] {
        let site = shown_by_default(&folder);
        let server = Serving::start(&site, &[]);
        let found = pages(&server, &[]);
        let all: BTreeSet<String> = found.values().flat_map(|page| leads_to(page)).collect();
        for address in &all {
            assert!(address.starts_with('/'), "{address}");
            assert_eq!(server.get(address).status, 200, "{address}");
        }
        let visible = visible(&site);
        assert_eq!(visible.len(), items, "{visible:?}");
        for address in visible {
            assert!(found.contains_key(&address), "{address}");
        }
    }
}

/// FR-022: every page of a list. Two links side by side to the same page are one: on the second page, the
/// previous one is the first.
#[test]
fn a_page_of_a_list_links_the_first_the_last_and_those_beside_it() {
    let site = shown_by_default(&test_site());
    let server = Serving::start(&site, &[]);
    let (first, second, third, last) = ("/", "/page/2/", "/page/3/", "/page/4/");
    for (address, linked) in [
        (first, vec![("Next page", second), ("Last page", last)]),
        (
            second,
            vec![
                ("Previous page", first),
                ("Next page", third),
                ("Last page", last),
            ],
        ),
        (
            third,
            vec![
                ("First page", first),
                ("Previous page", second),
                ("Next page", last),
            ],
        ),
        (last, vec![("First page", first), ("Previous page", third)]),
    ] {
        let page = server.get_by_theme(address).text();
        let words = ["First page", "Previous page", "Next page", "Last page"];
        let found: Vec<(String, String)> = elements(&page)
            .into_iter()
            .filter(|one| one.name == "a" && words.contains(&one.read().as_str()))
            .map(|one| (one.read(), one.get("href").unwrap().to_owned()))
            .collect();
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        assert_eq!(found, linked, "{address}");
    }
}

/// FR-024: what a site does not have is not linked, and the rest of its pages is the same.
#[test]
fn nothing_leads_to_a_search_or_to_feeds_that_are_off() {
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let off = format!("{settings}\n[search]\nenabled = false\n\n[feeds]\nenabled = false\n");
    site.commit("main", &[("site.toml", off.as_bytes())]);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    for (address, page) in pages(&server, &["/nothing/"]) {
        assert!(page.contains("id=\"mode\""), "{address}: {page}");
        assert!(!page.contains("role=\"search\""), "{address}: {page}");
        let feeds = leads_to(&page).into_iter().find(|to| to.contains("feed"));
        assert_eq!(feeds, None, "{address}");
    }
}

/// FR-025: what is not there, and what a plugin says is gone.
#[test]
fn a_missing_page_keeps_its_status_and_offers_the_way_on() {
    let site = shown_by_default(&test_site());
    let gone = plugin("acme/gone", &[(RequestReceived, r#"{"status":410}"#)]);
    let trusted = publishers(&[("acme", &acme())]);
    let granted = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/gone\"]\n\
                   capabilities = [\"observe-requests\", \"propose-responses\"]\n";
    let missing = {
        let server = Serving::start(&site, &[]);
        server.get_by_theme("/nothing/")
    };
    commit(&site, "acme/gone", &gone);
    site.commit(
        "main",
        &[
            ("policy/acme-publisher.toml", trusted.as_bytes()),
            ("policy/acme-grants.toml", granted.as_bytes()),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(&site, &[]);
    for (reply, status) in [(missing, 404), (server.get_by_theme("/about/"), 410)] {
        assert_eq!(reply.status, status);
        let page = reply.text();
        assert!(page.contains("id=\"mode\""), "{page}");
        assert!(page.contains("role=\"search\""), "{page}");
        assert!(page.contains("<a href=\"/\">the front page</a>"), "{page}");
    }
}

/// Every page of `site` that a link leads to, and what is at the addresses of what is hidden.
fn seen(site: &Site) -> BTreeMap<String, String> {
    let server = Serving::start(site, &[]);
    let hidden = [
        "/2026/12/17/draft/",
        "/2126/01/01/later/",
        "/secret/",
        "/about/under/",
    ];
    let mut found = pages(&server, &hidden);
    for address in hidden {
        assert_eq!(server.get(address).status, 404, "{address}");
    }
    found.insert("feed".to_owned(), server.get("/feed/").text());
    found
}

/// SC-008: a draft and a scheduled post beside others, a draft at the top and one below a page, and a
/// draft that is named as the front page change nothing that visitors see.
#[test]
fn hidden_items_change_no_byte_of_any_page() {
    let site = shown_by_default(&test_site());
    let before = seen(&site);
    let item = |status: &str, more: &str| {
        format!("---\ntitle: Hidden\nauthor: ana\nstatus: {status}\n{more}---\nNot yet.\n")
    };
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let named = format!("{settings}\n[front_page]\npage = \"secret\"\n");
    let files = [
        (
            "content/posts/draft.md",
            item("draft", "date: 2026-12-17T12:00:00Z\ntags: [wood]\n"),
        ),
        (
            "content/posts/later.md",
            item("scheduled", "date: 2126-01-01T00:00:00Z\n"),
        ),
        ("content/pages/secret.md", item("draft", "")),
        ("content/pages/under.md", item("draft", "parent: about\n")),
        ("site.toml", named),
    ];
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    let after = seen(&site);
    assert!(before.keys().eq(after.keys()), "{:?}", after.keys());
    for (address, page) in before {
        assert_eq!(after.get(&address), Some(&page), "{address}");
    }
}
