//! Rebuilding and reading the index are quick (specs/010-content-index SC-001, SC-002), and so is
//! the first page of the latest posts (specs/011-publishing-states SC-003), of an archive, and of
//! a filter, while taxonomies add at most a fifth to a rebuild (specs/012-taxonomies SC-002,
//! SC-003, research R9), through `whisper rebuild-index` and the index it builds. The bounds are the spec's in builds without debug assertions and ten
//! times them otherwise.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use crate::site_repository;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use adapter_index::RedbIndex;
use application::index::{ContentIndex, IndexStore};
use application::visibility::Visitors;
use domain::content::{ContentId, ContentKind, ContentPath, Slug, TaxonomySlug, TermId, TermPath};
use site_repository::{ONE, Site, assert_status, site_toml};

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// The posts of the site.
const POSTS: usize = 10_000;

/// The size of each post.
const SIZE: usize = 10 * 1024;

/// How many items are looked up.
const LOOKUPS: usize = 1_000;

/// How much longer a rebuild with taxonomies may take than one without (SC-003); a build with
/// debug assertions spends its time differently, so is given more.
const LONGER: f64 = if cfg!(debug_assertions) { 2.0 } else { 1.2 };

/// The categories: four chains of five levels, `c0l1` to `c0l1/c0l2/c0l3/c0l4/c0l5`, and so on.
fn category(at: usize) -> String {
    let (chain, depth) = (at / 5, 1 + at % 5);
    (1..=depth)
        .map(|level| format!("c{chain}l{level}"))
        .collect::<Vec<_>>()
        .join("/")
}

/// How many categories, tags, and terms of `audience` there are: 500 terms in all.
const CATEGORIES: usize = 20;
const TAGS: usize = 400;
const AUDIENCES: usize = 80;

/// The front matter that classifies post `index`: one to three categories, up to five tags, and
/// an audience.
fn terms(index: usize) -> String {
    let quoted = |names: std::collections::BTreeSet<String>| {
        names
            .into_iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let categories = [index, index * 7, index * 13]
        .iter()
        .take(1 + index % 3)
        .map(|at| category(at % CATEGORIES))
        .collect();
    let tags = (0..index % 6)
        .map(|k| format!("t{}", (index * 31 + k * 97) % TAGS))
        .collect();
    format!(
        "categories = [{}]\ntags = [{}]\naudience = [\"a{}\"]\n",
        quoted(categories),
        quoted(tags),
        index % AUDIENCES
    )
}

/// A post of [`SIZE`] bytes: a sixth of them drafts, a sixth scheduled in 2027, and the rest
/// published in 2026; every fiftieth is sticky. With `classified`, it has [`terms`].
fn post(index: usize, classified: bool) -> Vec<u8> {
    let (status, year) = match index % 6 {
        0 => ("draft", 2026),
        1 => ("scheduled", 2027),
        _ => ("published", 2026),
    };
    let sticky = index.is_multiple_of(50);
    let mut text = format!(
        "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"{status}\"\n\
         date = {year}-{:02}-{:02}T09:30:00\nsticky = {sticky}\n{}+++\n",
        1 + index % 12,
        1 + index % 28,
        if classified {
            terms(index)
        } else {
            String::new()
        }
    );
    let line = "Some text of the body, which is never parsed as front matter.\n";
    while text.len() + line.len() <= SIZE {
        text.push_str(line);
    }
    text.push_str(&"x".repeat(SIZE - text.len()));
    text.into_bytes()
}

/// Commits the posts, classified or not; classified, with the declared `audience` and the term
/// file of the categories.
fn commit(site: &Site, classified: bool) {
    let mut files: Vec<(String, Vec<u8>)> = (0..POSTS)
        .map(|index| {
            (
                format!("content/posts/{}/p{index}.md", index % 100),
                post(index, classified),
            )
        })
        .collect();
    if classified {
        let declared = "\n[taxonomies.audience]\nname = \"Audience\"\nkinds = [\"posts\"]\n";
        files.push((
            "site.toml".to_owned(),
            (site_toml(ONE) + declared).into_bytes(),
        ));
        let mut defined = String::new();
        for at in 0..CATEGORIES {
            let _ = write!(
                defined,
                "[[terms]]\npath = \"{}\"\nname = \"C{at}\"\n\n",
                category(at)
            );
        }
        files.push((
            "content/taxonomies/categories.toml".to_owned(),
            defined.into_bytes(),
        ));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
}

/// Rebuilds the index of `site`, giving the report.
fn rebuilt(site: &Site) -> serde_json::Value {
    let output = site.whisper(&["rebuild-index", "--format", "json"], &[], None);
    assert_status(&output, 0);
    serde_json::from_slice(&output.stdout).unwrap()
}

fn term(taxonomy: &str, path: &str) -> TermId {
    TermId::new(
        TaxonomySlug::new(taxonomy).unwrap(),
        TermPath::new(path).unwrap(),
    )
}

/// Classifying the posts adds at most a fifth to the rebuild, and the first page of an archive or
/// of a filter is as quick as a lookup.
fn taxonomies_are_quick(site: &Site, bound: Duration) {
    // Without taxonomies, rebuilt again so both rebuilds replace an index.
    let without = rebuilt(site)["seconds"].as_f64().unwrap();
    commit(site, true);
    assert_status(&site.pull(&[]), 0);
    let report = rebuilt(site);
    assert_eq!(report["terms"].as_u64(), Some(500));
    let with = report["seconds"].as_f64().unwrap();
    assert!(
        with <= without * LONGER,
        "rebuilding with taxonomies took {with} s, against {without} s without"
    );
    let index = RedbIndex::new(site.work.join("site").join("index"))
        .open()
        .unwrap();
    let moment = "2026-12-31T00:00:00Z".parse().unwrap();
    let visitors = Visitors::new(&index, moment);
    // The largest archive, a whole chain, and the smallest, the end of one.
    for archived in [term("categories", "c0l1"), term("categories", &category(4))] {
        let started = Instant::now();
        let page = visitors
            .archive(&archived, ContentKind::Post, 0, 20)
            .unwrap();
        let elapsed = started.elapsed();
        assert_eq!(page.len(), 20, "{archived}");
        assert!(elapsed < bound, "20 posts of {archived} took {elapsed:?}");
    }
    // Filters of two and three terms, each holding about 1 % of the posts or fewer.
    for filter in [
        vec![term("categories", "c1l1"), term("tags", "t7")],
        vec![term("tags", "t7"), term("audience", "a7")],
        vec![
            term("categories", "c0l1"),
            term("tags", "t31"),
            term("audience", "a31"),
        ],
    ] {
        let started = Instant::now();
        let page = visitors.filtered(&filter, 0, 20).unwrap();
        let elapsed = started.elapsed();
        assert!(page.len() <= 20);
        assert!(elapsed < bound, "20 posts of {filter:?} took {elapsed:?}");
    }
}

#[test]
fn ten_thousand_posts_are_rebuilt_and_looked_up_within_the_bounds() {
    let site = Site::new(ONE);
    commit(&site, false);
    assert_status(&site.pull(&[]), 0);
    let output = site.whisper(&["rebuild-index", "--format", "json"], &[], None);
    assert_status(&output, 0);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["posts"].as_u64(), Some(10_000));
    let seconds = report["seconds"].as_f64().unwrap();
    assert!(
        seconds < f64::from(60 * SLACK),
        "rebuilding {POSTS} posts took {seconds} s"
    );
    let index = RedbIndex::new(site.work.join("site").join("index"))
        .open()
        .unwrap();
    let bound = Duration::from_millis(10) * SLACK;
    for at in (0..POSTS).step_by(POSTS / LOOKUPS) {
        let path = ContentPath::new(&format!("{}/p{at}", at % 100)).unwrap();
        let id = ContentId::new(ContentKind::Post, path);
        let started = Instant::now();
        let found = index.get(&id).unwrap();
        let elapsed = started.elapsed();
        assert!(found.is_some());
        assert!(elapsed < bound, "looking up {id:?} took {elapsed:?}");
        let slug = Slug::new(format!("p{at}")).unwrap();
        let started = Instant::now();
        let found = index.post_by_slug(&slug).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(found.map(|item| item.item.id()), Some(id));
        assert!(elapsed < bound, "looking up {slug:?} took {elapsed:?}");
    }
    // The first page of the latest posts at the end of 2026, past every published post and
    // before every scheduled one, and a few later pages.
    let moment = "2026-12-31T00:00:00Z".parse().unwrap();
    let visitors = Visitors::new(&index, moment);
    for offset in [0, 20, 100, 1_000] {
        let started = Instant::now();
        let page = visitors.latest_posts(offset, 20).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(page.len(), 20);
        assert!(
            elapsed < bound,
            "listing 20 latest posts from {offset} took {elapsed:?}"
        );
    }
    drop(index);
    taxonomies_are_quick(&site, bound);
}
