//! What is in a sitemap and how it is written (specs/038-sitemaps-discovery FR-002 to FR-006, FR-009,
//! research R3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use application::discovery::{SitemapStore, Written, write};
use application::index::{IndexError, IndexStore as _};
use domain::configuration::{Fingerprint, SiteConfiguration};
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::{FakeFilters, FakeIndex, FakeIndexStore};

use crate::history::{History, SITE, published, settings};
use crate::nth::Nth;
use crate::themed::{SETTINGS, now, post};

/// A site: its settings, and its index, in which the sitemap goes, and the
/// extensions that decide about that.
pub struct Site {
    settings: SiteConfiguration,
    pub store: FakeIndexStore,
    pub filters: FakeFilters,
}

impl Site {
    /// The site with the settings `more` and `files`, each a path and a text.
    pub fn new(more: &str, files: &[(String, String)]) -> Self {
        let text = format!("{SITE}{SETTINGS}{more}");
        let mut all = vec![("site.toml", text.as_str())];
        all.extend(
            files
                .iter()
                .map(|(path, text)| (path.as_str(), text.as_str())),
        );
        let (store, _) = History::of(&[&all]).index(&text);
        let settings = settings(&text);
        Self {
            settings,
            store,
            filters: FakeFilters::default(),
        }
    }

    /// The same content with the settings `more`.
    fn with(&self, more: &str) -> Self {
        Self {
            settings: settings(&format!("{SITE}{SETTINGS}{more}")),
            store: self.store.clone(),
            filters: FakeFilters::default(),
        }
    }

    /// Writes its sitemap with an index that can be read so many times.
    pub fn try_write(&self, reads: usize) -> Result<Written, IndexError> {
        let index = Nth::failing(self.store.open().unwrap(), reads);
        let key = Fingerprint::of(b"a site");
        write(
            (&index, &self.settings),
            &self.filters,
            &self.store,
            key,
            now(),
            &crate::support::wanted(u32::MAX),
        )
        .map(Option::unwrap)
    }

    pub fn write(&self, now: Timestamp) -> Written {
        let index = whole(&self.store);
        let key = Fingerprint::of(b"a site");
        write(
            (&index, &self.settings),
            &self.filters,
            &self.store,
            key,
            now,
            &crate::support::wanted(u32::MAX),
        )
        .unwrap()
        .unwrap()
    }

    /// The files of the sitemap that is written at `now`.
    pub fn files(&self, now: Timestamp) -> BTreeMap<String, String> {
        self.write(now);
        self.store.sitemap_files()
    }

    /// The addresses of the only file, without the base address, each with its date after a space.
    pub fn addresses(&self, now: Timestamp) -> Vec<String> {
        let files = self.files(now);
        assert_eq!(files.keys().collect::<Vec<_>>(), ["sitemap.xml"]);
        files.values().flat_map(|text| listed(text)).collect()
    }
}

const NO_CATEGORIES: &str = "[sitemap]\nwithout_taxonomies = [\"categories\"]\n";

/// The index in `store`, of which everything can be read.
fn whole(store: &FakeIndexStore) -> Nth<FakeIndex> {
    Nth::failing(store.open().unwrap(), usize::MAX)
}

/// What the file `text` lists: the addresses, without the base address, and their dates.
pub fn listed(text: &str) -> Vec<String> {
    let entries = text.lines().filter_map(|line| {
        let entry = line.strip_prefix("<url><loc>https://example.com")?;
        let (address, rest) = entry.split_once("</loc>")?;
        let rest = rest.strip_suffix("</url>")?;
        let date = rest.strip_prefix("<lastmod>");
        let date = date.map_or("", |date| {
            date.strip_suffix("T00:00:00Z</lastmod>").unwrap()
        });
        Some(format!("{address} {date}").trim_end().to_owned())
    });
    entries.collect()
}

pub fn file(path: &str, text: String) -> (String, String) {
    (format!("content/{path}.md"), text)
}

/// `count` posts, one each day from the first of January 2000.
pub fn posts(count: u32) -> Vec<(String, String)> {
    let first: Timestamp = "2000-01-01T00:00:00Z".parse().unwrap();
    (0..count)
        .map(|day| {
            let date = first + SignedDuration::from_hours(24 * i64::from(day));
            let text = published(&format!("date = {date}"), "x\n");
            file(&format!("posts/p{day:04}"), text)
        })
        .collect()
}

/// The categories `code` and `code/web`.
fn categories() -> (String, String) {
    let text = "[[terms]]\npath = \"code\"\nname = \"Code\"\n[[terms]]\npath = \"code/web\"\nname = \"Web\"\n";
    (
        "content/taxonomies/categories.toml".to_owned(),
        text.to_owned(),
    )
}

/// Leaves only the items of a site and its front page.
const ITEMS: &str = "[sitemap]\nauthors = false\nwithout_taxonomies = [\"categories\"]\n";

#[test]
fn everything_that_visitors_see_is_there_once_with_its_date() {
    let tagged = "tags = [\"rust\"]\ncategories = [\"code/web\"]";
    let below = |parent: &str| published(&format!("parent = \"{parent}\""), "x\n");
    let site = Site::new(
        "",
        &[
            file("posts/new", post("New", 9, tagged, "x\n")),
            file(
                "posts/old",
                post(
                    "Old",
                    1,
                    "sticky = true\nupdated = 2026-02-03T00:00:00Z",
                    "x\n",
                ),
            ),
            file(
                "posts/draft",
                post("D", 5, "tags = [\"secret\"]", "x\n").replace("published", "draft"),
            ),
            file(
                "posts/soon",
                post("S", 5, "", "x\n").replace("2026-01", "2027-01"),
            ),
            file("pages/about", published("", "x\n")),
            file("pages/team", below("about")),
            file("pages/zoo", published("date = 2026-01-04T00:00:00Z", "x\n")),
            file(
                "recipes/soup",
                post("Soup", 7, "", "x\n").replace("ana", "ben"),
            ),
            file("docs/a", published("", "x\n")),
            file("docs/b", below("a")),
            categories(),
        ],
    );
    assert_eq!(
        site.addresses(now()),
        [
            "/",
            "/docs/",
            "/recipes/",
            // The oldest first.
            "/2026/01/01/old/ 2026-02-03",
            "/2026/01/09/new/ 2026-01-09",
            "/about/",
            "/about/team/",
            "/zoo/ 2026-01-04",
            "/docs/a/",
            "/docs/a/b/",
            "/recipes/soup/ 2026-01-07",
            // What is above a term that has an item is there too.
            "/category/code/",
            "/category/code/web/",
            "/tag/rust/",
            // An author has an archive of posts only.
            "/author/ana/",
        ]
        .map(str::to_owned)
        .to_vec()
    );
}

#[test]
fn a_site_without_content_has_its_front_page() {
    let site = Site::new("", &[]);
    assert_eq!(site.addresses(now()), ["/"]);
    let written = site.write(now());
    assert_eq!((written.made.entries, written.files), (1, 1));
}

/// The pages `welcome` and `news`, the first as `welcome`, and a post.
fn front(welcome: &str) -> Site {
    let files = [
        file("pages/welcome", welcome.to_owned()),
        file("pages/news", published("", "x\n")),
        file("posts/one", post("One", 1, "", "x\n")),
    ];
    let more = format!("[front_page]\npage = \"welcome\"\nposts = \"news\"\n{ITEMS}");
    Site::new(&more, &files)
}

#[test]
fn the_front_page_and_the_posts_page_are_what_they_are_at_the_moment() {
    let shown = published("date = 2026-01-03T00:00:00Z", "x\n");
    let both = ["/ 2026-01-03", "/news/", "/2026/01/01/one/ 2026-01-01"];
    assert_eq!(front(&shown).addresses(now()), both);
    // Without the front page, the posts are at the home address, and the posts page is a page.
    let hidden = front(&shown.replace("published", "draft"));
    let neither = ["/", "/2026/01/01/one/ 2026-01-01", "/news/"];
    assert_eq!(hidden.addresses(now()), neither);
    let later = front(&shown.replace("2026-01-03", "2026-06-02"));
    assert_eq!(later.addresses(now()), neither);
    let day = SignedDuration::from_hours(24);
    let both = ["/ 2026-06-02", "/news/", "/2026/01/01/one/ 2026-01-01"];
    assert_eq!(later.addresses(now() + day), both);
    // A front page alone leaves the posts no listing.
    let files = [
        file("pages/welcome", published("", "x\n")),
        file("posts/one", post("One", 1, "", "x\n")),
    ];
    let alone = Site::new(
        &format!("[front_page]\npage = \"welcome\"\n{ITEMS}"),
        &files,
    );
    assert_eq!(alone.addresses(now()), ["/", "/2026/01/01/one/ 2026-01-01"]);
}

#[test]
fn what_the_owner_leaves_out_is_not_there() {
    let files = [
        file("posts/one", post("One", 1, "tags = [\"rust\"]", "x\n")),
        file("pages/about", published("", "x\n")),
        file("recipes/soup", post("Soup", 7, "", "x\n")),
    ];
    let listed = |more: &str| {
        let site = Site::new(&format!("[sitemap]\n{more}\n"), &files);
        site.addresses(now()).join(" ")
    };
    let all = listed("");
    let (home, recipes, one) = ("/", "/recipes/", "/2026/01/01/one/ 2026-01-01");
    let (about, soup) = ("/about/", "/recipes/soup/ 2026-01-07");
    let (tag, author) = ("/tag/rust/", "/author/ana/");
    let without = |gone: &[&str]| {
        let kept = [home, recipes, one, about, soup, tag, author];
        let kept = kept.into_iter().filter(|entry| !gone.contains(entry));
        kept.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(all, without(&[]));
    // The archives with these items are still there.
    assert_eq!(listed("without_types = [\"posts\"]"), without(&[one]));
    let kinds = "without_types = [\"recipes\", \"pages\"]";
    assert_eq!(listed(kinds), without(&[recipes, soup, about]));
    let taxonomies = "without_taxonomies = [\"tags\"]";
    assert_eq!(listed(taxonomies), without(&[tag]));
    assert_eq!(listed("authors = false"), without(&[author]));
}

#[test]
fn a_front_page_stays_when_pages_are_left_out() {
    let files = [
        file("pages/welcome", published("", "x\n")),
        file("pages/about", published("", "x\n")),
    ];
    let more = "[front_page]\npage = \"welcome\"\n[sitemap]\nwithout_types = [\"pages\"]\n";
    assert_eq!(Site::new(more, &files).addresses(now()), ["/"]);
}

#[test]
fn two_thousand_addresses_are_one_file_and_one_more_makes_several() {
    let site = Site::new(ITEMS, &posts(1_999));
    let files = site.files(now());
    assert_eq!(files.len(), 1);
    assert_eq!(listed(&files["sitemap.xml"]).len(), 2_000);

    let mut more = posts(1_999);
    more.push(file("pages/about", published("", "x\n")));
    let files = Site::new(ITEMS, &more).files(now());
    let index = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n\
                 <sitemap><loc>https://example.com/sitemap-site-1.xml</loc></sitemap>\n\
                 <sitemap><loc>https://example.com/sitemap-items-posts-1.xml</loc></sitemap>\n\
                 <sitemap><loc>https://example.com/sitemap-items-pages-1.xml</loc></sitemap>\n\
                 </sitemapindex>\n";
    assert_eq!(files["sitemap.xml"], index);
    assert_eq!(files.len(), 4);
    assert_eq!(listed(&files["sitemap-site-1.xml"]), ["/"]);
    assert_eq!(listed(&files["sitemap-items-pages-1.xml"]), ["/about/"]);
    let posts = listed(&files["sitemap-items-posts-1.xml"]);
    assert_eq!(posts.len(), 1_999);
    assert_eq!(posts[0], "/2000/01/01/p0000/ 2000-01-01");
}

/// Each is there once, however many times the index is read for them.
#[test]
fn no_post_is_listed_twice() {
    let files = Site::new(NO_CATEGORIES, &posts(4_010)).files(now());
    let of_posts = { files.iter() }.filter(|(name, _)| name.contains("items-posts"));
    let counts: Vec<_> = of_posts.map(|(_, text)| listed(text).len()).collect();
    assert_eq!(counts, [2_000, 2_000, 10]);
}

#[test]
fn a_new_post_changes_only_the_last_file_of_its_type() {
    let before = Site::new(NO_CATEGORIES, &posts(2_050)).files(now());
    let after = Site::new(NO_CATEGORIES, &posts(2_051)).files(now());
    let names = [
        "sitemap-authors-1.xml",
        "sitemap-items-posts-1.xml",
        "sitemap-items-posts-2.xml",
        "sitemap-site-1.xml",
        "sitemap.xml",
    ];
    assert_eq!(after.keys().collect::<Vec<_>>(), names);
    let changed = names
        .into_iter()
        .filter(|name| before[*name] != after[*name]);
    assert_eq!(changed.collect::<Vec<_>>(), ["sitemap-items-posts-2.xml"]);
    assert_eq!(listed(&after["sitemap-items-posts-2.xml"]).len(), 51);
}

#[test]
fn a_few_long_addresses_that_do_not_fit_into_one_file_are_in_several() {
    // The third address of each tree has about 1,800 characters.
    let mut deep = Vec::new();
    for tree in 0..320 {
        let mut parent = String::new();
        for level in 0..3 {
            let slug = format!("{}{tree:03}{level}", "é".repeat(96));
            let fields = if parent.is_empty() {
                String::new()
            } else {
                format!("parent = \"{parent}\"")
            };
            deep.push(file(&format!("pages/{slug}"), published(&fields, "x\n")));
            parent = slug;
        }
    }
    let site = Site::new(ITEMS, &deep);
    let written = site.write(now());
    assert_eq!((written.made.entries, written.too_long), (961, 0));
    let files = site.store.sitemap_files();
    assert_eq!((files.len(), written.files), (4, 4));
    assert!(files.values().all(|file| file.len() <= 1024 * 1024));
    let both: usize = files.values().map(|file| listed(file).len()).sum();
    assert_eq!(both, 961);
    // The first of them cannot be stored.
    unwritable(&site, 0);
}

#[test]
fn an_address_that_is_too_long_is_left_out_and_counted() {
    let mut files = Vec::new();
    let mut parent = String::new();
    for level in 0..10 {
        let slug = format!("{}{level}", "é".repeat(60));
        let fields = if parent.is_empty() {
            String::new()
        } else {
            format!("parent = \"{parent}\"")
        };
        files.push(file(&format!("pages/{slug}"), published(&fields, "x\n")));
        parent = slug;
    }
    let site = Site::new("", &files);
    let written = site.write(now());
    // Each `é` is written as 6 characters, so the sixth of these pages is beyond 2,047.
    assert_eq!((written.made.entries, written.too_long), (6, 5));
}

#[test]
fn it_is_the_same_whenever_it_is_written_until_something_becomes_visible() {
    let soon: Timestamp = "2026-06-02T00:00:00Z".parse().unwrap();
    let files = [
        file("posts/one", post("One", 1, "", "x\n")),
        file("posts/two", post("Two", 5, "", "x\n")),
        file(
            "posts/soon",
            post("Soon", 2, "", "x\n").replace("2026-01", "2026-06"),
        ),
    ];
    let site = Site::new("", &files);
    let written = site.write(now());
    let last: Timestamp = "2026-01-05T00:00:00Z".parse().unwrap();
    assert_eq!((written.made.at, written.made.until), (last, Some(soon)));
    let first = site.store.sitemap_files();
    let almost = soon - SignedDuration::from_nanos(1);
    assert_eq!(site.write(almost), written);
    assert_eq!(site.write(last), written);
    assert_eq!(site.store.sitemap_files(), first);
    let after = site.write(soon);
    assert_eq!((after.made.at, after.made.until), (soon, None));
    assert_eq!(site.write(Timestamp::MAX), after);
    // Before anything was visible, also before 1970.
    let early = site.write(Timestamp::MIN).made;
    assert_eq!((early.at, early.until.is_some()), (Timestamp::MIN, true));
    let epoch = site.write("2000-01-01T00:00:00Z".parse().unwrap()).made;
    assert_eq!(epoch.at, Timestamp::UNIX_EPOCH);
}

#[test]
fn an_instant_before_1970_is_found_as_any_other() {
    let old = post("Old", 1, "", "x\n").replace("2026-01-01T00:00:00Z", "1969-12-31T23:59:59Z");
    let site = Site::new("", &[file("posts/old", old)]);
    for now in [
        "1969-12-31T23:59:59Z",
        "1970-01-01T00:00:00Z",
        "2026-01-01T00:00:00Z",
    ] {
        let made = site.write(now.parse().unwrap()).made;
        assert_eq!(made.at.as_second(), -1, "{now}");
    }
}

/// Writes the sitemap of `site` in a store that takes only `steps` files or commits, which fails.
fn unwritable(site: &Site, steps: usize) {
    let store = site.store.clone().failing_sitemap_after(steps);
    let index = whole(&site.store);
    let key = Fingerprint::of(b"another site");
    let of = (&index, &site.settings);
    let failed = write(
        of,
        &site.filters,
        &store,
        key,
        now(),
        &crate::support::wanted(u32::MAX),
    );
    assert!(
        matches!(failed, Err(IndexError::Unwritable { .. })),
        "{steps} {failed:?}"
    );
}

/// Whichever file cannot be stored, the former sitemap stays.
#[test]
fn a_file_that_cannot_be_stored_leaves_the_former_sitemap() {
    let mut files = posts(2_100);
    let held = "date = 2001-01-01T00:00:00Z\ncategories = [\"code/web\"]";
    files.extend([file("posts/held", published(held, "x\n")), categories()]);
    let site = Site::new("", &files);
    let before = site.files(now());
    assert!(
        before.keys().any(|name| name.contains("categories")),
        "{:?}",
        before.keys()
    );
    // Each file, and the commit.
    for steps in 0..=before.len() {
        unwritable(&site, steps);
        assert_eq!(site.store.sitemap_files(), before);
    }
}

/// Every read of the index that a writing needs may fail, and everything that is stored.
#[test]
fn a_failure_leaves_the_former_sitemap() {
    let mut files = posts(3);
    files.extend([
        file("pages/welcome", published("", "x\n")),
        file("docs/a", published("", "x\n")),
        file("docs/b", published("parent = \"a\"", "x\n")),
        file(
            "posts/held",
            published(
                "date = 2001-01-01T00:00:00Z\ncategories = [\"code/web\"]",
                "x\n",
            ),
        ),
        categories(),
    ]);
    let site = Site::new("[front_page]\npage = \"welcome\"\n", &files);
    let before = site.files(now());
    let key = Fingerprint::of(b"another site");
    let mut failures = 0;
    for nth in 0.. {
        let index = Nth::failing(site.store.open().unwrap(), nth);
        match write(
            (&index, &site.settings),
            &site.filters,
            &site.store,
            key,
            now(),
            &crate::support::wanted(u32::MAX),
        ) {
            Ok(_) => break,
            Err(error) => {
                assert!(matches!(error, IndexError::Damaged { .. }), "{error}");
                assert_eq!(site.store.sitemap_files(), before);
                failures += 1;
            }
        }
    }
    assert!(failures > 20, "{failures}");
    // Of many posts, the first reads are those that count them.
    let many = Site::new("", &posts(2_500));
    for nth in 0..30 {
        let index = Nth::failing(many.store.open().unwrap(), nth);
        let failed = write(
            (&index, &many.settings),
            &many.filters,
            &many.store,
            key,
            now(),
            &crate::support::wanted(u32::MAX),
        );
        assert!(matches!(failed, Err(IndexError::Damaged { .. })), "{nth}");
    }
    let other = SitemapStore::write(&site.store).unwrap();
    let failed = write(
        (&whole(&site.store), &site.settings),
        &site.filters,
        &site.store,
        key,
        now(),
        &crate::support::wanted(u32::MAX),
    );
    assert_eq!(failed, Err(IndexError::InUse));
    drop(other);

    let mut words = String::new();
    // With the front page and the archive of the author, 1,999 posts are one entry more than a file has.
    let one_more = Site::new("", &posts(1_999));
    let full = one_more.with("[sitemap]\nauthors = false\n");
    let few = Site::new("", &posts(3));
    for (name, site) in [
        ("few", few),
        ("full", full),
        ("one more", one_more),
        ("many", many),
    ] {
        let mut stored = 0;
        for nth in 0.. {
            let failing = site.store.clone().failing_sitemap_after(nth);
            let index = whole(&failing);
            match write(
                (&index, &site.settings),
                &site.filters,
                &failing,
                key,
                now(),
                &crate::support::wanted(u32::MAX),
            ) {
                Ok(_) => break,
                Err(error) => {
                    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
                    stored += 1;
                }
            }
        }
        write!(words, "{name}: {stored} ").unwrap();
    }
    // The files and the commit.
    assert_eq!(words, "few: 2 full: 2 one more: 5 many: 6 ");
}

/// Whoever does not want it any more gets nothing, and what is stored stays, whenever that is.
#[test]
fn a_sitemap_that_nobody_wants_any_more_is_not_written() {
    let site = Site::new("", &posts(3));
    let before = site.files(now());
    let write_for = |times| {
        write(
            (&whole(&site.store), &site.settings),
            &site.filters,
            &site.store,
            Fingerprint::of(b"another site"),
            now(),
            &crate::support::wanted(times),
        )
    };
    let given_up = (0..).take_while(|times| write_for(*times) == Ok(None));
    let given_up = given_up.inspect(|_| assert_eq!(site.store.sitemap_files(), before));
    assert!(given_up.count() > 0);
}
