//! Rebuilding and reading the index are quick (specs/010-content-index SC-001, SC-002), and so is
//! the first page of the latest posts (specs/011-publishing-states SC-003), of an archive, and of
//! a filter, while taxonomies add at most a fifth to a rebuild (specs/012-taxonomies SC-002,
//! SC-003, research R9); so are the items of custom types, their fields, and queries by field,
//! while custom fields add at most a quarter to a rebuild (specs/013-custom-content-types SC-002,
//! SC-003); so is a rebuild of a site with a history, and what its redirects answer
//! (specs/015-redirects SC-002, SC-003); so is a rebuild that checks the links of every body, and
//! rendering one (specs/016-content-rendering SC-004, SC-006), through `whisper rebuild-index` and the index it builds. The bounds are the spec's in
//! builds without debug assertions and ten times them otherwise.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use crate::site_repository;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use adapter_cache::MemoryItems;
use adapter_config::TomlFiles;
use adapter_index::SiteIndex;
use adapter_sandbox::FairPlaces;
use application::configuration::load_site;
use application::index::{Condition, ContentIndex, Direction, FieldQuery, IndexStore, Test};
use application::places::{CostlyPlaces, Places as _};
use application::serving::{AboutSite, Reader, SiteView};
use application::visibility::Visitors;
use domain::configuration::SiteConfiguration;
use domain::content::{
    ContentId, ContentKind, ContentPath, FieldName, FieldValue, Slug, TaxonomySlug, TermId,
    TermPath, TypeSlug,
};
use testkit::fakes::FakeMetrics;

use site_repository::{ONE, Site, assert_status, site_toml};

/// A place that nobody waits for.
const ONE_PLACE: CostlyPlaces = CostlyPlaces {
    running: 1,
    waiting: 0,
    patience: Duration::ZERO,
};

/// Held by each test of this module while it measures, so that the tests, which the harness runs
/// on parallel threads, never time one another's work.
static MEASURING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Waits until no other test of this module is measuring.
fn measuring() -> std::sync::MutexGuard<'static, ()> {
    MEASURING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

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

/// A post of `size` bytes: a sixth of them drafts, a sixth scheduled in 2027, and the rest
/// published in 2026; every fiftieth is sticky. With `classified`, it has [`terms`].
fn post(index: usize, classified: bool, size: usize) -> Vec<u8> {
    let (status, year) = match index % 6 {
        0 => ("draft", 2026),
        1 => ("scheduled", 2027),
        _ => ("published", 2026),
    };
    let sticky = index.is_multiple_of(50);
    let mut text = format!(
        "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"{status}\"\n\
         date = {year}-{:02}-{:02}T09:30:00Z\nsticky = {sticky}\n{}+++\n",
        1 + index % 12,
        1 + index % 28,
        if classified {
            terms(index)
        } else {
            String::new()
        }
    );
    let line = "Some text of the body, which is never parsed as front matter.\n";
    while text.len() + line.len() <= size {
        text.push_str(line);
    }
    text.push_str(&"x".repeat(size - text.len()));
    text.into_bytes()
}

/// Turns automatic redirects off, so that reading the history does not count as a cost of the
/// taxonomies or fields that a site has more than the one it is compared with; what the history
/// costs has a bound of its own (specs/015-redirects SC-003).
const WITHOUT_HISTORY: &str = "\n[permalinks]\nautomatic_redirects = false\n";

/// Commits the posts, classified or not; classified, with the declared `audience` and the term
/// file of the categories.
fn commit(site: &Site, classified: bool) {
    let mut files: Vec<(String, Vec<u8>)> = (0..POSTS)
        .map(|index| {
            (
                format!("content/posts/{}/p{index}.md", index % 100),
                post(index, classified, SIZE),
            )
        })
        .collect();
    if classified {
        files.push((
            "site.toml".to_owned(),
            (site_toml(ONE) + ADDRESSED + WITHOUT_HISTORY).into_bytes(),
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

/// Rebuilds the indexes of the sites `without` and `with` once untimed, so that the system has read
/// every file before, then each three times, giving the last report of `with` and the seconds of the
/// three of each, the quickest first. One rebuild varies by a tenth or more with what else the machine
/// does, too much to compare two sites by; and they take turns, as a machine that is slower for some
/// seconds would otherwise count against one of them only.
fn timed_in_turn(without: &Site, with: &Site) -> (serde_json::Value, [f64; 3], [f64; 3]) {
    rebuilt(without);
    rebuilt(with);
    let mut report = serde_json::Value::Null;
    let mut seconds = [[0.0; 3]; 2];
    for round in 0..3 {
        for (site, seconds) in [without, with].into_iter().zip(&mut seconds) {
            report = rebuilt(site);
            seconds[round] = report["seconds"].as_f64().unwrap();
        }
    }
    let [without, with] = seconds.map(|mut seconds| {
        seconds.sort_by(f64::total_cmp);
        seconds
    });
    (report, without, with)
}

fn term(taxonomy: &str, path: &str) -> TermId {
    TermId::new(
        TaxonomySlug::new(taxonomy).unwrap(),
        TermPath::new(path).unwrap(),
    )
}

/// Classifying the posts of `plain` adds at most a fifth to the rebuild, and the first page of an archive or
/// of a filter is as quick as a lookup.
fn taxonomies_are_quick(plain: &Site, bound: Duration) {
    let site = Site::new(ONE);
    commit(&site, true);
    assert_status(&site.pull(&[]), 0);
    let (report, without, with) = timed_in_turn(plain, &site);
    assert_eq!(report["terms"].as_u64(), Some(500));
    assert!(
        with[0] <= without[0] * LONGER,
        "rebuilding with taxonomies took {with:?} s, against {without:?} s without"
    );
    let index = SiteIndex::new(site.work.join("site").join("index"))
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
    let _measuring = measuring();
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
    let index = SiteIndex::new(site.work.join("site").join("index"))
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
        let found = index.by_slug(ContentKind::Post, None, &slug).unwrap();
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

/// How much longer a rebuild with custom fields may take than one without (SC-003); a build with
/// debug assertions spends its time differently, so is given more.
const LONGER_WITH_FIELDS: f64 = if cfg!(debug_assertions) { 2.0 } else { 1.25 };

/// The size of each item of the site of declared types. SC-002 and SC-003 of
/// specs/013-custom-content-types set no size, and small bodies keep the rebuilds about the front
/// matter, so the fields are a larger part of the rebuild than with [`SIZE`].
const TYPED_SIZE: usize = 1024;

/// The declared types: two dated, one hierarchical.
const TYPES: [(&str, bool); 3] = [("recipes", false), ("events", false), ("docs", true)];

/// The declarations of the types, and with `fields` their 10 fields, 4 of them queryable.
fn types_toml(fields: bool) -> String {
    let mut toml = String::new();
    for (slug, hierarchical) in TYPES {
        let _ = write!(
            toml,
            "\n[types.{slug}]\nname = \"{slug}\"\nhierarchical = {hierarchical}\n"
        );
        if fields {
            for (name, settings) in [
                ("rank", "type = \"integer\"\nqueryable = true"),
                ("score", "type = \"decimal\"\nqueryable = true"),
                (
                    "group",
                    "type = \"choice\"\nvalues = [\"g0\", \"g1\", \"g2\", \"g3\"]\nqueryable = true",
                ),
                ("labels", "type = \"text\"\nlist = true\nqueryable = true"),
                ("subtitle", "type = \"text\""),
                ("notes", "type = \"long_text\""),
                ("on", "type = \"date\""),
                ("flag", "type = \"boolean\""),
                ("link", "type = \"address\""),
                ("photo", "type = \"media\""),
            ] {
                let _ = write!(toml, "\n[fields.{slug}.{name}]\n{settings}\n");
            }
        }
    }
    toml
}

/// The kind of item `index`: a post, then a recipe, an event, and a doc in turn.
fn kind_of(index: usize) -> Option<(&'static str, bool)> {
    TYPES.get((index % 4).checked_sub(1)?).copied()
}

/// The file of item `index` and its text of [`TYPED_SIZE`] bytes: a post as [`post`] writes it, or an
/// item of a declared type, a sixth of them drafts and, if dated, a sixth scheduled in 2027; with
/// `fields`, it gives its 10 fields, whose groups and labels come from `index / 4`, so every type
/// has each.
fn typed_item(index: usize, fields: bool) -> (String, Vec<u8>) {
    let Some((slug, hierarchical)) = kind_of(index) else {
        return (
            format!("content/posts/{}/p{index}.md", index % 100),
            post(index, false, TYPED_SIZE),
        );
    };
    let (status, year) = match index % 6 {
        0 => ("draft", 2026),
        1 if !hierarchical => ("scheduled", 2027),
        _ => ("published", 2026),
    };
    let dated = if hierarchical {
        String::new()
    } else {
        format!(
            "date = {year}-{:02}-{:02}T09:30:00Z\n",
            1 + index % 12,
            1 + index % 28
        )
    };
    let mut text =
        format!("+++\ntitle = \"Item {index}\"\nauthor = \"ana\"\nstatus = \"{status}\"\n{dated}");
    if fields {
        let _ = write!(
            text,
            "[fields]\nrank = {}\nscore = {}.5\ngroup = \"g{}\"\nlabels = [\"l{}\", \"m{}\"]\n\
             subtitle = \"Subtitle {index}\"\nnotes = \"One line\\nand another\"\n\
             on = 2025-{:02}-01T00:00:00Z\nflag = {}\nlink = \"https://example.com/{index}\"\n\
             photo = {{ file = \"https://example.com/{index}.jpg\", alt = \"Photo {index}\" }}\n",
            index % 1_000,
            index % 97,
            (index / 4) % 4,
            (index / 4) % 50,
            (index / 4) % 7,
            1 + index % 12,
            index.is_multiple_of(2),
        );
    }
    text.push_str("+++\n");
    while text.len() < TYPED_SIZE {
        text.push('x');
    }
    let folder = if hierarchical {
        String::new()
    } else {
        format!("{}/", index % 100)
    };
    (
        format!("content/{slug}/{folder}i{index}.md"),
        text.into_bytes(),
    )
}

/// Commits the site of posts and declared types, the custom items with fields or not.
fn commit_typed(site: &Site, fields: bool) {
    let mut files: Vec<(String, Vec<u8>)> =
        (0..POSTS).map(|index| typed_item(index, fields)).collect();
    files.push((
        "site.toml".to_owned(),
        (site_toml(ONE) + &types_toml(fields) + WITHOUT_HISTORY).into_bytes(),
    ));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
}

fn condition(field: &str, test: Test) -> Condition {
    Condition {
        field: FieldName::new(field).unwrap(),
        test,
    }
}

/// The queries answered for each type: conditions on one, two, and three fields, sorts by each
/// queryable field that is not a list, and a condition with a sort.
fn timed_queries() -> Vec<FieldQuery> {
    let group = || condition("group", Test::Equals(FieldValue::Choice("g1".to_owned())));
    let label = |text: &str| {
        condition(
            "labels",
            Test::Contains(FieldValue::Text(
                domain::content::FieldText::new(text).unwrap(),
            )),
        )
    };
    let ranked = || {
        condition(
            "rank",
            Test::Between {
                from: Some(FieldValue::Integer(100)),
                to: Some(FieldValue::Integer(900)),
            },
        )
    };
    let sorted = |field: &str, direction| Some((FieldName::new(field).unwrap(), direction));
    let query = |conditions, sort| FieldQuery { conditions, sort };
    vec![
        query(vec![group()], None),
        query(vec![label("l7")], None),
        query(vec![group(), label("m3")], None),
        query(vec![group(), label("m3"), ranked()], None),
        query(Vec::new(), sorted("rank", Direction::Ascending)),
        query(Vec::new(), sorted("score", Direction::Descending)),
        query(Vec::new(), sorted("group", Direction::Descending)),
        query(vec![ranked()], sorted("score", Direction::Ascending)),
    ]
}

/// The first 20 visible items of each declared type, one item's fields, and each of
/// [`timed_queries`] are answered within `bound`.
fn custom_types_are_quick(site: &Site, bound: Duration) {
    let index = SiteIndex::new(site.work.join("site").join("index"))
        .open()
        .unwrap();
    let moment = "2026-12-31T00:00:00Z".parse().unwrap();
    let visitors = Visitors::new(&index, moment);
    for (slug, hierarchical) in TYPES {
        let kind = ContentKind::Custom(TypeSlug::new(slug).unwrap());
        let started = Instant::now();
        let page = visitors.items(kind, 0, 20).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(page.len(), 20, "{slug}");
        assert!(elapsed < bound, "20 {slug} took {elapsed:?}");
        // A published item of the type.
        let at = (0..POSTS)
            .find(|&at| kind_of(at).map(|(found, _)| found) == Some(slug) && at % 6 >= 2)
            .unwrap();
        let folder = if hierarchical {
            String::new()
        } else {
            format!("{}/", at % 100)
        };
        let path = ContentPath::new(&format!("{folder}i{at}")).unwrap();
        let started = Instant::now();
        let fields = visitors.fields(&ContentId::new(kind, path)).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(fields.map(|fields| fields.len()), Some(10), "{slug} {at}");
        assert!(
            elapsed < bound,
            "the fields of {slug} {at} took {elapsed:?}"
        );
        for query in timed_queries() {
            let started = Instant::now();
            let page = visitors.query(kind, &query, 0, 20).unwrap();
            let elapsed = started.elapsed();
            assert!(!page.is_empty() && page.len() <= 20, "{slug} {query:?}");
            assert!(elapsed < bound, "{slug} {query:?} took {elapsed:?}");
        }
    }
}

#[test]
fn ten_thousand_items_of_custom_types_are_rebuilt_and_queried_within_the_bounds() {
    let _measuring = measuring();
    let [plain, site] = [false, true].map(|fields| {
        let site = Site::new(ONE);
        commit_typed(&site, fields);
        assert_status(&site.pull(&[]), 0);
        site
    });
    let (report, without, with) = timed_in_turn(&plain, &site);
    println!("rebuilt in {with:?} s with custom fields, and in {without:?} s without");
    assert_eq!(report["posts"].as_u64(), Some(2_500));
    assert!(
        with[0] <= without[0] * LONGER_WITH_FIELDS,
        "rebuilding with custom fields took {with:?} s, against {without:?} s without"
    );
    custom_types_are_quick(&site, Duration::from_millis(10) * SLACK);
}

/// How much of a full rebuild computing and storing the addresses may take (specs/014
/// SC-004); a build with debug assertions spends its time differently, so is given more.
const ADDRESSES_SHARE: f64 = if cfg!(debug_assertions) { 0.3 } else { 0.1 };

/// The file of item `index` of the addressed site and its text: in turn a classified post, which
/// [`post`] writes as its post number `index / 4`, so the posts hold all 500 terms, a page, every other one under the page before it, a recipe, and an event.
fn addressed_item(index: usize) -> (String, Vec<u8>) {
    let dated = |name: &str, letter: char| {
        let status = if index.is_multiple_of(6) {
            "draft"
        } else {
            "published"
        };
        let mut text = format!(
            "+++\ntitle = \"{name} {index}\"\nauthor = \"ana\"\nstatus = \"{status}\"\n\
             date = 2026-{:02}-{:02}T09:30:00Z\n+++\n",
            1 + index % 12,
            1 + index % 28
        );
        text.push_str(&"x".repeat(TYPED_SIZE.saturating_sub(text.len())));
        (
            format!("content/{name}/{}/{letter}{index}.md", index % 100),
            text.into_bytes(),
        )
    };
    match index % 4 {
        0 => (
            format!("content/posts/{}/p{index}.md", index % 100),
            post(index / 4, true, TYPED_SIZE),
        ),
        1 => {
            let (path, parent) = if index % 8 == 5 {
                (
                    format!("g{}/g{index}", index - 4),
                    format!("parent = \"g{}\"\n", index - 4),
                )
            } else {
                (format!("g{index}"), String::new())
            };
            let mut text = format!(
                "+++\ntitle = \"Page {index}\"\nauthor = \"ana\"\nstatus = \"published\"\n{parent}+++\n"
            );
            text.push_str(&"x".repeat(TYPED_SIZE.saturating_sub(text.len())));
            (format!("content/pages/{path}.md"), text.into_bytes())
        }
        2 => dated("recipes", 'r'),
        _ => dated("events", 'e'),
    }
}

/// The types and the taxonomy the addressed site declares.
const ADDRESSED: &str = "\n[taxonomies.audience]\nname = \"Audience\"\nkinds = [\"posts\"]\n\n\
    [types.recipes]\nname = \"Recipes\"\n\n[types.events]\nname = \"Events\"\n";

/// Commits the addressed site: [`addressed_item`] for each of 10,000 items, the declared
/// `audience`, `recipes`, and `events`, and the term file of the categories.
fn commit_addressed(site: &Site) {
    let mut files: Vec<(String, Vec<u8>)> = (0..POSTS).map(addressed_item).collect();
    let declared = "\n[taxonomies.audience]\nname = \"Audience\"\nkinds = [\"posts\"]\n\n\
                    [types.recipes]\nname = \"Recipes\"\n\n[types.events]\nname = \"Events\"\n";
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
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
}

/// Every kind of address resolves within `bound`, as its outcome says.
fn addresses_are_quick(index: &SiteIndex, bound: Duration) {
    use domain::address::{RequestPath, Resolution};
    let index = index.open().unwrap();
    let base = domain::configuration::BaseAddress::parse("http://localhost:8080/").unwrap();
    let moment = "2026-12-31T00:00:00Z".parse().unwrap();
    let visitors = Visitors::new(&index, moment);
    let address = |kind: ContentKind, path: &str| {
        let id = ContentId::new(kind, ContentPath::new(path).unwrap());
        visitors.address(&id).unwrap().unwrap().to_string()
    };
    let custom = |slug: &str| ContentKind::Custom(TypeSlug::new(slug).unwrap());
    // Post number 2, published.
    let post = address(ContentKind::Post, "8/p8");
    let child = address(ContentKind::Page, "g9/g13");
    let found = [
        post.clone(),
        address(ContentKind::Page, "g9"),
        child.clone(),
        address(custom("recipes"), "2/r2"),
        address(custom("events"), "3/e3"),
        "/category/c0l1/".to_owned(),
        "/category/c0l1/c0l2/c0l3/".to_owned(),
        "/tag/t7/".to_owned(),
        "/2026/".to_owned(),
        "/2026/05/".to_owned(),
        "/2026/05/05/".to_owned(),
        "/author/ana/".to_owned(),
        "/".to_owned(),
        "/recipes/".to_owned(),
        "/page/100/".to_owned(),
        "/category/c0l1/page/20/".to_owned(),
        "/2026/page/50/".to_owned(),
        "/author/ana/page/150/".to_owned(),
        "/recipes/page/100/".to_owned(),
    ];
    let redirected = [post.to_uppercase(), child.trim_end_matches('/').to_owned()];
    let missing = ["/nothing/here/", "/2030/", "/page/10000/", "/tag/none/"];
    let timed = |request: &str| {
        let started = Instant::now();
        let resolved =
            RequestPath::parse(request, &base).map(|path| visitors.resolve(&path).unwrap());
        let elapsed = started.elapsed();
        assert!(elapsed < bound, "{request} took {elapsed:?}");
        resolved
    };
    for request in &found {
        let resolved = timed(request);
        assert!(
            matches!(resolved, Ok(Resolution::Found { .. })),
            "{request}: {resolved:?}"
        );
    }
    for request in &redirected {
        let resolved = timed(request);
        assert!(
            matches!(resolved, Ok(Resolution::Redirect { .. })),
            "{request}: {resolved:?}"
        );
    }
    for request in missing {
        assert_eq!(timed(request), Ok(Resolution::NotFound), "{request}");
    }
    assert!(timed("/a//b/").is_err());
}

/// The seconds a new index at `folder` takes to be written with `items` and `terms` as `build`;
/// with `addresses`, they are computed twice, as the content check and the rebuild each do, and
/// stored with the listings'.
fn written_in(
    folder: std::path::PathBuf,
    build: &application::index::IndexBuild,
    items: &[application::index::IndexedItem],
    terms: &[application::index::IndexedTerm],
    addresses: bool,
) -> f64 {
    use application::index::IndexRebuild;
    use domain::address::Target;
    let started = Instant::now();
    let index = SiteIndex::new(folder);
    let mut rebuild = index.rebuild(&build.types).unwrap();
    let items = if addresses {
        let _checked = testkit::resolution::addressed_items(build, items);
        testkit::resolution::addressed_items(build, items)
    } else {
        items.to_vec()
    };
    for item in &items {
        rebuild.put(item, None).unwrap();
    }
    for term in terms {
        rebuild.put_term(term).unwrap();
    }
    if addresses {
        let view = build.addresses();
        let named = items
            .iter()
            .filter_map(|item| {
                item.address
                    .clone()
                    .map(|address| (address, Target::Item(item.item.id())))
            })
            .chain(
                terms
                    .iter()
                    .map(|term| (term.address.clone(), Target::Term(term.term.id().clone()))),
            )
            .chain(build.types.kinds().filter_map(|kind| {
                view.listing(kind)
                    .map(|address| (address, Target::Listing(kind)))
            }));
        for (address, target) in named {
            rebuild.put_address(&address, &target).unwrap();
        }
    }
    rebuild.commit(build).unwrap();
    started.elapsed().as_secs_f64()
}

#[test]
fn ten_thousand_items_resolve_within_the_bound_and_their_addresses_add_little_to_a_rebuild() {
    let _measuring = measuring();
    let site = Site::new(ONE);
    commit_addressed(&site);
    assert_status(&site.pull(&[]), 0);
    // Rebuilt twice, so the timed rebuild replaces an index.
    rebuilt(&site);
    let report = rebuilt(&site);
    assert_eq!(report["terms"].as_u64(), Some(500));
    assert!(report["addresses"].as_u64().unwrap() > 8_000, "{report}");
    let full = report["seconds"].as_f64().unwrap();
    let store = SiteIndex::new(site.work.join("site").join("index"));
    addresses_are_quick(&store, Duration::from_millis(10) * SLACK);
    // What the rebuild stored, without addresses, written again with and without them.
    let index = store.open().unwrap();
    let build = index.build().clone();
    let items: Vec<_> = (0..POSTS)
        .map(|at| {
            let (path, _) = addressed_item(at);
            let path = path
                .strip_prefix("content/")
                .unwrap()
                .trim_end_matches(".md");
            let (folder, path) = path.split_once('/').unwrap();
            let kind = build.types.kind_of(folder).unwrap();
            let id = ContentId::new(kind, ContentPath::new(path).unwrap());
            index.get(&id).unwrap().unwrap().with_address(None)
        })
        .collect();
    let terms: Vec<_> = build
        .taxonomies
        .iter()
        .flat_map(|taxonomy| index.terms(taxonomy.slug()).unwrap())
        .collect();
    drop(index);
    let mut without = f64::MAX;
    let mut with = f64::MAX;
    for round in 0..2 {
        let folder = |name: &str| site.work.join(format!("{name}{round}"));
        without = without.min(written_in(folder("without"), &build, &items, &terms, false));
        with = with.min(written_in(folder("with"), &build, &items, &terms, true));
    }
    let added = with - without;
    assert!(
        added <= full * ADDRESSES_SHARE,
        "the addresses added {added} s to a rebuild of {full} s"
    );
}

/// The commits of the site with a history, after the one that holds every item.
const COMMITS: usize = 1_000;

/// The redirects that site declares, and at least as many are automatic.
const REDIRECTS: usize = 10_000;

/// `text` as a file of a `git fast-import` stream.
fn inline(path: &str, text: &str) -> String {
    format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len())
}

/// Commits the addressed site, then [`COMMITS`] commits that give every item another slug, ten a
/// commit, pages above others among them. Three also change the structure of the posts' addresses,
/// a base, and back; and the last declares [`REDIRECTS`] redirects.
fn commit_history(site: &Site) {
    commit_addressed(site);
    let settings =
        |more: &str| inline("site.toml", &format!("{}{ADDRESSED}{more}", site_toml(ONE)));
    let mut stream = format!("reset refs/heads/plain\nfrom {}\n\n", site.head("main"));
    for commit in 0..COMMITS {
        // After every item's date.
        let time = 1_798_700_000 + commit;
        let _ = write!(
            stream,
            "commit refs/heads/plain\ncommitter F <f@example.com> {time} +0000\ndata 1\nc\n"
        );
        for at in 0..POSTS / COMMITS {
            let index = commit * (POSTS / COMMITS) + at;
            let (path, text) = addressed_item(index);
            let text = String::from_utf8(text).unwrap();
            let slug = format!("slug = \"new-{index}\"\ntitle");
            stream.push_str(&inline(&path, &text.replacen("title", &slug, 1)));
        }
        stream.push_str(&match commit {
            250 => settings("\n[permalinks]\nposts = \"/{year}/{slug}/\"\n"),
            500 => settings("\n[permalinks]\ntag_base = \"label\"\n"),
            750 => settings(""),
            _ if commit + 1 == COMMITS => {
                let declared = (0..REDIRECTS).map(|at| {
                    format!("\n[[redirects]]\nfrom = \"/old/{at}/\"\nto = \"/recipes/\"\n")
                });
                settings(&declared.collect::<Vec<_>>().concat())
            }
            _ => String::new(),
        });
    }
    site.import(&stream);
}

#[test]
fn a_site_with_a_thousand_commits_is_rebuilt_and_its_redirects_answer_within_the_bounds() {
    use domain::address::{RequestPath, Resolution};
    use domain::redirect::RedirectReason;
    let _measuring = measuring();
    let site = Site::new(ONE);
    commit_history(&site);
    assert_status(&site.pull(&[]), 0);
    let report = rebuilt(&site);
    let count = |name: &str| usize::try_from(report[name].as_u64().unwrap()).unwrap();
    assert_eq!(count("declared_redirects"), REDIRECTS);
    assert!(count("automatic_redirects") >= REDIRECTS, "{report}");
    let seconds = report["seconds"].as_f64().unwrap();
    assert!(
        seconds < 60.0 * f64::from(SLACK),
        "the rebuild took {seconds} s"
    );
    let index = SiteIndex::new(site.work.join("site").join("index"));
    let index = index.open().unwrap();
    let base = domain::configuration::BaseAddress::parse("http://localhost:8080/").unwrap();
    let visitors = Visitors::new(&index, "2026-12-31T12:00:00Z".parse().unwrap());
    for (request, reason) in [
        // A post's addresses: the first, and the one of another structure.
        ("/2026/03/03/p8/", Some(RedirectReason::Automatic)),
        ("/2026/new-8/", Some(RedirectReason::Automatic)),
        // A page's, whose parent's slug changed as well.
        ("/g9/g13/", Some(RedirectReason::Automatic)),
        ("/recipes/r2/", Some(RedirectReason::Automatic)),
        ("/label/t7/", Some(RedirectReason::Automatic)),
        ("/label/t7/page/2/", Some(RedirectReason::Automatic)),
        ("/old/0/", Some(RedirectReason::Declared)),
        ("/OLD/9999", Some(RedirectReason::Declared)),
        ("/old/10000/", None),
        ("/a/b/c/d/e/f/g/h/page/2/", None),
    ] {
        let path = RequestPath::parse(request, &base).unwrap();
        let started = Instant::now();
        let resolved = visitors.resolve(&path).unwrap();
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(10) * SLACK,
            "{request} took {elapsed:?}"
        );
        match (&resolved, reason) {
            (Resolution::Redirect { reason, .. }, Some(expected)) => {
                assert_eq!(*reason, expected, "{request}");
            }
            _ => assert_eq!(
                (resolved, reason),
                (Resolution::NotFound, None),
                "{request}"
            ),
        }
    }
}

/// A post of 10 KB in Markdown with twenty links to other items, all of which exist, and some of
/// everything a post may hold.
fn linked_post(index: usize) -> Vec<u8> {
    let mut text = String::from_utf8(post(index, false, 400)).unwrap();
    text.truncate(text.rfind("+++\n").unwrap() + 4);
    for part in 0..20 {
        let to = (index * 7 + part * 499) % POSTS;
        let _ = write!(
            text,
            "## Part {part}\n\nSome *words* of **this** part, with `code` & a \
             [link](../{}/p{to}.md#part-{part}) to another post.\n\n\
             - one ![A picture](../../../media/{part}.jpg)\n- two <abbr title=\"Three\">3</abbr>\n\n",
            to % 100,
        );
    }
    while text.len() < SIZE {
        text.push_str("A paragraph with some more text, as a post of ten kilobytes has.\n\n");
    }
    text.truncate(SIZE);
    text.into_bytes()
}

#[test]
fn ten_thousand_posts_with_links_are_rebuilt_and_rendered_within_the_bounds() {
    let _measuring = measuring();
    let site = Site::new(ONE);
    let files: Vec<(String, Vec<u8>)> = (0..POSTS)
        .map(|index| {
            let path = format!("content/posts/{}/p{index}.md", index % 100);
            (path, linked_post(index))
        })
        .chain((0..20).map(|part| (format!("media/{part}.jpg"), b"jpeg".to_vec())))
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    let seconds = rebuilt(&site)["seconds"].as_f64().unwrap();
    assert!(
        seconds < f64::from(60 * SLACK),
        "rebuilding {POSTS} posts with links took {seconds} s"
    );
    let index = SiteIndex::new(site.work.join("site").join("index"))
        .open()
        .unwrap();
    let visitors = Visitors::new(&index, "2026-12-31T00:00:00Z".parse().unwrap());
    let build = index.build();
    let base = testkit::content::sample_base();
    let rules = application::content::SiteRules {
        zone: &build.zone,
        taxonomies: &build.taxonomies,
        types: &build.types,
        permalinks: &build.permalinks,
        redirects: testkit::content::default_redirects(),
        base,
        html: testkit::content::default_html(),
        language: None,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        files: domain::discovery::DiscoveryFiles::default(),
        icon: None,
    };
    let mut times: Vec<Duration> = (0..200)
        .map(|at| {
            let path = ContentPath::new(&format!("{}/p{at}", at % 100)).unwrap();
            let id = ContentId::new(ContentKind::Post, path);
            let started = Instant::now();
            let item = index.get(&id).unwrap().unwrap();
            let rendered = visitors
                .render(&adapter_markup::Markdown, rules, &item)
                .unwrap()
                .unwrap();
            let elapsed = started.elapsed();
            assert_eq!(rendered.outline.len(), 20);
            assert!(rendered.html.contains("<a href=\"/2026/"), "{id}");
            elapsed
        })
        .collect();
    times.sort();
    // The 95th percentile, so one pause of the machine does not count.
    let slow = times[189];
    println!(
        "rebuilt in {seconds} s; rendered in {:?}, p95 {slow:?}",
        times[100]
    );
    assert!(
        slow < Duration::from_millis(5) * SLACK,
        "rendering a post with 20 links took {slow:?}"
    );
    let clone = site.repository();
    let (settings, _) = load_site(&TomlFiles, &FakeMetrics::default(), &clone).unwrap();
    stored_html_is_quick(&index, &settings, slow);
}

/// Different posts, each asked for once after everything has appeared: their HTML comes from the
/// index, and takes a fraction of `rendering` one (specs/030-site-search research R17).
fn stored_html_is_quick(index: &impl ContentIndex, site: &SiteConfiguration, rendering: Duration) {
    let places = FairPlaces::new(ONE_PLACE);
    let view = SiteView {
        index,
        site,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        about: &AboutSite::default(),
        rendered: &MemoryItems::new(0),
        markup: &adapter_markup::Markdown,
        metrics: &FakeMetrics::default(),
        turn: places.turn(),
        moment: "2028-01-01T00:00:00Z".parse().unwrap(),
        reader: Reader::Visitor,
        kept_out: false,
        icon: None,
    };
    let mut times: Vec<Duration> = (0..POSTS)
        .filter(|at| at % 6 != 0)
        .step_by(POSTS * 5 / 6 / LOOKUPS)
        .take(LOOKUPS)
        .map(|at| {
            let path = ContentPath::new(&format!("{}/p{at}", at % 100)).unwrap();
            let id = ContentId::new(ContentKind::Post, path);
            let started = Instant::now();
            let content = view.rendered(&id).unwrap().unwrap();
            let elapsed = started.elapsed();
            assert_eq!(content.outline.len(), 20);
            elapsed
        })
        .collect();
    assert_eq!(times.len(), LOOKUPS);
    times.sort();
    let slow = times[LOOKUPS * 19 / 20 - 1];
    println!(
        "read the HTML of {LOOKUPS} posts in {:?}, p95 {slow:?}",
        times[LOOKUPS / 2]
    );
    assert!(
        slow * 4 < rendering,
        "reading the HTML of a post took {slow:?}, and rendering one {rendering:?}"
    );
}
