//! Contract tests of the settings of feeds: `[feeds]` (specs/031-feeds contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Key, Node, Problem, Value, validate_site};
use domain::configuration::{FeedText, SiteConfiguration};
use support::{entry, file, site, site_entries, table, text};

/// The site with `feeds`.
fn read(feeds: Vec<(Key, Node)>) -> Result<SiteConfiguration, Vec<Problem>> {
    let mut entries = site_entries();
    if !feeds.is_empty() {
        entries.push(entry(20, "feeds", table(feeds)));
    }
    validate_site(&file(site(), entries)).map_err(|invalid| {
        let files = invalid.files.iter();
        files
            .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
            .collect()
    })
}

/// The one problem of a site: its code, setting, line, and message with its help.
fn refused(feeds: Vec<(Key, Node)>) -> (&'static str, String, u32, String) {
    let problems = read(feeds).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
    let problem = problems.first().unwrap();
    let help = problem.help.as_deref().unwrap_or_default();
    (
        problem.code.as_str(),
        problem.setting.clone().unwrap_or_default(),
        problem.position.unwrap().line,
        format!("{} {help}", problem.message),
    )
}

#[test]
fn a_site_without_the_settings_has_feeds_of_ten_whole_items() {
    let site = read(Vec::new()).unwrap();
    assert_eq!(site.permalinks().feeds.as_ref().unwrap().as_str(), "feed");
    assert_eq!(site.feeds().entries.get(), 10);
    assert_eq!(site.feeds().text, FeedText::Full);
}

#[test]
fn every_setting_is_read() {
    let site = read(vec![
        entry(21, "enabled", Value::Boolean(true)),
        entry(22, "base", text("news")),
        entry(23, "entries", Value::Integer(100)),
        entry(24, "text", text("summary")),
    ])
    .unwrap();
    assert_eq!(site.permalinks().feeds.as_ref().unwrap().as_str(), "news");
    assert_eq!(site.feeds().entries.get(), 100);
    assert_eq!(site.feeds().text, FeedText::Summary);
}

#[test]
fn the_base_is_a_segment_that_no_other_base_is() {
    for wrong in ["", "a/b", "Feed", "2026"] {
        let (code, setting, line, _) = refused(vec![entry(21, "base", text(wrong))]);
        let found = (code, setting.as_str(), line);
        assert_eq!(found, ("invalid-value", "feeds.base", 21), "{wrong}");
    }
    for (taken, by) in [
        ("tag", "`permalinks.tag_base`"),
        ("page", "`permalinks.page_base`"),
        ("search", "`search.base`"),
    ] {
        let (code, setting, line, said) = refused(vec![entry(21, "base", text(taken))]);
        assert_eq!(
            (code, setting.as_str(), line),
            ("same-base", "feeds.base", 21)
        );
        assert!(said.contains(by), "{said}");
    }
}

#[test]
fn a_feed_has_1_to_100_entries() {
    assert_eq!(
        read(vec![entry(21, "entries", Value::Integer(1))])
            .unwrap()
            .feeds()
            .entries
            .get(),
        1
    );
    for wrong in [-1, 0, 101, i64::MAX] {
        let (code, setting, line, said) =
            refused(vec![entry(21, "entries", Value::Integer(wrong))]);
        let found = (code, setting.as_str(), line);
        assert_eq!(found, ("invalid-value", "feeds.entries", 21), "{wrong}");
        assert!(said.contains("1 to 100"), "{said}");
    }
    let (code, ..) = refused(vec![entry(21, "entries", text("10"))]);
    assert_eq!(code, "wrong-type");
}

#[test]
fn a_feed_has_the_whole_text_or_a_summary() {
    assert_eq!(
        read(vec![entry(21, "text", text("full"))])
            .unwrap()
            .feeds()
            .text,
        FeedText::Full
    );
    let (code, setting, line, said) = refused(vec![entry(21, "text", text("some"))]);
    assert_eq!(
        (code, setting.as_str(), line),
        ("invalid-value", "feeds.text", 21)
    );
    assert!(
        said.contains("`full`") && said.contains("`summary`"),
        "{said}"
    );
    let (code, ..) = refused(vec![entry(21, "text", Value::Integer(1))]);
    assert_eq!(code, "wrong-type");
}

#[test]
fn feeds_can_be_off() {
    // Without feeds, their base is no base either.
    for base in ["feed", "tag"] {
        let site = read(vec![
            entry(21, "enabled", Value::Boolean(false)),
            entry(22, "base", text(base)),
        ]);
        assert_eq!(site.unwrap().permalinks().feeds, None);
    }
    let (code, setting, ..) = refused(vec![entry(21, "enabled", text("no"))]);
    assert_eq!((code, setting.as_str()), ("wrong-type", "feeds.enabled"));
}
