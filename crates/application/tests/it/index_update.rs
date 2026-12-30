//! An index that is updated from one commit to the next, against one that is built from the later commit
//! (specs/039-live-content-updates research R1, R2, R4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use application::index::{
    Asked, ContentIndex, IndexError, IndexStore, RebuildError, RecordName, Updated, snapshot,
};
use application::repository::GitError;
use domain::content::ContentId;
use domain::repository::RepositoryPath;
use testkit::fakes::FakeIndexStore;

use crate::history::{History, SITE, of_another_program, post, published};
use crate::nth::Nth;

/// A file of a site and its text; an empty one removes it.
type Change<'a> = (&'a str, &'a str);

/// A site, the index that is served, and the store that it was opened from.
struct Site {
    history: History,
    settings: String,
    store: FakeIndexStore,
    day: i64,
}

fn page(fields: &str, body: &str) -> String {
    published(fields, body)
}

/// Twenty posts that nothing asks for, so that no change is of half of the items.
fn fillers() -> Vec<(String, String)> {
    let one = |at| {
        (
            format!("content/posts/f{at}.md"),
            post(&format!("f{at}"), "F\n"),
        )
    };
    (0..20).map(one).collect()
}

fn terms(names: &[(&str, &str)]) -> String {
    let one =
        |(path, name): &(&str, &str)| format!("[[terms]]\npath = \"{path}\"\nname = \"{name}\"\n");
    names.iter().map(one).collect()
}

impl Site {
    /// A site in which much depends on something else.
    fn new() -> Self {
        Self::with("")
    }

    /// The same with `more` in its settings.
    fn with(more: &str) -> Self {
        let settings = format!("{SITE}{more}");
        let history = History::new();
        let fillers = fillers();
        let mut files: Vec<Change<'_>> = { fillers.iter() }
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let own = [
            ("site.toml", settings.clone()),
            ("content/pages/about.md", page("slug = \"about\"", "Us.\n")),
            (
                "content/pages/team.md",
                page("slug = \"team\"\nparent = \"about\"", "Team.\n"),
            ),
            ("content/posts/target.md", post("target", "Here.\n")),
            (
                "content/posts/linking.md",
                post("linking", "[t](target.md)\n[a](../pages/team.md)\n"),
            ),
            (
                "content/posts/shows.md",
                post("shows", "<use-pattern name=\"outer\" />\n"),
            ),
            (
                "content/posts/picture.md",
                post(
                    "picture",
                    "![A cup](../../media/cup.png)\n[plan](../../media/plan.pdf)\n",
                ),
            ),
            (
                "content/posts/front.md",
                published(
                    "slug = \"front\"\ndate = 2025-01-02T00:00:00Z\nfeatured_image = { file = \"cup.png\", alt = \"A cup\" }",
                    "Front.\n",
                ),
            ),
            (
                "content/posts/held.md",
                published(
                    "slug = \"held\"\ndate = 2025-01-02T00:00:00Z\ncategories = [\"tea/green\"]",
                    "Held.\n",
                ),
            ),
            (
                "content/patterns/outer.md",
                "<use-pattern name=\"inner\" />\n".to_owned(),
            ),
            (
                "content/patterns/inner.md",
                "[t](../posts/target.md)\n![A pot](../../media/pot.png)\n".to_owned(),
            ),
            (
                "content/taxonomies/categories.toml",
                terms(&[("tea", "Tea"), ("tea/green", "Green")]),
            ),
            ("media/cup.png", "a cup".to_owned()),
            ("media/pot.png", "a pot".to_owned()),
            ("media/plan.pdf", "a plan".to_owned()),
        ];
        files.extend(own.iter().map(|(path, text)| (*path, text.as_str())));
        history.day(0, &files);
        let store = history.index(&settings).0;
        Self {
            history,
            settings,
            store,
            day: 0,
        }
    }

    fn commit(&mut self, changes: &[Change<'_>]) {
        self.day += 1;
        self.history.day(self.day, changes);
    }

    /// Commits `changes` and updates to them. The index is that of a rebuild.
    fn change(&mut self, changes: &[Change<'_>]) -> Updated {
        self.commit(changes);
        let served = Nth::never(self.store.open().unwrap());
        let updated = self.history.update(&self.settings, (&self.store, &served));
        let updated = updated.unwrap();
        self.is_as_rebuilt();
        assert_eq!(&updated.build, self.store.open().unwrap().build());
        updated
    }

    /// Checks that the store has what a rebuild of the last commit gives.
    fn is_as_rebuilt(&self) {
        let rebuilt = self.history.index(&self.settings).0.open().unwrap();
        let there = self.store.open().unwrap();
        assert_eq!(snapshot(&there), snapshot(&rebuilt));
        assert_eq!(there.states(), rebuilt.states());
        assert_eq!(there.former(), rebuilt.former());
        assert_eq!(there.build(), rebuilt.build());
    }

    /// The files whose items the update of `changes` made again; only a part of the index was written.
    fn changed(&mut self, changes: &[Change<'_>]) -> Vec<String> {
        let updated = self.change(changes);
        assert!(!updated.rebuilt, "{changes:?}");
        names(&updated.changed)
    }
}

fn names(ids: &BTreeSet<ContentId>) -> Vec<String> {
    let name = |id: &ContentId| id.to_string().replace("content/", "").replace(".md", "");
    ids.iter().map(name).collect()
}

const TARGET: &str = "content/posts/target.md";

#[test]
fn a_changed_text_is_written_alone() {
    let mut site = Site::new();
    let updated = site.change(&[(TARGET, &post("target", "There.\n"))]);
    assert_eq!(names(&updated.changed), ["posts/target"]);
    // Its own record, and the addresses that it and its listing had before the commit, which may be theirs still.
    assert_eq!((updated.written, updated.rebuilt), (3, false));
}

#[test]
fn what_is_no_content_changes_only_the_build_record() {
    let mut site = Site::new();
    let before = site.store.open().unwrap().build().clone();
    let updated = site.change(&[("README.md", "Read me.\n")]);
    assert_eq!((updated.written, updated.changed.len()), (0, 0));
    assert_ne!(updated.build.commit, before.commit);
    assert_eq!(updated.build.digest, before.digest);
}

#[test]
fn a_changed_address_changes_what_links_to_it() {
    let mut site = Site::new();
    // The post links to it, and the other shows a pattern in a pattern that does.
    let all = ["posts/linking", "posts/shows", "posts/target"];
    assert_eq!(site.changed(&[(TARGET, &post("goal", "Here.\n"))]), all);
    // A page above another.
    let about = page("slug = \"us\"", "Us.\n");
    let moved = site.changed(&[("content/pages/about.md", &about)]);
    assert_eq!(moved, ["posts/linking", "pages/about", "pages/team"]);
    // Hidden, and seen again.
    let hidden = about.replace("published", "private");
    let gone = site.changed(&[("content/pages/about.md", &hidden)]);
    assert_eq!(gone, ["posts/linking", "pages/about", "pages/team"]);
    let back = site.changed(&[("content/pages/about.md", &about)]);
    assert_eq!(back, ["posts/linking", "pages/about", "pages/team"]);
}

#[test]
fn an_item_that_comes_and_goes_changes_what_names_it() {
    let mut site = Site::new();
    let new = post("new", "New.\n");
    assert_eq!(
        site.changed(&[("content/posts/new.md", &new)]),
        ["posts/new"]
    );
    let linking = post("linking", "[n](new.md)\n");
    let changes = [("content/posts/linking.md", linking.as_str())];
    assert_eq!(site.changed(&changes), ["posts/linking"]);
    // What links to it goes with it.
    let plain = post("linking", "Nothing.\n");
    let changes = [
        ("content/posts/new.md", ""),
        ("content/posts/linking.md", plain.as_str()),
    ];
    assert_eq!(site.changed(&changes), ["posts/linking", "posts/new"]);
    // Back, with its former address, and then renamed.
    assert_eq!(
        site.changed(&[("content/posts/new.md", &new)]),
        ["posts/new"]
    );
    let changes = [
        ("content/posts/new.md", ""),
        ("content/posts/newer.md", &post("newer", "New.\n")),
    ];
    assert_eq!(site.changed(&changes), ["posts/new", "posts/newer"]);
    // Another item takes over the address that was left.
    let changes = [("content/posts/other.md", new.as_str())];
    assert_eq!(site.changed(&changes), ["posts/other"]);
}

#[test]
fn terms_patterns_and_media_change_the_items_that_have_them() {
    let mut site = Site::new();
    let renamed = terms(&[("tea", "Teas"), ("tea/green", "Green")]);
    let changes = [("content/taxonomies/categories.toml", renamed.as_str())];
    assert_eq!(site.changed(&changes), ["posts/held"]);
    let changes = [("content/patterns/inner.md", "Changed.\n")];
    assert_eq!(site.changed(&changes), ["posts/shows"]);
    let changes = [
        ("content/patterns/outer.md", "No other.\n"),
        ("content/patterns/inner.md", ""),
        ("content/patterns/third.md", "Used by none.\n"),
    ];
    assert_eq!(site.changed(&changes), ["posts/shows"]);
    let changes = [("media/cup.png", "another cup")];
    assert_eq!(site.changed(&changes), ["posts/front", "posts/picture"]);
    let changes = [("media/new.png", "used by none"), ("media/pot.png", "")];
    assert_eq!(site.changed(&changes), Vec::<String>::new());
}

#[test]
fn everything_is_built_again_when_that_is_less_work() {
    let mut site = Site::new();
    let fillers = fillers();
    let changes: Vec<(String, String)> = { fillers.iter() }
        .map(|(path, text)| (path.clone(), text.replace("F\n", "G\n")))
        .collect();
    let changes: Vec<Change<'_>> = { changes.iter() }
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let updated = site.change(&changes);
    assert!(updated.rebuilt);
    let states = site.store.open().unwrap().states().unwrap();
    assert_eq!(updated.written, u64::try_from(states.len()).unwrap());
    let items = states
        .keys()
        .filter(|name| matches!(name, RecordName::Item(_)));
    assert_eq!(updated.changed.len(), items.count());
}

#[test]
fn an_index_that_somebody_else_built_meanwhile_is_built_again() {
    let mut site = Site::new();
    let served = Nth::never(site.store.open().unwrap());
    site.commit(&[(TARGET, &post("goal", "Here.\n"))]);
    site.history.rebuild(&site.settings, &site.store).unwrap();
    site.commit(&[("content/posts/new.md", &post("new", "New.\n"))]);
    let updated = site
        .history
        .update(&site.settings, (&site.store, &served))
        .unwrap();
    // Relative to what was served, both differ.
    let changed = names(&updated.changed);
    assert!(updated.rebuilt);
    assert!(
        ["posts/new", "posts/target"]
            .iter()
            .all(|name| changed.contains(&(*name).to_owned()))
    );
    site.is_as_rebuilt();
}

#[test]
fn a_store_that_lost_its_index_gets_a_new_one() {
    let mut site = Site::new();
    let served = Nth::never(site.store.open().unwrap());
    site.store = FakeIndexStore::default();
    site.commit(&[(TARGET, &post("goal", "Here.\n"))]);
    let updated = site.history.update(&site.settings, (&site.store, &served));
    assert!(updated.unwrap().rebuilt);
    site.is_as_rebuilt();
}

/// The library and the service that makes variants of pictures.
const LIBRARY: &str = "[library.photos]\nplugin = \"acme/photocloud\"\n";
const VARIANTS: &str = "[media]\nvariants = \"photos\"\n";

/// Each record that goes is counted as one that is written.
#[test]
fn a_record_that_goes_is_counted() {
    let mut site = Site::new();
    let third = "content/patterns/third.md";
    let there = site.change(&[(third, "Used by none.\n")]);
    assert_eq!((there.written, there.rebuilt), (1, false));
    let gone = site.change(&[(third, "")]);
    assert_eq!((gone.written, gone.rebuilt), (1, false));
}

/// Two indexes that answer searches or updates in another way are not the same, though every page looks the same.
#[test]
fn what_a_text_asks_for_and_its_words_are_in_the_digest() {
    let digest = |more: &str, name: &str| {
        let settings = format!("{SITE}{more}");
        let shows = published(
            "slug = \"a\"\ndate = 2025-01-02T00:00:00Z\n[fields]\nnote = \"Tide\"",
            &format!("<use-pattern name=\"{name}\" />\n"),
        );
        let files = [
            ("site.toml", settings.as_str()),
            ("content/posts/a.md", shows.as_str()),
            ("content/patterns/one.md", "Same.\n"),
            ("content/patterns/two.md", "Same.\n"),
        ];
        let history = History::of(&[&files]);
        let index = history.index(&settings).0.open().unwrap();
        index.build().digest
    };
    let note = "[fields.posts.note]\ntype = \"text\"\n";
    let searched = format!("{note}searchable = true\n");
    let plain = digest(note, "one");
    assert_eq!(digest(note, "one"), plain);
    assert_ne!(digest(note, "two"), plain);
    assert_ne!(digest(&searched, "one"), plain);
}

/// The settings that shape an index are compared, and not the files (specs/040-blue-green-swaps research R4).
#[test]
fn a_setting_that_shapes_the_index_builds_it_again_and_no_other_does() {
    let title = SITE.replace("Example", "Another");
    let site = |line: &str| SITE.replace("[environments]", &format!("{line}\n[environments]"));
    let and = |more: &str| format!("{SITE}{more}");
    let used_on = [
        title.clone(),
        site("description = \"What it is\""),
        // The host is in no address of the site itself.
        SITE.replace("https://example.com/", "http://example.org:81/"),
        and("test = \"next\"\n"),
        and("[search]\nleave_out = [\"pages\"]\n"),
        and("[feeds]\nentries = 3\ntext = \"summary\"\n"),
        and("[discovery]\nsearch_engines = false\n"),
        and("[sitemap]\nenabled = false\n"),
        and("[robots]\ndisallow = [\"/about/\"]\n"),
        and("[menus]\nmain = [{ item = \"pages/about\" }]\n"),
        and("[rate_limit]\nrequests_per_minute = 7\n"),
        and("[[cors]]\npath = \"/feed/\"\norigins = [\"https://example.net\"]\n"),
    ];
    let built_again = [
        SITE.replace("https://example.com/", "https://example.com/blog/"),
        SITE.replace("\"UTC\"", "\"Europe/London\""),
        site("language = \"de\""),
        site("default_category = \"tea\""),
        and("[taxonomies.series]\nname = \"Series\"\nkinds = [\"posts\"]\n"),
        and("[types.recipes]\nname = \"Recipes\"\n"),
        and("[fields.posts.note]\ntype = \"text\"\n"),
        and("[permalinks]\nposts = \"/{slug}/\"\n"),
        and("[permalinks]\nper_page = 3\n"),
        and("[permalinks]\nautomatic_redirects = false\n"),
        and("[search]\nenabled = false\n"),
        and("[feeds]\nbase = \"news\"\n"),
        and("[front_page]\npage = \"about\"\n"),
        and("[[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n"),
        and("[html]\nattributes = [\"class\"]\n"),
        and(LIBRARY),
    ];
    let cases = { used_on.map(|to| (to, false)).into_iter() }
        .chain(built_again.map(|to| (to, true)))
        .map(|(to, again)| (SITE.to_owned(), to, again));
    let with_variants = and(&format!("{LIBRARY}{VARIANTS}"));
    let moved = with_variants.replace("example.com", "example.org");
    let more = [
        (and(LIBRARY), with_variants.clone(), true),
        // The service is told where the site's own pictures are.
        (with_variants, moved, true),
    ];
    for (from, to, again) in cases.chain(more) {
        let mut site = Site::with(from.strip_prefix(SITE).unwrap());
        site.settings.clone_from(&to);
        let target = post("goal", "Here.\n");
        let updated = site.change(&[("site.toml", &to), (TARGET, &target)]);
        assert_eq!(updated.rebuilt, again, "{to}");
    }
}

/// An index of another WhisperCMS may hold content that was read or cleaned in another way, so none of its records
/// is kept (specs/089-page-feed-repairs FR-018).
#[test]
fn an_index_of_another_program_is_never_brought_up_to_date() {
    let mut site = Site::new();
    // Its records are not those of the commit.
    site.store = of_another_program(&site.store);
    let updated = site.change(&[(TARGET, &post("goal", "Here.\n"))]);
    assert!(updated.rebuilt);
    let again = site.change(&[(TARGET, &post("goal", "There.\n"))]);
    assert!(!again.rebuilt);
}

/// What lies between the two commits had other settings, and gave the site addresses that it does not have any more.
#[test]
fn settings_that_came_and_went_leave_their_former_addresses() {
    let mut site = Site::new();
    let other = format!("{SITE}[permalinks]\nposts = \"/{{slug}}/\"\n");
    site.commit(&[("site.toml", &other)]);
    site.commit(&[("content/pages/new.md", &page("slug = \"new\"", "New.\n"))]);
    let updated = site.change(&[("site.toml", SITE)]);
    assert!(!updated.rebuilt);
    assert_eq!(updated.build.line, 4);
    let former = site.store.open().unwrap().former().unwrap();
    let had = |address: &str| {
        let mut all = former.values().flatten();
        all.any(|one| one.address.to_string() == address)
    };
    assert!(had("/target/") && !had("/goal/"));
}

#[test]
fn content_that_is_not_valid_is_refused_and_nothing_is_written() {
    let mut site = Site::new();
    let before = snapshot(&site.store.open().unwrap());
    site.commit(&[(TARGET, "")]);
    let served = Nth::never(site.store.open().unwrap());
    let refused = site
        .history
        .update(&site.settings, (&site.store, &served))
        .unwrap_err();
    let whole = FakeIndexStore::default();
    assert_eq!(
        refused,
        site.history.rebuild(&site.settings, &whole).unwrap_err()
    );
    assert!(matches!(refused, RebuildError::Invalid(_)));
    assert_eq!(snapshot(&site.store.open().unwrap()), before);
    assert_eq!(site.store.commits(), 1);
}

#[test]
fn several_commits_and_merges_add_their_former_addresses() {
    let mut site = Site::new();
    for slug in ["one", "two", "three"] {
        site.commit(&[(TARGET, &post(slug, "Here.\n"))]);
    }
    site.change(&[]);
    let linking = post("links", "[t](target.md)\n");
    let updated = site.change(&[("content/posts/linking.md", &linking)]);
    assert_eq!(updated.build.line, 6);
    // Those of both posts, and of their listing.
    assert_eq!(site.store.open().unwrap().former().unwrap().len(), 3);
    // Between them the base of pages changed and came back.
    let other = format!("{SITE}[permalinks]\npage_base = \"seite\"\n");
    site.commit(&[("site.toml", &other)]);
    let settings = site.settings.clone();
    site.commit(&[("site.toml", &settings)]);
    let updated = site.change(&[]);
    assert_eq!(updated.build.former_page_bases.len(), 1);
    let updated = site.change(&[(TARGET, &post("four", "Here.\n"))]);
    assert_eq!(updated.build.former_page_bases.len(), 1);
}

#[test]
fn a_merge_is_one_commit_of_the_line() {
    let site = Site::new();
    let branch = domain::configuration::BranchName::new("side").unwrap();
    let at = |days: i64| crate::history::START + days * 86_400;
    let mut last = None;
    for (day, slug) in [(1, "side"), (2, "two")] {
        let changes = [(TARGET, post(slug, "Here.\n"))];
        let changes = changes
            .each_ref()
            .map(|(path, text)| (*path, text.as_str()));
        let commit = site.history.changes(at(day), &changes);
        last = Some(site.history.remote().push(&branch, commit));
    }
    let last = last.unwrap();
    let two = post("two", "Here.\n");
    let merge = site
        .history
        .changes(at(3), &[(TARGET, &two)])
        .merging(&last);
    site.history.push(merge);
    let served = Nth::never(site.store.open().unwrap());
    let updated = site
        .history
        .update(&site.settings, (&site.store, &served))
        .unwrap();
    site.is_as_rebuilt();
    assert_eq!((updated.build.line, updated.rebuilt), (2, false));
}

#[test]
fn a_served_commit_that_is_not_on_the_line_leads_to_all_of_it() {
    let mut site = Site::new();
    let first = site.history.commits().first().unwrap().clone();
    site.change(&[(TARGET, &post("goal", "Here.\n"))]);
    // The next commit does not come after that one.
    let other = post("aim", "Here.\n");
    let commit = site
        .history
        .changes(crate::history::START + 900_000, &[(TARGET, &other)]);
    site.history.push(commit.from(Some(&first)));
    let served = Nth::never(site.store.open().unwrap());
    let updated = site
        .history
        .update(&site.settings, (&site.store, &served))
        .unwrap();
    assert!(!updated.rebuilt);
    assert_eq!(updated.build.line, 2);
    site.is_as_rebuilt();
}

#[test]
fn a_site_whose_changed_addresses_do_not_redirect_has_no_line() {
    let mut site = Site::with("[permalinks]\nautomatic_redirects = false\n");
    let updated = site.change(&[(TARGET, &post("goal", "Here.\n"))]);
    assert_eq!((updated.build.line, updated.rebuilt), (0, false));
}

#[test]
fn only_what_changed_is_read() {
    let mut site = Site::new();
    for day in 0..30 {
        site.commit(&[(TARGET, &post("target", &format!("{day}\n")))]);
    }
    site.change(&[]);
    site.commit(&[(TARGET, &post("goal", "Here.\n"))]);
    let served = Nth::never(site.store.open().unwrap());
    site.history
        .update(&site.settings, (&site.store, &served))
        .unwrap();
    let calls = site.history.repositories().calls();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for call in calls {
        *counts.entry(call).or_default() += 1;
    }
    // What differs, for the check and for the line, and the files of the served commit.
    assert_eq!(counts.get("changed_files"), Some(&3), "{counts:?}");
    // The changed post to check it and for its text, the two patterns, the terms, and twice the beginning of the
    // picture in the pattern that links to the post.
    assert_eq!(counts.get("read"), Some(&7), "{counts:?}");
    assert!(counts.get("read_blob") <= Some(&3), "{counts:?}");
    site.is_as_rebuilt();
}

/// What the text of `name` asks for, among all that any text of the site can.
#[test]
fn everything_that_a_text_asks_for_is_written_down() {
    let site = Site::new();
    let index = site.store.open().unwrap();
    let states = index.states().unwrap();
    let id = |name: &str| {
        let ids = states.keys().filter_map(|state| match state {
            RecordName::Item(id) => Some(id.clone()),
            _ => None,
        });
        { ids.into_iter() }
            .find(|id| id.to_string() == format!("content/{name}.md"))
            .unwrap()
    };
    let asking = |asked: &Asked| names(&index.asked_for(asked).unwrap());
    let item = |name| asking(&Asked::Item(id(name)));
    assert_eq!(item("posts/target"), ["posts/linking", "posts/shows"]);
    assert_eq!(item("pages/team"), ["posts/linking"]);
    assert_eq!(item("posts/shows"), Vec::<String>::new());
    let pattern = |name| {
        asking(&Asked::Pattern(
            domain::content::PatternName::new(name).unwrap(),
        ))
    };
    assert_eq!(pattern("outer"), ["posts/shows"]);
    assert_eq!(pattern("inner"), ["posts/shows"]);
    let medium = |path| asking(&Asked::Medium(RepositoryPath::new(path).unwrap()));
    assert_eq!(medium("media/cup.png"), ["posts/front", "posts/picture"]);
    assert_eq!(medium("media/pot.png"), ["posts/shows"]);
    assert_eq!(medium("media/plan.pdf"), ["posts/picture"]);
}

/// The changes of the next tests: one of every sort.
fn some(site: &mut Site) {
    site.commit(&[
        (TARGET, &post("goal", "Here.\n")),
        ("content/posts/f1.md", ""),
        ("content/pages/about.md", &page("slug = \"us\"", "Us.\n")),
        ("content/patterns/inner.md", "Changed.\n"),
        ("media/cup.png", "another cup"),
    ]);
}

#[test]
fn a_served_index_that_cannot_be_read_gives_an_error_or_the_right_index() {
    let mut reads = 0;
    for left in 0.. {
        let mut site = Site::new();
        some(&mut site);
        let served = Nth::failing(site.store.open().unwrap(), left);
        match site.history.update(&site.settings, (&site.store, &served)) {
            Ok(updated) => {
                site.is_as_rebuilt();
                if !updated.rebuilt {
                    reads = left;
                    break;
                }
            }
            Err(error) => {
                assert_eq!(error, Nth::<()>::failure().into());
                assert_eq!(site.store.commits(), 1);
            }
        }
    }
    assert!(reads > 30, "{reads}");
}

#[test]
fn a_repository_that_cannot_be_read_gives_an_error_or_the_right_index() {
    let failure = || GitError::Damaged {
        reason: "told to fail".to_owned(),
    };
    // Every call of an update fails once; the first round only counts them.
    let mut calls = 0;
    let mut place = None;
    loop {
        let mut site = Site::new();
        some(&mut site);
        let clone = site.history.cloned();
        let tip = site.history.commits().last().unwrap().clone();
        let served = Nth::never(site.store.open().unwrap());
        let repositories = site.history.repositories();
        repositories.forget_calls();
        if let Some(place) = place {
            repositories.fail_after(place, failure());
        }
        let stores = (&site.store, &served);
        let updated = site
            .history
            .update_from(&clone, &tip, &site.settings, stores);
        if place.is_none() {
            calls = repositories.calls().len();
        }
        if updated.is_ok() {
            site.is_as_rebuilt();
        } else {
            assert_eq!(site.store.commits(), 1, "{place:?}");
        }
        place = Some(place.map_or(0, |place| place + 1));
        if place == Some(calls) {
            break;
        }
    }
    assert!(calls > 10, "{calls}");
}

#[test]
fn a_store_that_cannot_be_written_leaves_the_index() {
    type Break = fn(FakeIndexStore) -> FakeIndexStore;
    let breaks: [(Break, bool); 7] = [
        (|store| store.failing_put_after(1), false),
        (FakeIndexStore::failing_put_address, false),
        (FakeIndexStore::failing_put_redirect, false),
        (FakeIndexStore::failing_put_content, false),
        (FakeIndexStore::failing_put_pattern, false),
        (FakeIndexStore::failing_commit, false),
        (FakeIndexStore::being_rebuilt, true),
    ];
    for (place, (broken, is_in_use)) in breaks.into_iter().enumerate() {
        let mut site = Site::new();
        some(&mut site);
        let served = Nth::never(site.store.open().unwrap());
        let store = broken(std::mem::take(&mut site.store));
        let error = site
            .history
            .update(&site.settings, (&store, &served))
            .unwrap_err();
        let in_use = matches!(error, RebuildError::Index(IndexError::InUse));
        assert_eq!(in_use, is_in_use, "{place}: {error}");
        assert_eq!(
            snapshot(&store.open().unwrap()),
            snapshot(&served.index),
            "{place}"
        );
    }
}
