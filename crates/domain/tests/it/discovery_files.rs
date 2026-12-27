//! Contract tests of the files for crawlers: their addresses, and the sitemap as XML
//! (specs/038-sitemaps-discovery contracts/http.md, research R3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::num::NonZeroU32;

use domain::address::RequestPath;
use domain::configuration::{BaseAddress, InvalidValue};
use domain::content::{ContentKind, TaxonomySlug, TypeSlug};
use domain::discovery::{
    DiscoveryFile, Entry, EntryKind, MAX_ENTRY_ADDRESS, MAX_FILE_BYTES, MAX_FILE_ENTRIES, Section,
    SitemapFile, SitemapWriter, sitemap_index,
};
use jiff::Timestamp;
use proptest::prelude::*;
use testkit::xml::{Xml, read};

const SPACE: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";

fn base(path: &str) -> BaseAddress {
    BaseAddress::parse(&format!("https://example.com{path}")).unwrap()
}

fn file(request: &str, base: &BaseAddress) -> Option<DiscoveryFile> {
    DiscoveryFile::of(&RequestPath::parse(request, base).unwrap())
}

fn part(section: Section, number: u32) -> SitemapFile {
    let number = NonZeroU32::new(number).unwrap();
    SitemapFile::Part { section, number }
}

fn custom(slug: &str) -> ContentKind {
    ContentKind::Custom(TypeSlug::new(slug).unwrap())
}

fn taxonomy(slug: &str) -> TaxonomySlug {
    TaxonomySlug::new(slug).unwrap()
}

fn entry(address: &str) -> Entry {
    Entry::new(EntryKind::Added, address.to_owned(), None).unwrap()
}

/// The addresses and dates in `text`, whose root is `root` and whose entries are called `name`.
fn listed(text: &str, root: &str, name: &str) -> Vec<(String, Option<String>)> {
    let xml: Xml = read(text).unwrap();
    assert_eq!(xml.encoding.as_deref(), Some("UTF-8"));
    assert!(xml.element(0).is(SPACE, root));
    xml.inside(0, SPACE, name)
        .map(|(at, _)| {
            let value = |name| {
                let mut found = xml.inside(at, SPACE, name);
                found.next().map(|(_, element)| xml.text(element).unwrap())
            };
            (value("loc").unwrap(), value("lastmod"))
        })
        .collect()
}

#[test]
fn each_file_has_one_address() {
    let sitemap = DiscoveryFile::Sitemap;
    for (name, expected) in [
        ("sitemap.xml", sitemap(SitemapFile::Whole)),
        ("sitemap-site-1.xml", sitemap(part(Section::Site, 1))),
        (
            "sitemap-authors-12.xml",
            sitemap(part(Section::Authors, 12)),
        ),
        (
            "sitemap-items-posts-1.xml",
            sitemap(part(Section::Items(ContentKind::Post), 1)),
        ),
        (
            "sitemap-items-pages-3.xml",
            sitemap(part(Section::Items(ContentKind::Page), 3)),
        ),
        (
            "sitemap-items-top-10-2.xml",
            sitemap(part(Section::Items(custom("top-10")), 2)),
        ),
        (
            "sitemap-terms-tags-4294967295.xml",
            sitemap(part(Section::Terms(taxonomy("tags")), u32::MAX)),
        ),
        (
            "sitemap-terms-site-1-1.xml",
            sitemap(part(Section::Terms(taxonomy("site-1")), 1)),
        ),
        ("robots.txt", DiscoveryFile::Robots),
        ("favicon.ico", DiscoveryFile::Icon),
        ("wp-sitemap.xml", DiscoveryFile::FormerSitemap),
    ] {
        for path in ["/", "/blog/"] {
            let base = base(path);
            let found = file(&format!("{path}{name}?a=1"), &base);
            assert_eq!(found.as_ref(), Some(&expected), "{path}{name}");
        }
        assert_eq!(expected.path(), name);
    }
}

#[test]
fn the_former_files_of_a_sitemap_lead_to_the_new_one() {
    for name in [
        "wp-sitemap-posts-post-1.xml",
        "wp-sitemap-taxonomies-category-2.xml",
        "wp-sitemap-users-1.xml",
    ] {
        let found = file(&format!("/{name}"), &base("/"));
        assert_eq!(found, Some(DiscoveryFile::FormerSitemap), "{name}");
    }
}

#[test]
fn nothing_else_is_a_file() {
    for request in [
        "/",
        "/sitemap.xml/",
        "/robots.txt/",
        "/a/sitemap.xml",
        "/Sitemap.xml",
        "/sitemap",
        "/sitemap-.xml",
        "/sitemap-1.xml",
        "/sitemap-site.xml",
        "/sitemap-site-0.xml",
        "/sitemap-site-01.xml",
        "/sitemap-site-+1.xml",
        "/sitemap-site--1.xml",
        "/sitemap-site-4294967296.xml",
        "/sitemap-site-x-1.xml",
        "/sitemap-authors-.xml",
        "/sitemap-authors-ana-1.xml",
        "/sitemap-items-1.xml",
        "/sitemap-items-Posts-1.xml",
        "/sitemap-items-taxonomies-1.xml",
        "/sitemap-terms-1.xml",
        "/sitemap-terms-A%20B-1.xml",
        "/sitemap-others-1.xml",
        "/sitemap-site-1.txt",
        "/wp-sitemap",
        "/wp-sitemap-users-1.txt",
        "/robots",
    ] {
        assert_eq!(file(request, &base("/")), None, "{request}");
    }
}

#[test]
fn two_files_are_only_at_the_top_of_a_host() {
    assert!(DiscoveryFile::Robots.is_of_host());
    assert!(DiscoveryFile::Icon.is_of_host());
    assert!(!DiscoveryFile::Sitemap(SitemapFile::Whole).is_of_host());
    assert!(!DiscoveryFile::FormerSitemap.is_of_host());
}

#[test]
fn an_address_in_a_sitemap_is_shorter_than_2048_characters() {
    let of = |length: usize| {
        let address = "é".repeat(length);
        Entry::new(EntryKind::Added, address, None).map(|entry| entry.address().chars().count())
    };
    assert_eq!(of(MAX_ENTRY_ADDRESS), Ok(2_047));
    assert_eq!(
        of(MAX_ENTRY_ADDRESS + 1),
        Err(InvalidValue::TooLong {
            max: 2_047,
            found: 2_048
        })
    );
}

#[test]
fn only_a_list_has_a_number_of_items() {
    for (kind, lists) in [
        (EntryKind::Front, false),
        (EntryKind::Item(ContentKind::Post), false),
        (EntryKind::Listing(ContentKind::Post), true),
        (EntryKind::Term(taxonomy("tags")), true),
        (EntryKind::Author, true),
        (EntryKind::Added, false),
    ] {
        let changed = Some(Timestamp::UNIX_EPOCH);
        let entry = Entry::new(kind.clone(), "https://example.com/".to_owned(), changed);
        let entry = entry.unwrap().with_items(7);
        assert_eq!(entry.items(), lists.then_some(7), "{kind:?}");
        assert_eq!((entry.kind(), entry.changed()), (&kind, changed));
    }
}

#[test]
fn entries_are_written_with_their_dates() {
    let mut file = SitemapWriter::default();
    let changed = "2026-03-01T08:30:00Z".parse().unwrap();
    let dated = "https://example.com/a/?b=1&c='2'\"<>".to_owned();
    assert!(file.push(&Entry::new(EntryKind::Added, dated.clone(), Some(changed)).unwrap()));
    assert!(file.push(&entry("https://example.com/caf%C3%A9/")));
    assert_eq!(file.entries(), 2);
    let text = file.finish();
    assert!(
        text.contains("?b=1&amp;c=&#39;2&#39;&quot;&lt;&gt;</loc>"),
        "{text}"
    );
    assert_eq!(
        listed(&text, "urlset", "url"),
        [
            (dated, Some("2026-03-01T08:30:00Z".to_owned())),
            ("https://example.com/caf%C3%A9/".to_owned(), None)
        ]
    );
}

#[test]
fn a_file_has_at_most_2000_addresses() {
    let mut file = SitemapWriter::default();
    let entry = entry("https://example.com/");
    for _ in 0..MAX_FILE_ENTRIES {
        assert!(file.push(&entry));
    }
    let full = file.clone();
    assert!(!file.push(&entry));
    assert_eq!(file, full);
    assert_eq!(listed(&file.finish(), "urlset", "url").len(), 2_000);
}

#[test]
fn a_file_has_at_most_a_mebibyte() {
    // The longest entry there is: each character is written as six.
    let long = entry(&"\"".repeat(MAX_ENTRY_ADDRESS));
    let mut file = SitemapWriter::default();
    while file.push(&long) {}
    // What is left takes a shorter one, to the last byte.
    let left = MAX_FILE_BYTES - file.clone().finish().len();
    let around = "<url><loc></loc></url>\n".len();
    assert!(!file.push(&entry(&"\"".repeat((left - around) / 6 + 1))));
    let rest = (left - around) % 6;
    let fitting = "\"".repeat((left - around) / 6) + &"a".repeat(rest);
    assert!(!file.clone().push(&entry(&format!("{fitting}a"))));
    assert!(file.push(&entry(&fitting)));
    assert_eq!(file.finish().len(), MAX_FILE_BYTES);
}

#[test]
fn a_large_sitemap_lists_its_files() {
    let files = [
        part(Section::Items(ContentKind::Post), 1),
        part(Section::Terms(taxonomy("größe")), 2),
    ];
    let text = sitemap_index(&files, &base("/blog/"));
    let expected = [
        "https://example.com/blog/sitemap-items-posts-1.xml",
        "https://example.com/blog/sitemap-terms-gr%C3%B6%C3%9Fe-2.xml",
    ];
    let expected = expected.map(|address| (address.to_owned(), None));
    assert_eq!(listed(&text, "sitemapindex", "sitemap"), expected);
    // Each address in it leads to its file.
    let found = expected.map(|(address, _)| file(&address, &base("/blog/")));
    assert_eq!(found, files.map(|file| Some(DiscoveryFile::Sitemap(file))));
    assert_eq!(
        listed(&sitemap_index(&[], &base("/")), "sitemapindex", "sitemap"),
        []
    );
}

proptest! {
    #[test]
    fn each_part_is_found_by_its_address(
        sort in 0..4_u8,
        slug in "[a-z0-9]{1,8}(-[a-z0-9]{1,8}){0,2}",
        number in 1..=u32::MAX,
        below in any::<bool>(),
    ) {
        let kind = custom(&slug);
        prop_assume!(!TypeSlug::RESERVED.contains(&slug.as_str()));
        let section = match sort {
            0 => Section::Site,
            1 => Section::Authors,
            2 => Section::Items(kind),
            _ => Section::Terms(taxonomy(&slug)),
        };
        let base = base(if below { "/blog/" } else { "/" });
        let part = part(section, number);
        let found = file(&part.written(&base), &base);
        prop_assert_eq!(found, Some(DiscoveryFile::Sitemap(part)));
    }

    #[test]
    fn any_entries_give_a_file_that_can_be_read(
        entries in prop::collection::vec((any::<String>(), prop::option::of(0..4_000_000_000_i64)), 0..20),
    ) {
        let mut file = SitemapWriter::default();
        for (address, changed) in &entries {
            let changed = changed.map(|second| Timestamp::from_second(second).unwrap());
            let entry = Entry::new(EntryKind::Added, address.clone(), changed).unwrap();
            prop_assert!(file.push(&entry));
        }
        prop_assert_eq!(listed(&file.finish(), "urlset", "url").len(), entries.len());
    }
}
