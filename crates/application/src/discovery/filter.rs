//! What themes and plugins decide about a sitemap before it is written
//! (specs/038-sitemaps-discovery research R4, R5).

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::SiteConfiguration;
use domain::content::ContentId;
use domain::discovery::{Addition, Answered, Entry, EntryKind, NotAdded};
use domain::extension::{Event, EventName};
use domain::policy::ExtensionId;
use jiff::Timestamp;

use super::entries::{Found, Pass};
use crate::extensions::Unanswered;
use crate::index::{ContentIndex, IndexError};
use crate::visibility::Visitors;

/// The themes and plugins that decide about the sitemap of a site.
pub trait SitemapFilters {
    /// The extensions that handle `event`, one of those of the sitemap, in the order in which they are
    /// asked.
    fn asked(&self, event: EventName) -> Vec<ExtensionId>;

    /// What `extension` answers to `event`, which is about entries that lead to these `items`. It finds the
    /// content that visitors see at `at`.
    ///
    /// # Errors
    ///
    /// [`Unanswered`].
    fn ask(
        &self,
        extension: &ExtensionId,
        event: &Event,
        items: &[Option<ContentId>],
        at: Timestamp,
    ) -> Result<Answered, Unanswered>;

    /// The full address of what visitors find at `address` at `at`, if an extension may add that.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn find(&self, address: &str, at: Timestamp) -> Result<Result<String, NotAdded>, IndexError>;
}

/// What an extension decided.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decided {
    /// How many entries it left out.
    pub left_out: u64,
    /// How many addresses it added.
    pub added: u64,
    /// The addresses that it wanted to add, as it wrote them, and why they are not in the sitemap.
    pub not_added: Vec<(String, NotAdded)>,
}

/// The places in a [`Pass`] of the entries that are left out, from 0, in order.
#[derive(Debug, Default)]
pub struct LeftOut(Vec<u64>);

impl LeftOut {
    /// Whether each entry of a [`Pass`] over the same content is left out, one after the other.
    pub fn of_each(self) -> impl FnMut() -> bool {
        let (mut left, mut places) = (self.0.into_iter().peekable(), 0_u64..);
        move || {
            let place = places.next();
            place.is_some_and(|place| left.next_if_eq(&place).is_some())
        }
    }
}

/// What all extensions decided.
#[derive(Debug, Default)]
pub struct Decisions {
    /// The entries to leave out.
    pub left: LeftOut,
    /// What is added.
    pub added: Vec<Entry>,
    /// What each extension decided.
    pub by: BTreeMap<ExtensionId, Decided>,
    /// The extensions that failed, of which nothing is taken, each with what went wrong.
    pub without: Vec<(ExtensionId, String)>,
}

/// An extension that failed, and what went wrong.
type Failed = (ExtensionId, String);

/// Asks `filters` about the sitemap of `site`, of what visitors see in `index` at `at`. When one fails, all
/// others are asked again without it, so that the sitemap has all of its decisions or none. One for which a
/// question about several entries is too much has not failed yet: it is asked about fewer. `None` as soon as this is not
/// `wanted` any more, which is looked at before each question.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn decide<I: ContentIndex, F: SitemapFilters>(
    (index, site): (&I, &SiteConfiguration),
    filters: &F,
    at: Timestamp,
    wanted: &impl Fn() -> bool,
) -> Result<Option<Decisions>, IndexError> {
    let mut without: Vec<Failed> = Vec::new();
    loop {
        let asked = |event| {
            let mut asked = filters.asked(event);
            asked.retain(|one| !without.iter().any(|(failed, _)| failed == one));
            asked
        };
        let mut deciding = Deciding {
            filters,
            at,
            origin: site.base_address().origin(),
            about_entries: asked(EventName::SitemapEntries),
            waiting: Vec::new(),
            at_once: Answered::ENTRIES,
            position: 0,
            decisions: Decisions::default(),
            failed: None,
            wanted,
        };
        deciding.gather(&asked(EventName::SitemapAdditions))?;
        deciding.filter(Pass::new(Visitors::new(index, at), site))?;
        let Deciding {
            decisions, failed, ..
        } = deciding;
        if !wanted() {
            return Ok(None);
        }
        match failed {
            Some(failed) => without.push(failed),
            None => {
                return Ok(Some(Decisions {
                    without,
                    ..decisions
                }));
            }
        }
    }
}

/// Asking the extensions that have not failed yet.
struct Deciding<'a, F, G> {
    filters: &'a F,
    at: Timestamp,
    origin: String,
    /// Those that are asked about each entry.
    about_entries: Vec<ExtensionId>,
    /// Entries that nobody was asked about yet, each with its place.
    waiting: Vec<(u64, Found)>,
    /// How many entries a question is about.
    at_once: usize,
    /// The place of the next entry.
    position: u64,
    decisions: Decisions,
    /// The first that fails. Nobody is asked any more then.
    failed: Option<Failed>,
    /// Whether what is decided is still of use. Nobody is asked any more if not.
    wanted: &'a G,
}

impl<F: SitemapFilters, G: Fn() -> bool> Deciding<'_, F, G> {
    /// The part of the entries that the next question is about, when one was too much: with 20 it is about 5 then,
    /// and about a single one after that, long before an extension is put in quarantine.
    const FEWER: usize = 4;

    /// Asks `extensions` what to add.
    fn gather(&mut self, extensions: &[ExtensionId]) -> Result<(), IndexError> {
        let mut known = BTreeSet::new();
        for extension in extensions {
            let mut decided = Decided::default();
            for number in (0..).take_while(|_| (self.wanted)()) {
                let event = Event::additions(number);
                let answer = self.filters.ask(extension, &event, &[], self.at);
                let (additions, more) = match answer {
                    Ok(answer) => answer.added(),
                    Err(why) => {
                        self.failed = Some((extension.clone(), why.reason));
                        return Ok(());
                    }
                };
                let more = more && !additions.is_empty();
                for addition in additions {
                    match self.check(&addition, &decided, &mut known)? {
                        Ok(entry) => {
                            decided.added += 1;
                            self.decisions.added.push(entry);
                        }
                        Err(reason) => decided.not_added.push((addition.address, reason)),
                    }
                }
                let given = decided.added + decided.not_added.len() as u64;
                if !more || given >= Answered::ALL_ADDRESSES as u64 {
                    break;
                }
            }
            self.decisions.by.insert(extension.clone(), decided);
        }
        Ok(())
    }

    /// The entry of `addition` of an extension that has `decided` so far, if the sitemap can have it beside
    /// the `known` addresses that were added.
    fn check(
        &self,
        addition: &Addition,
        decided: &Decided,
        known: &mut BTreeSet<String>,
    ) -> Result<Result<Entry, NotAdded>, IndexError> {
        let given = decided.added + decided.not_added.len() as u64;
        if given >= Answered::ALL_ADDRESSES as u64 {
            return Ok(Err(NotAdded::TooMany));
        }
        let found = self.filters.find(&addition.address, self.at)?;
        Ok(found.and_then(|address| {
            let entry = Entry::new(EntryKind::Added, address.clone(), addition.changed);
            let entry = entry.map_err(|_| NotAdded::TooLong)?;
            let new = known.insert(address);
            new.then_some(entry).ok_or(NotAdded::Twice)
        }))
    }

    /// Asks about every entry of `pass`, and about what was added.
    fn filter<I: ContentIndex>(&mut self, mut pass: Pass<'_, I>) -> Result<(), IndexError> {
        if self.about_entries.is_empty() {
            return Ok(());
        }
        pass.run(&mut |_, found| {
            self.add(found);
            Ok(())
        })?;
        let first = self.position;
        for entry in self.decisions.added.clone() {
            self.add(Found { entry, item: None });
        }
        self.ask_waiting();
        // What was added has a place after everything else.
        let start = self
            .decisions
            .left
            .0
            .partition_point(|place| *place < first);
        let left: BTreeSet<_> = self.decisions.left.0.drain(start..).collect();
        let added = std::mem::take(&mut self.decisions.added).into_iter();
        let added = (first..).zip(added);
        let kept = added.filter(|(place, _)| !left.contains(place));
        self.decisions.added = kept.map(|(_, entry)| entry).collect();
        Ok(())
    }

    /// Asks about `found` together with those that wait, once there are enough.
    fn add(&mut self, found: Found) {
        self.waiting.push((self.position, found));
        self.position += 1;
        if self.waiting.len() >= Answered::ENTRIES {
            self.ask_waiting();
        }
    }

    /// Asks each extension about those that wait, but for what the one before it left out.
    fn ask_waiting(&mut self) {
        let mut waiting = std::mem::take(&mut self.waiting);
        // Those of these entries are after all others.
        let mut all = BTreeSet::new();
        for extension in self.about_entries.clone() {
            let mut left = BTreeSet::new();
            let mut rest = waiting.as_slice();
            while !rest.is_empty() && self.failed.is_none() && (self.wanted)() {
                let entries = rest.iter().take(self.at_once);
                let entries = entries.map(|(_, found)| &found.entry);
                let (event, count) = Event::entries(entries, &self.origin);
                let (group, others) = rest.split_at(count);
                let items: Vec<_> = group.iter().map(|(_, found)| found.item.clone()).collect();
                let numbers = match self.filters.ask(&extension, &event, &items, self.at) {
                    Ok(answer) => answer.left_out(),
                    // How many come together is not its choice, so it is asked about fewer from now on.
                    Err(why) if why.too_much && count > 1 => {
                        self.at_once = (count / Self::FEWER).max(1);
                        continue;
                    }
                    Err(why) => {
                        self.failed = Some((extension.clone(), why.reason));
                        break;
                    }
                };
                rest = others;
                let numbers = numbers
                    .into_iter()
                    .filter_map(|n| group.get(usize::from(n)));
                // Whatever anyone says, a site has a front page.
                let there = numbers.filter(|(_, found)| *found.entry.kind() != EntryKind::Front);
                left.extend(there.map(|(place, _)| *place));
            }
            waiting.retain(|(place, _)| !left.contains(place));
            let decided = self.decisions.by.entry(extension).or_default();
            decided.left_out += left.len() as u64;
            all.extend(left);
        }
        self.decisions.left.0.extend(all);
    }
}
