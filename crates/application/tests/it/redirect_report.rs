//! Contract tests of `list_redirects` (specs/015-redirects contracts/library-api.md, US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::{IndexError, IndexStore};
use application::visibility::{ListError, ListedRedirect, RedirectReport, list_redirects};
use domain::address::{Address, Target};
use domain::configuration::SiteConfiguration;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::redirect::{Holder, RedirectReason, StoredRedirect};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::sample_base;
use testkit::fakes::{FakeIndex, FakeIndexStore};

use crate::history::{History, SITE, post, published, settings};
use crate::nth::Nth;

const HELLO: &str = "content/posts/hello.md";

pub fn moment() -> Timestamp {
    "2026-07-01T00:00:00Z".parse().unwrap()
}

fn list(
    store: &FakeIndexStore,
    commit: &CommitId,
    site: &SiteConfiguration,
) -> Result<RedirectReport, ListError> {
    list_after(usize::MAX, store, commit, site)
}

/// [`list`], whose reads of the index fail after `left` of them.
fn list_after(
    left: usize,
    store: &FakeIndexStore,
    commit: &CommitId,
    site: &SiteConfiguration,
) -> Result<RedirectReport, ListError> {
    let store = FailingStore { store, left };
    list_redirects(&store, commit, SiteRules::of(site), moment())
}

/// `redirect` in words, `since` as the position of its commit among `commits`.
fn line(redirect: &ListedRedirect, commits: &[CommitId]) -> String {
    let flag = |set: bool, name: &'static str| set.then(|| name.to_owned());
    let since = redirect.since.as_ref().map(|since| {
        let at = commits.iter().position(|commit| commit == since).unwrap();
        format!("since {at}")
    });
    let to = redirect.to.as_ref().map(|to| {
        let to = to.written(sample_base());
        to.strip_prefix("https://example.com")
            .unwrap_or(&to)
            .to_owned()
    });
    [
        Some(redirect.from.to_string()),
        Some(redirect.reason.as_str().to_owned()),
        flag(redirect.permanent, "permanent"),
        flag(redirect.below, "below"),
        to,
        flag(!redirect.leads, "nowhere"),
        since,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// A site with every sort of redirect: its settings and its history.
fn site() -> (String, History) {
    let tagged = |slug: &str| {
        published(
            &format!("slug = \"{slug}\"\ndate = 2025-01-02T00:00:00Z\ntags = [\"fast\"]"),
            "Hi\n",
        )
    };
    let after = [
        ("/tag/fast/", "/about/", ""),
        ("/shop/", "https://shop.example.net/", "permanent = false\n"),
        ("/v1/", "/about/", "below = true\n"),
        ("/chain/", "/shop/", ""),
        ("/to-old/", "/2025/01/02/one/", ""),
        ("/file/", "/media/report.pdf", ""),
    ]
    .iter()
    .fold(
        format!("{SITE}[permalinks]\ntag_base = \"label\"\n"),
        |site, (from, to, options)| {
            format!("{site}[[redirects]]\nfrom = \"{from}\"\nto = \"{to}\"\n{options}")
        },
    );
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            (HELLO, &tagged("one")),
            ("content/posts/later.md", &post("soon", "Later\n")),
            ("content/pages/about.md", &published("", "About\n")),
        ],
        &[(HELLO, &tagged("two"))],
        &[
            ("site.toml", &after),
            (
                "content/posts/later.md",
                &post("late", "Later\n").replace("published", "draft"),
            ),
        ],
    ]);
    (after, history)
}

#[test]
fn every_redirect_is_listed_with_where_it_leads() {
    let (toml, history) = site();
    let (store, _) = history.index(&toml);
    let commits = history.commits();
    let tip = commits.last().unwrap();
    let report = list(&store, tip, &settings(&toml)).unwrap();
    assert_eq!((&report.commit, report.moment), (tip, moment()));
    let lines: Vec<String> = report
        .redirects
        .iter()
        .map(|redirect| line(redirect, &commits))
        .collect();
    assert_eq!(
        lines,
        [
            "/2025/01/02/one/ automatic permanent /2025/01/02/two/ since 1",
            // What it led to is a draft now.
            "/2025/01/02/soon/ automatic permanent nowhere since 2",
            // Followed to the last address, each with its own duration.
            "/chain/ declared permanent https://shop.example.net/",
            "/file/ declared permanent /media/report.pdf nowhere",
            "/shop/ declared https://shop.example.net/",
            // Both declared, and the old address of an archive.
            "/tag/fast/ declared permanent /about/",
            "/tag/fast/ automatic permanent /label/fast/ since 2",
            "/to-old/ declared permanent /2025/01/02/two/",
            "/v1/ declared permanent below /about/",
        ]
    );
}

#[test]
fn a_site_without_redirects_lists_none() {
    let history = History::of(&[&[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))]]);
    let (store, _) = history.index(SITE);
    let commit = history.commits().last().unwrap().clone();
    let report = list(&store, &commit, &settings(SITE)).unwrap();
    assert_eq!(report.redirects, []);
}

#[test]
fn a_redirect_that_goes_through_too_many_leads_nowhere() {
    // The check of the settings refuses one, so it is put into the index.
    let blog = format!("{SITE}[[redirects]]\nfrom = \"/blog/\"\nto = \"/\"\nbelow = true\n");
    let long = format!("/{}", "blog/".repeat(11));
    let one = format!("{SITE}[[redirects]]\nfrom = \"/a/\"\nto = \"{long}\"\n");
    let declared = settings(&one)
        .redirects()
        .declared()
        .first()
        .unwrap()
        .clone();
    let stored = StoredRedirect::new(declared.from().clone(), Some(declared), vec![]).unwrap();
    let history = History::of(&[&[("site.toml", &blog), (HELLO, &post("one", "Hi\n"))]]);
    let (store, _) = history.index(&blog);
    let store = store.with_redirects(&[stored]);
    let commits = history.commits();
    let report = list(&store, commits.last().unwrap(), &settings(&blog)).unwrap();
    assert_eq!(
        line(report.redirects.first().unwrap(), &commits),
        format!("/a/ declared permanent {long} nowhere")
    );
}

#[test]
fn a_list_longer_than_one_read_of_the_index_is_whole_and_in_order() {
    let history = History::of(&[&[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))]]);
    let (store, _) = history.index(SITE);
    let commit = history.commits().last().unwrap().clone();
    let hello = Target::Item(ContentId::new(
        ContentKind::Post,
        ContentPath::new("hello").unwrap(),
    ));
    let stored: Vec<StoredRedirect> = (0..2_500)
        .map(|index| {
            let from = Address::new([format!("old-{index:04}").as_str()]).unwrap();
            let holder = Holder {
                target: hello.clone(),
                since: commit.clone(),
            };
            StoredRedirect::new(from, None, vec![holder]).unwrap()
        })
        .collect();
    let store = store.with_redirects(&stored);
    let report = list(&store, &commit, &settings(SITE)).unwrap();
    let listed: Vec<&Address> = report.redirects.iter().map(|r| &r.from).collect();
    let expected: Vec<&Address> = stored.iter().map(StoredRedirect::address).collect();
    assert_eq!(listed, expected);
    assert!(
        report
            .redirects
            .iter()
            .all(|redirect| redirect.leads && redirect.reason == RedirectReason::Automatic)
    );
}

#[test]
fn every_refusal_of_a_listing_is_one_of_this_one() {
    let (toml, history) = site();
    let (store, _) = history.index(&toml);
    let commit = history.commits().last().unwrap().clone();
    let site = settings(&toml);
    let refused = |store: &FakeIndexStore, commit: &CommitId, toml: &str| {
        list(store, commit, &settings(toml)).unwrap_err().kind()
    };
    assert_eq!(
        refused(&store, &CommitId::from_bytes([7; 20]), &toml),
        "other_commit"
    );
    let zone = toml.replace("\"UTC\"", "\"Europe/London\"");
    assert_eq!(refused(&store, &commit, &zone), "other_time_zone");
    // Other redirects, or the same ones off.
    let other = toml.replace("/media/report.pdf", "/media/other.pdf");
    assert_eq!(refused(&store, &commit, &other), "other_configuration");
    let off = toml.replace(
        "[permalinks]\n",
        "[permalinks]\nautomatic_redirects = false\n",
    );
    assert_eq!(refused(&store, &commit, &off), "other_configuration");
    assert_eq!(
        list(&FakeIndexStore::default(), &commit, &site),
        Err(ListError::Index(IndexError::Missing))
    );
}

/// A store whose index fails at a read.
pub struct FailingStore<'a> {
    pub store: &'a FakeIndexStore,
    pub left: usize,
}

impl IndexStore for FailingStore<'_> {
    type Index = Nth<FakeIndex>;
    type Rebuild = <FakeIndexStore as IndexStore>::Rebuild;
    type Update = <FakeIndexStore as IndexStore>::Update;

    fn update(
        &self,
        types: &domain::content::ContentTypes,
    ) -> Result<Self::Update, application::index::IndexError> {
        self.store.update(types)
    }

    fn tidy(&self) -> Result<(), application::index::IndexError> {
        self.store.tidy()
    }

    fn open(&self) -> Result<Self::Index, IndexError> {
        self.store.open().map(|index| Nth {
            gates: None,
            index,
            left: self.left.into(),
        })
    }

    fn rebuild(&self, types: &domain::content::ContentTypes) -> Result<Self::Rebuild, IndexError> {
        self.store.rebuild(types)
    }
}

#[test]
fn a_read_that_fails_fails_the_listing() {
    let (toml, history) = site();
    let (store, _) = history.index(&toml);
    let commit = history.commits().last().unwrap().clone();
    let site = settings(&toml);
    let mut failed = 0;
    while list_after(failed, &store, &commit, &site) == Err(ListError::Index(Nth::<()>::failure()))
    {
        failed += 1;
    }
    // Every read failed in turn, and then none did.
    assert!(failed > 10, "{failed}");
    assert!(list_after(failed, &store, &commit, &site).is_ok());
}
