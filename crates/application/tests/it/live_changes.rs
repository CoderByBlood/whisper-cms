//! What visitors find different between two states of a site (specs/039-live-content-updates research R13, FR-026).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::IndexStore;
use application::live::{Published, changes};
use application::visibility::Visitors;
use domain::address::Address;
use domain::content::ContentChange;
use domain::media::Library;
use jiff::Timestamp;
use testkit::fakes::{FakeIndexStore, FakeMarkup};

use crate::history::{History, SITE, START, post, published, settings};
use crate::nth::Nth;

/// The site at one commit, seen at one moment.
struct Seen {
    store: FakeIndexStore,
    /// The settings of the site.
    site: String,
    moment: Timestamp,
}

/// `change` in words, as `changed post /new/ from /old/`.
fn words(change: &ContentChange) -> String {
    let (how, kind, address) = (change.as_str(), change.kind(), change.address());
    let former = { change.former() }.map(|former| format!(" from {former}"));
    let former = former.unwrap_or_default();
    format!("{how} {} {address}{former}", kind.name())
}

impl Seen {
    /// The site at the last commit of `history`, with `site` as its settings, `day` days after the start of 2026.
    fn of(history: &History, site: &str, day: i64) -> Self {
        Self {
            store: history.index(site).0,
            site: site.to_owned(),
            moment: Timestamp::from_second(START + day * 86_400).unwrap(),
        }
    }

    /// What is different in `after`, with only the items looked at that can be if `alike`.
    fn compared(&self, after: &Self, alike: bool) -> Vec<String> {
        let [was, is] = [self, after].map(|seen| Nth::never(seen.store.open().unwrap()));
        let (before_site, after_site) = (settings(&self.site), settings(&after.site));
        let library = Library::default();
        let markup = FakeMarkup;
        let before = Published {
            visitors: Visitors::new(&was, self.moment),
            rules: SiteRules::of(&before_site).with_library(&library),
            markup: &markup,
        };
        let after = Published {
            visitors: Visitors::new(&is, after.moment),
            rules: SiteRules::of(&after_site).with_library(&library),
            markup: &markup,
        };
        let changes = changes(&before, &after, alike).unwrap();
        changes.iter().map(words).collect()
    }

    /// What is different in `after`; that nothing is missed when only some items are looked at is checked too.
    fn to(&self, after: &Self) -> Vec<String> {
        let all = self.compared(after, false);
        if self.site == after.site {
            assert_eq!(self.compared(after, true), all);
        }
        all
    }
}

/// The site in which `files` were changed on each day, one state for each, seen at the end of the first days.
fn states(commits: &[&[(&str, &str)]]) -> Vec<Seen> {
    let history = History::new();
    let state = |(day, files): (i64, &&[(&str, &str)])| {
        history.day(day, files);
        Seen::of(&history, SITE, 10)
    };
    (0..).zip(commits).map(state).collect()
}

const A: &str = "content/posts/a.md";

/// What `next` changes for visitors in a site with `first`.
fn told(first: &[(&str, &str)], next: &[(&str, &str)]) -> Vec<String> {
    let mut base = vec![("site.toml", SITE)];
    base.extend(first);
    let states = states(&[&base, next]);
    let (one, other) = (states.first().unwrap(), states.last().unwrap());
    let nothing: [&str; 0] = [];
    assert_eq!(other.to(other), nothing);
    one.to(other)
}

#[test]
fn what_appears_changes_and_goes_is_told() {
    let (a, b) = (post("a", "A\n"), post("b", "B\n"));
    let first = [(A, a.as_str())];
    assert_eq!(
        told(&first, &[("content/posts/b.md", &b)]),
        ["published post /2025/01/02/b/"]
    );
    assert_eq!(
        told(&first, &[(A, &post("a", "More.\n"))]),
        ["changed post /2025/01/02/a/"]
    );
    assert_eq!(
        told(&first, &[(A, &post("c", "A\n"))]),
        ["changed post /2025/01/02/c/ from /2025/01/02/a/"]
    );
    assert_eq!(told(&first, &[(A, "")]), ["removed post /2025/01/02/a/"]);
}

/// FR-026: whoever listens learns of nothing that visitors cannot see.
#[test]
fn what_is_hidden_is_never_named() {
    let hidden = |status: &str, text: &str| post("a", text).replace("published", status);
    let nothing: [&str; 0] = [];
    for status in ["draft", "private"] {
        let secret = hidden(status, "Secret.\n");
        let first = [(A, secret.as_str())];
        assert_eq!(told(&first, &[(A, &hidden(status, "Other.\n"))]), nothing);
        assert_eq!(told(&first, &[(A, "")]), nothing);
        assert_eq!(told(&[], &first), nothing);
        let shown = post("a", "Secret.\n");
        let published = ["published post /2025/01/02/a/"];
        assert_eq!(told(&first, &[(A, &shown)]), published);
        let removed = ["removed post /2025/01/02/a/"];
        assert_eq!(told(&[(A, &shown)], &first), removed);
    }
    // One that comes later is hidden until then.
    let later = post("a", "Later.\n").replace("2025-01-02", "2026-02-01");
    assert_eq!(told(&[], &[(A, &later)]), nothing);
}

#[test]
fn what_visitors_cannot_tell_apart_is_not_told() {
    let nothing: [&str; 0] = [];
    let first = [(A, &*post("a", "A\n"))];
    assert_eq!(told(&first, &[("README.md", "Read me.\n")]), nothing);
    // Written in another way.
    let same = post("a", "A\n").replace(
        "title = \"T\"\nauthor = \"ana\"",
        "author = \"ana\"\ntitle = \"T\"",
    );
    assert_eq!(told(&first, &[(A, &same)]), nothing);
    // In a file with another name, and changed there.
    let moved = "content/posts/moved.md";
    let renamed = |text: &str| told(&first, &[(A, ""), (moved, &post("a", text))]);
    assert_eq!(renamed("A\n"), nothing);
    assert_eq!(renamed("B\n"), ["changed post /2025/01/02/a/"]);
}

/// An item that says the same, but shows something of another.
#[test]
fn what_shows_a_changed_item_is_told_with_it() {
    let linking = post("linking", "[a](a.md)\n");
    let first = [(A, &*post("a", "A\n")), ("content/posts/l.md", &linking)];
    assert_eq!(
        told(&first, &[(A, &post("c", "A\n"))]),
        [
            "changed post /2025/01/02/c/ from /2025/01/02/a/",
            "changed post /2025/01/02/linking/",
        ]
    );
    let terms = |name: &str| format!("[[terms]]\npath = \"tea\"\nname = \"{name}\"\n");
    let place = "content/taxonomies/categories.toml";
    let held = published(
        "slug = \"a\"\ndate = 2025-01-02T00:00:00Z\ncategories = [\"tea\"]",
        "A\n",
    );
    assert_eq!(
        told(
            &[(A, &held), (place, &terms("Tea"))],
            &[(place, &terms("Teas"))]
        ),
        ["changed post /2025/01/02/a/"]
    );
}

#[test]
fn a_page_takes_those_below_it_along() {
    let page = |fields: &str| published(fields, "P\n");
    let above = page("slug = \"about\"");
    let team = page("slug = \"team\"\nparent = \"about\"");
    let first = [
        ("content/pages/about.md", above.as_str()),
        ("content/pages/team.md", &team),
    ];
    assert_eq!(
        told(
            &first,
            &[("content/pages/about.md", &page("slug = \"us\""))]
        ),
        [
            "changed page /us/ from /about/",
            "changed page /us/team/ from /about/team/"
        ]
    );
    let hidden = above.replace("published", "draft");
    assert_eq!(
        told(&first, &[("content/pages/about.md", &hidden)]),
        ["removed page /about/", "removed page /about/team/"]
    );
}

/// Items appear when their moment comes, without a commit, with what links to them.
#[test]
fn what_time_brings_is_told() {
    let history = History::new();
    let later = post("a", "A\n").replace("2025-01-02", "2026-01-05");
    let page = published("slug = \"p\"\ndate = 2026-01-07T00:00:00Z", "P\n");
    let linking = post("linking", "[a](a.md)\n");
    history.day(
        0,
        &[
            ("site.toml", SITE),
            (A, &later),
            ("content/pages/p.md", &page),
            ("content/posts/l.md", &linking),
        ],
    );
    let at = |day| Seen::of(&history, SITE, day);
    let nothing: [&str; 0] = [];
    assert_eq!(at(2).to(&at(3)), nothing);
    let first = [
        "changed post /2025/01/02/linking/",
        "published post /2026/01/05/a/",
    ];
    // The moment itself is of the time after it.
    assert_eq!(at(3).to(&at(4)), first);
    assert_eq!(at(4).to(&at(5)), nothing);
    assert_eq!(at(5).to(&at(6)), ["published page /p/"]);
    assert_eq!(at(0).to(&at(9)).len(), 3);
    // A clock that was set back.
    assert_eq!(
        at(9).to(&at(0)),
        [
            "changed post /2025/01/02/linking/",
            "removed post /2026/01/05/a/",
            "removed page /p/"
        ]
    );
}

/// The settings of a site can give everything another address.
#[test]
fn another_configuration_is_compared_whole() {
    let history = History::new();
    let front = published("slug = \"welcome\"", "W\n");
    history.day(
        0,
        &[
            ("site.toml", SITE),
            (A, &post("a", "A\n")),
            ("content/pages/w.md", &front),
        ],
    );
    let before = Seen::of(&history, SITE, 10);
    let site = format!("{SITE}[permalinks]\nposts = \"/{{slug}}/\"\n[front_page]\npage = \"w\"\n");
    history.day(1, &[("site.toml", &site)]);
    let after = Seen::of(&history, &site, 10);
    assert_eq!(
        before.to(&after),
        [
            "changed post /a/ from /2025/01/02/a/",
            "changed page / from /welcome/"
        ]
    );
}

/// An address that no request can have leads nowhere.
#[test]
fn what_no_request_can_name_is_not_told() {
    let long = "ü".repeat(100);
    let page = |parent: &str| published(&format!("slug = \"{long}\"{parent}"), "P\n");
    let files: Vec<(String, String)> = (0..5)
        .map(|at: usize| {
            let parent = at
                .checked_sub(1)
                .map(|above| format!("\nparent = \"p{above}\""));
            (
                format!("content/pages/p{at}.md"),
                page(&parent.unwrap_or_default()),
            )
        })
        .collect();
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let told = told(&[], &files);
    // Each adds 601 bytes to an address as a request has it.
    assert_eq!(told.len(), 3);
    let longest = Address::new([long.as_str(); 3]).unwrap();
    assert_eq!(told.last(), Some(&format!("published page {longest}")));
}

#[test]
fn an_index_that_cannot_be_read_is_an_error_wherever_it_fails() {
    let first = post("linking", "[a](a.md)\n");
    let held = published(
        "slug = \"a\"\ndate = 2025-01-02T00:00:00Z\ncategories = [\"tea\"]",
        "A\n",
    );
    let later = held
        .replace("2025-01-02", "2026-01-05")
        .replace("\"a\"", "\"later\"");
    let page = published("slug = \"p\"\ndate = 2026-01-07T00:00:00Z", "P\n");
    let terms = "[[terms]]\npath = \"tea\"\nname = \"Tea\"\n";
    let mut states = states(&[
        &[
            ("site.toml", SITE),
            (A, &held),
            ("content/posts/later.md", &later),
            ("content/pages/p.md", &page),
            ("content/posts/l.md", &first),
            ("content/taxonomies/categories.toml", terms),
        ],
        &[(A, &held.replace("\"a\"", "\"b\""))],
    ]);
    let after = states.pop().unwrap();
    let before = states.pop().unwrap();
    let start = Timestamp::from_second(START).unwrap();
    let site = settings(SITE);
    let compared = |lefts: [usize; 2], alike| {
        let [was, is] = [(&before, lefts[0]), (&after, lefts[1])]
            .map(|(seen, left)| Nth::failing(seen.store.open().unwrap(), left));
        let published = |index, moment| Published {
            visitors: Visitors::new(index, moment),
            rules: SiteRules::of(&site),
            markup: &FakeMarkup,
        };
        changes(
            &published(&was, start),
            &published(&is, after.moment),
            alike,
        )
    };
    for alike in [true, false] {
        let all = compared([usize::MAX; 2], alike).unwrap();
        assert_eq!(all.len(), 4);
        for which in [0, 1] {
            let failures = (0..).map(|left| {
                let mut lefts = [usize::MAX; 2];
                lefts[which] = left;
                compared(lefts, alike)
            });
            let failed = failures.take_while(|told| match told {
                Ok(told) => {
                    assert_eq!(*told, all);
                    false
                }
                Err(error) => {
                    assert_eq!(*error, Nth::<()>::failure());
                    true
                }
            });
            assert!(failed.count() > 5);
        }
    }
}
