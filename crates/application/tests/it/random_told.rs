//! Random histories, moments, and restarts of a site: what plugins are told is what somebody finds who compares the
//! whole site with how it was before, and hidden items change nothing of it (specs/039-live-content-updates SC-010).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use application::content::SiteRules;
use application::index::{ContentIndex as _, IndexStore as _};
use application::live::{Before, Published, Told, changes};
use application::visibility::Visitors;
use domain::address::Address;
use domain::configuration::EnvironmentName;
use domain::content::{ContentChange, ContentId, ContentItem, ContentKind};
use domain::media::Library;
use domain::repository::CommitId;
use jiff::Timestamp;
use proptest::prelude::{Strategy, any};
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use testkit::fakes::{FakeIndex, FakeIndexStore, FakeMarkup};

use crate::history::{History, START, settings};
use crate::random_updates::{Edit, State, commit};

/// What happens after some edits are committed: how, and how many days later.
type Step = (Vec<Edit>, u8, usize);

/// How often each happened in the histories.
#[derive(Debug, Default)]
struct Seen {
    told: usize,
    quiet: usize,
    restarts: usize,
    configured: usize,
    moved: usize,
}

/// A commit that a server served.
struct Served {
    commit: CommitId,
    site: String,
    /// The index that updates made.
    updated: FakeIndex,
    /// The one that a rebuild of the commit makes.
    whole: FakeIndex,
}

/// What a visitor sees who looks at everything: each item, where it is, and all there is to see of it.
type Everything = BTreeMap<ContentId, ((ContentKind, Address), String)>;

impl Served {
    /// What is different at `now`, in `later`, from this one at `moment`. Which of the two indexes this has is said by
    /// `updated`.
    fn to(
        &self,
        moment: Timestamp,
        (later, now): (&Self, Timestamp),
        updated: bool,
    ) -> Vec<ContentChange> {
        let (site, later_site) = (settings(&self.site), settings(&later.site));
        let libraries =
            [&site, &later_site].map(|site| Library::new(site.library(), &BTreeMap::new()));
        let [library, later_library] = &libraries;
        let index = if updated { &self.updated } else { &self.whole };
        let before = Published {
            visitors: Visitors::new(index, moment),
            rules: SiteRules::of(&site).with_library(library),
            markup: &FakeMarkup,
        };
        let after = Published {
            visitors: Visitors::new(&later.updated, now),
            rules: SiteRules::of(&later_site).with_library(later_library),
            markup: &FakeMarkup,
        };
        changes(&before, &after, updated).unwrap()
    }

    fn everything(&self, moment: Timestamp) -> Everything {
        let site = settings(&self.site);
        let library = Library::new(site.library(), &BTreeMap::new());
        let rules = SiteRules::of(&site).with_library(&library);
        let visitors = Visitors::new(&self.whole, moment);
        let mut everything = Everything::new();
        for kind in [ContentKind::Post, ContentKind::Page] {
            for id in visitors.items(kind, 0, u64::MAX).unwrap() {
                let item = self.whole.get(&id).unwrap().unwrap();
                let Some(address) = visitors.address(&id).unwrap() else {
                    continue;
                };
                let name = |term| self.whole.term(term).unwrap().unwrap();
                let terms = visitors.item_terms(&id).unwrap().unwrap();
                let terms: Vec<_> = { terms.iter() }
                    .map(|term| name(term).term.name().as_str().to_owned())
                    .collect();
                let details = item.item.details();
                let sticky = matches!(&item.item, ContentItem::Post(post) if post.sticky());
                // Always rendered anew, whatever the index has.
                let content = visitors.render(&FakeMarkup, rules, &item).unwrap();
                let seen = format!(
                    "{:?} {:?} {sticky} {terms:?} {:?} {:?} {:?} {:?} {:?} {:?} {content:?}",
                    (&details.title, &details.slug, &details.author),
                    details.dates,
                    details.excerpt,
                    details.featured_image,
                    (&details.gallery, &details.attachments),
                    details.template,
                    item.media,
                    visitors.fields(&id).unwrap(),
                );
                everything.insert(id, ((kind, address), seen));
            }
        }
        everything
    }
}

/// What is different in `is` from `was`, item by item; one whose file has another name now is found by its place.
fn compared(was: &Everything, is: &Everything) -> Vec<ContentChange> {
    let mut found = Vec::new();
    let alone = |one: &Everything, other: &Everything| -> BTreeMap<_, _> {
        { one.iter() }
            .filter(|(id, _)| !other.contains_key(*id))
            .map(|(_, seen)| seen.clone())
            .collect()
    };
    let (gone, new) = (alone(was, is), alone(is, was));
    for (id, now) in is {
        if let Some(before) = was.get(id).filter(|before| *before != now) {
            let (kind, address) = now.0.clone();
            found.push(ContentChange::changed(kind, address, before.0.1.clone()));
        }
    }
    let places: BTreeSet<_> = gone.keys().chain(new.keys()).cloned().collect();
    for place in places {
        let (kind, address) = place.clone();
        match (gone.get(&place), new.get(&place)) {
            (Some(before), Some(now)) if before != now => {
                found.push(ContentChange::changed(kind, address.clone(), address));
            }
            (Some(_), None) => found.push(ContentChange::removed(kind, address)),
            (None, Some(_)) => found.push(ContentChange::published(kind, address)),
            _ => {}
        }
    }
    found.sort();
    found
}

/// Items that nobody can see, which say `edits` of themselves.
fn hidden(edits: usize) -> [(String, String); 3] {
    let item = |name: &str, status: &str, date: &str| {
        let text = format!(
            "+++\ntitle = \"Hidden {edits}\"\nauthor = \"ana\"\nslug = \"{name}\"\nstatus = \"{status}\"\n\
             date = {date}\n+++\nSecret {edits} [f](../posts/f{}.md)\n",
            edits % 6
        );
        (format!("content/posts/{name}.md"), text)
    };
    [
        item("secret", "draft", "2025-01-02T00:00:00Z"),
        item("inside", "private", "2025-01-02T00:00:00Z"),
        item("later", "published", "2027-01-02T00:00:00Z"),
    ]
}

/// What the plugins of a server are told in each step of `steps`, checked against all that a visitor finds. Between
/// the visible items are hidden ones if `with_hidden`.
fn told(
    steps: &[Step],
    with_hidden: bool,
    seen: &mut Seen,
) -> Result<Vec<Vec<ContentChange>>, TestCaseError> {
    let history = History::new();
    let environment = EnvironmentName::new("production").unwrap();
    let store = FakeIndexStore::default();
    let mut state = State::first();
    let mut written = BTreeMap::new();
    let mut commits: BTreeMap<CommitId, Served> = BTreeMap::new();
    let mut now = Timestamp::from_second(START).unwrap();
    let mut note: Option<Told> = None;
    let mut serving: Option<CommitId> = None;
    let mut all = Vec::new();
    let first = (Vec::new(), 0, 0);
    for (day, (edits, how, days)) in (0..).zip(std::iter::once(&first).chain(steps)) {
        let before = state.clone();
        for edit in edits {
            state.apply(*edit);
        }
        if how % 12 == 8 {
            // Somebody changes the configuration, and starts the server again.
            state.apply((4, 0, days * 4));
        }
        let mut files = state.written();
        if with_hidden {
            files.extend(hidden(usize::try_from(day).unwrap()));
        }
        commit(&history, day, &written, &files);
        written = files;
        // The clock of a computer can be set back.
        let hours = [0, 0, 5, 24, 48, -24].get(days % 6).unwrap() * 3_600;
        now = Timestamp::from_second(now.as_second() + hours).unwrap();
        let tip = history.commits().last().unwrap().clone();
        let site = written.get("site.toml").unwrap();
        let whole = FakeIndexStore::default();
        let valid = history.rebuild(site, &whole).is_ok();
        if !valid {
            // The next commit takes back what is wrong with this one.
            state = before;
        }
        // A running server waits with another configuration until it is started again.
        let running = serving.as_ref().and_then(|commit| commits.get(commit));
        let alike = running.is_some_and(|served| served.site == *site);
        let restarts = how % 4 == 0;
        if valid && (alike || restarts) {
            match running.filter(|_| alike) {
                Some(running) => {
                    history.update(site, (&store, &running.updated)).unwrap();
                }
                None => {
                    history.rebuild(site, &store).unwrap();
                }
            }
            let served = Served {
                commit: tip.clone(),
                site: site.clone(),
                updated: store.open().unwrap(),
                whole: whole.open().unwrap(),
            };
            commits.insert(tip.clone(), served);
            serving = Some(tip);
        }
        let served = serving.as_ref().and_then(|commit| commits.get(commit));
        // The plugins are still busy with what they were told before.
        if how % 4 == 1 && note.is_some() {
            continue;
        }
        let served = served.unwrap();
        let told = match Before::of(note.take(), &environment, &served.commit) {
            Before::Nothing => Vec::new(),
            Before::Same(moment) => served.to(moment, (served, now), true),
            Before::Other(commit, moment) => {
                let before = commits.get(&commit).unwrap();
                // Without a restart, the index of the former commit is there still, and the configuration is the same.
                let told = before.to(moment, (served, now), !restarts);
                let (was, is) = (before.everything(moment), served.everything(now));
                proptest::prop_assert_eq!(&told, &compared(&was, &is));
                seen.restarts += usize::from(restarts);
                seen.configured += usize::from(before.site != served.site);
                told
            }
        };
        for change in &told {
            seen.moved += usize::from(change.former().is_some());
        }
        if told.is_empty() {
            seen.quiet += 1;
        } else {
            seen.told += 1;
        }
        all.push(told);
        note = Some(Told {
            environment: environment.clone(),
            commit: served.commit.clone(),
            moment: now,
        });
    }
    Ok(all)
}

/// Some histories of three to nine commits: in shorter ones hardly anything happens.
fn histories() -> impl Strategy<Value = Vec<Step>> {
    let edit = (any::<u8>(), 0_usize..12, 0_usize..12);
    let edits = proptest::collection::vec(edit, 0..4);
    proptest::collection::vec((edits, any::<u8>(), 0_usize..6), 3..10)
}

/// Checks `cases` random histories, in which enough of everything happens.
pub fn check(cases: u32) {
    let seen = RefCell::new(Seen::default());
    let config = Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    };
    let ran = TestRunner::new(config).run(&histories(), |steps| {
        let one = told(&steps, false, &mut seen.borrow_mut())?;
        let other = told(&steps, true, &mut Seen::default())?;
        proptest::prop_assert_eq!(one, other);
        Ok(())
    });
    assert!(ran.is_ok(), "{ran:?}");
    let seen = seen.into_inner();
    let cases = usize::try_from(cases).unwrap();
    assert!(seen.told > cases, "{seen:?}");
    assert!(seen.quiet > cases, "{seen:?}");
    assert!(seen.restarts > cases / 4, "{seen:?}");
    assert!(seen.configured > cases / 50, "{seen:?}");
    assert!(seen.moved > cases / 10, "{seen:?}");
}

#[cfg(debug_assertions)]
#[test]
fn plugins_are_told_what_a_visitor_finds() {
    check(100);
}
