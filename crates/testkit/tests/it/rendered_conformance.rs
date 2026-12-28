//! The `RenderedItems` conformance suite against its fake, and against implementations that break
//! each rule, which the suite must reject (specs/018-server-runtime contracts/library-api.md).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use application::serving::{Kept, KeptPrepared, Prepared, RenderedItems, Validity};
use domain::address::Target;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::html::RenderedContent;
use jiff::Timestamp;
use testkit::conformance::rendered_items::{LIMIT, check};
use testkit::fakes::FakeRenderedItems;

#[test]
fn the_fake_passes() {
    assert_eq!(check(&FakeRenderedItems::new(LIMIT)), Ok(()));
}

/// The rule that a [`Broken`] breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    KeepsNothing,
    OneForAll,
    ForEver,
    IgnoresTheStart,
    KeepsErrors,
    StaysPoisoned,
    MakesTogether,
    NoLimit,
    CountsAgain,
    PreparesAgain,
    KeepsBrokenMenus,
    PreparesTogether,
    KeepsWhatChanged,
    StartsEmpty,
    SharesWithTheNext,
}

/// Breaks one rule on purpose.
struct Broken {
    rule: Rule,
    kept: Arc<Mutex<BTreeMap<ContentId, Kept>>>,
    failed: Mutex<Vec<ContentId>>,
    counts: FakeRenderedItems,
}

impl Broken {
    fn new(rule: Rule) -> Self {
        Self {
            rule,
            kept: Arc::default(),
            failed: Mutex::default(),
            counts: FakeRenderedItems::new(LIMIT),
        }
    }

    /// Whether `kept` is reused at `moment`.
    fn reuses(&self, kept: &Kept, moment: Timestamp) -> bool {
        let Validity { from, until } = kept.validity;
        match self.rule {
            Rule::ForEver => true,
            Rule::IgnoresTheStart => Validity { from: None, until }.holds(moment),
            _ => Validity { from, until }.holds(moment),
        }
    }
}

impl RenderedItems for Broken {
    fn get_or_make<E>(
        &self,
        id: &ContentId,
        moment: Timestamp,
        make: impl FnOnce() -> Result<Kept, E>,
    ) -> Result<(Arc<RenderedContent>, bool), E> {
        let path = ContentPath::new("one").ok();
        let shared = path.map(|path| ContentId::new(ContentKind::Post, path));
        let id = shared
            .filter(|_| self.rule == Rule::OneForAll)
            .unwrap_or_else(|| id.clone());
        let whole = self.kept.lock();
        // A poisoned lock is as good as a lost store here.
        let poisoned = whole.is_err() && self.rule == Rule::StaysPoisoned;
        let mut kept = whole.unwrap_or_else(PoisonError::into_inner);
        let found = kept.get(&id).filter(|kept| self.reuses(kept, moment));
        if let Some(found) = found {
            return Ok((Arc::clone(&found.content), false));
        }
        let mut failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        if poisoned || (self.rule == Rule::KeepsErrors && failed.contains(&id)) {
            return Ok((Arc::default(), false));
        }
        if self.rule == Rule::KeepsErrors {
            failed.push(id.clone());
        }
        drop(failed);
        if self.rule == Rule::MakesTogether {
            drop(kept);
            let fresh = make()?;
            kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            let content = Arc::clone(&fresh.content);
            kept.insert(id, fresh);
            return Ok((content, true));
        }
        let fresh = make()?;
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|failed| *failed != id);
        let content = Arc::clone(&fresh.content);
        let fits = self.rule == Rule::NoLimit || fresh.size() <= LIMIT / 40;
        if fits && self.rule != Rule::KeepsNothing {
            kept.insert(id, fresh);
        }
        Ok((content, true))
    }

    /// Counts as the fake does, unless the rule is broken.
    fn get_or_count<E>(
        &self,
        target: &Target,
        kind: ContentKind,
        moment: Timestamp,
        count: impl FnOnce() -> Result<(u64, Validity), E>,
    ) -> Result<u64, E> {
        if self.rule == Rule::CountsAgain {
            return count().map(|(count, _)| count);
        }
        self.counts.get_or_count(target, kind, moment, count)
    }

    /// Prepares as the fake does, unless the rule is broken.
    fn get_or_prepare<E>(
        &self,
        moment: Timestamp,
        make: impl FnOnce() -> Result<KeptPrepared, E>,
    ) -> Result<Arc<Prepared>, E> {
        match self.rule {
            Rule::PreparesAgain => make().map(|made| made.prepared),
            Rule::KeepsBrokenMenus => {
                let mut failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
                let one = ContentPath::new("menus").ok();
                let one = one.map(|path| ContentId::new(ContentKind::Post, path));
                if one.as_ref().is_some_and(|one| failed.contains(one)) {
                    return Ok(Arc::default());
                }
                let given = make().map(|made| made.prepared);
                failed.extend(one.filter(|_| given.is_err()));
                given
            }
            Rule::PreparesTogether => make().and_then(|made| {
                // As if it looked again only when it puts them in.
                self.counts.get_or_prepare(moment, || Ok(made))
            }),
            _ => self.counts.get_or_prepare(moment, make),
        }
    }

    fn without(&self, changed: &BTreeSet<ContentId>) -> Self {
        let mut next = Self::new(self.rule);
        let mut stays = { self.kept.lock() }
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        match self.rule {
            Rule::KeepsWhatChanged => {}
            Rule::StartsEmpty => stays.clear(),
            _ => stays.retain(|id, _| !changed.contains(id)),
        }
        if self.rule == Rule::SharesWithTheNext {
            *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = stays;
            next.kept = Arc::clone(&self.kept);
        } else {
            next.kept = Arc::new(Mutex::new(stays));
        }
        next
    }
}

#[test]
fn an_implementation_breaking_any_rule_fails_with_a_message() {
    for (rule, message) in [
        (Rule::KeepsNothing, "reused while it is valid"),
        (Rule::OneForAll, "content of its own"),
        (Rule::ForEver, "once it is no longer valid"),
        (Rule::IgnoresTheStart, "before it was valid"),
        (Rule::KeepsErrors, "given and not kept"),
        (Rule::StaysPoisoned, "after a panic"),
        (Rule::MakesTogether, "make the content once"),
        (Rule::NoLimit, "over the limit"),
        (Rule::NoLimit, "no more than the limit"),
        (Rule::CountsAgain, "counted once while it is valid"),
        (Rule::PreparesAgain, "kept for as long as they are valid"),
        (
            Rule::KeepsBrokenMenus,
            "menus must be made by the next call",
        ),
        (Rule::PreparesTogether, "make the menus once"),
        (Rule::KeepsWhatChanged, "with the content of the others"),
        (Rule::StartsEmpty, "with the content of the others"),
        (Rule::SharesWithTheNext, "put into the other afterwards"),
    ] {
        let found = check(&Broken::new(rule)).err().unwrap_or_default();
        assert!(found.contains(message), "{rule:?}: {found}");
    }
}
