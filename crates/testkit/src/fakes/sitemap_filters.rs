//! The fake of the extensions that decide about a sitemap.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use application::discovery::SitemapFilters;
use application::extensions::Unanswered;
use application::index::IndexError;
use domain::content::ContentId;
use domain::discovery::{Addition, Answered, NotAdded};
use domain::extension::{Event, EventName};
use domain::policy::ExtensionId;
use jiff::Timestamp;
use serde_json::Value;

/// What a made-up extension decides.
#[derive(Clone, Debug, Default)]
pub struct FakeFilter {
    /// The addresses that it leaves out; `*` is every one.
    leaves_out: Option<Vec<String>>,
    /// Its answers to the question what to add, each with whether there are more.
    adds: Vec<(Vec<Addition>, bool)>,
    /// The calls that it answers before it fails.
    answers: Option<usize>,
    /// The entries of a question that are not too much for it.
    most: Option<usize>,
}

impl FakeFilter {
    /// The same, which is asked about entries and leaves out those at `addresses`; `*` is every one.
    #[must_use]
    pub fn leaving_out(mut self, addresses: &[&str]) -> Self {
        let addresses = addresses.iter().map(|one| (*one).to_owned());
        self.leaves_out = Some(addresses.collect());
        self
    }

    /// The same, which is asked what to add, answers with `addresses` next, and then says whether it has
    /// `more`.
    #[must_use]
    pub fn adding(mut self, addresses: &[&str], more: bool) -> Self {
        let additions = addresses.iter().map(|address| Addition {
            address: (*address).to_owned(),
            changed: None,
        });
        self.adds.push((additions.collect(), more));
        self
    }

    /// The same, which fails after it has answered `answers` calls.
    #[must_use]
    pub const fn failing_after(mut self, answers: usize) -> Self {
        self.answers = Some(answers);
        self
    }

    /// The same, for which a question about more than `most` entries is too much.
    #[must_use]
    pub const fn at_most(mut self, most: usize) -> Self {
        self.most = Some(most);
        self
    }
}

/// Whom an extension that decides about a sitemap is, what it was asked, and the items that it was about.
pub type SitemapQuestion = (ExtensionId, Event, Vec<Option<ContentId>>);

/// Extensions of which it is told what they decide. Visitors find something at every address that one of
/// them adds, unless it is told otherwise.
#[derive(Debug, Default)]
pub struct FakeFilters {
    filters: Vec<(ExtensionId, FakeFilter)>,
    refused: BTreeMap<String, NotAdded>,
    unreadable: bool,
    // Interior mutability: the trait works through `&self`, and tests inspect the questions afterwards.
    asked: Mutex<Vec<SitemapQuestion>>,
}

impl FakeFilters {
    /// The same, with the extension `id`, which decides as `filter` says. They are asked in this order.
    ///
    /// An `id` that is none is left out.
    #[must_use]
    pub fn with(mut self, id: &str, filter: FakeFilter) -> Self {
        let id = ExtensionId::parse(id).ok();
        self.filters.extend(id.map(|id| (id, filter)));
        self
    }

    /// The same, where `address` may not be added, for `reason`.
    #[must_use]
    pub fn refusing(mut self, address: &str, reason: NotAdded) -> Self {
        self.refused.insert(address.to_owned(), reason);
        self
    }

    /// The same, where nobody can say what is at an address, as the index cannot be read.
    #[must_use]
    pub const fn unreadable(mut self) -> Self {
        self.unreadable = true;
        self
    }

    /// What was asked so far: whom, what, and the items that it was about.
    #[must_use]
    pub fn questions(&self) -> Vec<SitemapQuestion> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The addresses of the entries that `id` was asked about, in order.
    #[must_use]
    pub fn entries_asked(&self, id: &str) -> Vec<String> {
        let asked = self.questions().into_iter();
        let asked = asked.filter(|(whom, event, _)| {
            whom.to_string() == id && event.name() == EventName::SitemapEntries
        });
        asked
            .flat_map(|(_, event, _)| addresses_of(&event))
            .collect()
    }

    fn filter(&self, extension: &ExtensionId) -> FakeFilter {
        let mut filters = self.filters.iter();
        let found = filters.find(|(id, _)| id == extension);
        found.map_or_default(|(_, filter)| filter.clone())
    }
}

/// The addresses of the entries that `event` is about.
fn addresses_of(event: &Event) -> Vec<String> {
    let data: Value = serde_json::from_str(event.data()).unwrap_or_default();
    let entries = data.get("entries").and_then(Value::as_array);
    let addresses = entries
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("address").and_then(Value::as_str));
    addresses.map(str::to_owned).collect()
}

impl SitemapFilters for FakeFilters {
    fn asked(&self, event: EventName) -> Vec<ExtensionId> {
        let handles = |filter: &FakeFilter| match event {
            EventName::SitemapEntries => filter.leaves_out.is_some(),
            _ => !filter.adds.is_empty(),
        };
        let filters = self.filters.iter().filter(|(_, filter)| handles(filter));
        filters.map(|(id, _)| id.clone()).collect()
    }

    fn ask(
        &self,
        extension: &ExtensionId,
        event: &Event,
        items: &[Option<ContentId>],
        _: Timestamp,
    ) -> Result<Answered, Unanswered> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let filter = self.filter(extension);
        let before = asked.iter().filter(|(id, ..)| id == extension).count();
        asked.push((extension.clone(), event.clone(), items.to_vec()));
        if filter.answers.is_some_and(|answers| before >= answers) {
            return Err("it was told to fail".to_owned().into());
        }
        if filter.most.is_some_and(|most| items.len() > most) {
            return Err(Unanswered {
                reason: "it was asked too much".to_owned(),
                too_much: true,
            });
        }
        if event.name() == EventName::SitemapEntries {
            let wanted = filter.leaves_out.unwrap_or_default();
            let leaves = |address: &String| wanted.iter().any(|one| one == "*" || one == address);
            let addresses = addresses_of(event);
            let numbers = (0..).zip(&addresses).filter(|(_, address)| leaves(address));
            return Ok(Answered::LeaveOut(numbers.map(|(n, _)| n).collect()));
        }
        let number: Value = serde_json::from_str(event.data()).unwrap_or_default();
        let number = number
            .get("number")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        let answer = number.and_then(|number| filter.adds.get(number)).cloned();
        let (addresses, more) = answer.unwrap_or_default();
        Ok(Answered::Add { addresses, more })
    }

    fn find(&self, address: &str, _: Timestamp) -> Result<Result<String, NotAdded>, IndexError> {
        if self.unreadable {
            return Err(IndexError::Damaged {
                reason: "it was told so".to_owned(),
            });
        }
        let refused = self.refused.get(address).copied();
        Ok(refused.map_or_else(|| Ok(format!("https://example.com{address}")), Err))
    }
}
