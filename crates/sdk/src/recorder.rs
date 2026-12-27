//! A host for native unit tests of handlers.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

use serde::Deserialize;
use serde_json::Value;

use crate::plugin_event::{Values, judge};
use crate::service::RecordedCall;
use crate::theme::{Around, Found, Item, Listing, ListingLink, MenuEntry, Request, Site};
use crate::{
    CallFailure, CallRefusal, EmitError, Event, Host, Level, Listed, Outcome, PluginEvent,
    Proposal, ProposeError, Service, ServiceAnswer, Setting, SettingError, SettingKey,
    SettingValue as _,
};

/// A [`Host`] and a [`Site`] for native unit tests: it records the lines that a handler writes, and
/// gives the event, the request, and the content that it was set up with.
///
/// It keeps proposals as they were made, those of scripts too. Of the events that a plugin emits it
/// refuses those that are too many or too large, as a server does.
///
/// It decides nothing as a server does: it neither checks phases and proposals, nor cuts lines,
/// nor counts work. To run a plugin as a server would, use `whisper extension test` or the crate
/// `whispercms-test`.
///
/// ```
/// use whispercms::{Host, Level, LogError, Recorder, SystemStarted};
///
/// let host = Recorder::new().over_limit_after(1);
/// assert_eq!(host.info("one"), Ok(()));
/// assert_eq!(host.info("two"), Err(LogError::OverLimit));
/// assert_eq!(host.lines(), [(Level::Info, "one".to_owned())]);
///
/// let started = SystemStarted { commit: "abc".to_owned(), ..SystemStarted::default() };
/// let host = Recorder::new().with_event(&started);
/// assert_eq!(host.event::<SystemStarted>(), Ok(started));
/// ```
#[derive(Debug, Default)]
pub struct Recorder {
    denying: bool,
    limit: Option<usize>,
    event: Option<Vec<u8>>,
    request: Option<Vec<u8>>,
    found: Option<Vec<u8>>,
    assets: BTreeMap<String, String>,
    /// The item that the page shows.
    shown: Option<Item>,
    /// The items by address, and by kind; `None` when the site does not grant `read-content`.
    at: BTreeMap<String, Item>,
    kinds: BTreeMap<String, Vec<Item>>,
    /// The items around others, by the address of these, and those below others, by theirs.
    around: BTreeMap<String, Around>,
    below: BTreeMap<String, Vec<Item>>,
    listings: Vec<ListingLink>,
    /// What the locations of the theme have, by name.
    menus: BTreeMap<String, Vec<MenuEntry>>,
    refusing: Option<i32>,
    /// What it says to lookups by words, if it refuses them.
    unsearched: Option<i32>,
    /// What it says to every proposal, if it takes none.
    unproposed: Option<ProposeError>,
    /// The proposals that it took.
    proposals: RefCell<Vec<Proposal>>,
    /// What it says to every event that is emitted, if it takes none.
    unsent: Option<EmitError>,
    /// The events that it took.
    emitted: RefCell<Vec<(String, Values)>>,
    /// What it says to every call of a service, if it takes none.
    uncalled: Option<CallRefusal>,
    /// The answers of each service to the calls that are waited for.
    answering: RefCell<BTreeMap<&'static str, Answers>>,
    /// The calls that it took.
    calls: RefCell<Vec<RecordedCall>>,
    /// The settings that have a value here, as JSON, by name.
    settings: BTreeMap<&'static str, Value>,
    /// Whether the site does not grant `read-settings`.
    unset: bool,
    /// What came of the last call that was waited for, and its content.
    outcome: RefCell<Option<(Vec<u8>, Vec<u8>)>>,
    /// What the last lookup gave.
    lookup: RefCell<Vec<u8>>,
    /// The answers that were given.
    answers: RefCell<Vec<Vec<u8>>>,
    // Interior mutability: a handler writes through `&self`, as it does to the real host.
    lines: RefCell<Vec<(Level, String)>>,
}

/// What a service answers, in order.
type Answers = VecDeque<Result<ServiceAnswer, CallFailure>>;

impl Recorder {
    /// A host that grants `log`, takes every line, and has no event to read.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The same host, as on a site that does not grant `log`.
    #[must_use]
    pub fn denying_log(mut self) -> Self {
        self.denying = true;
        self
    }

    /// The same host, which takes `lines` lines and leaves out the rest.
    #[must_use]
    pub fn over_limit_after(mut self, lines: usize) -> Self {
        self.limit = Some(lines);
        self
    }

    /// The same host, which gives `event` when it is read.
    #[must_use]
    pub fn with_event(mut self, event: &impl Event) -> Self {
        self.event = Some(event.to_json());
        self
    }

    /// The same host, which is asked to answer `request`.
    #[must_use]
    pub fn with_request(mut self, request: &Request) -> Self {
        self.request = serde_json::to_vec(request).ok();
        self
    }

    /// The same host, which has `found` at the address.
    #[must_use]
    pub fn with_found(mut self, found: &Found) -> Self {
        self.found = Some(found.to_json());
        self
    }

    /// The same host, while a page is made that shows `item`. It is given as it is here, with a text or a body or
    /// without, whatever is asked for, and so are all others.
    #[must_use]
    pub fn with_shown(mut self, item: Item) -> Self {
        self.shown = Some(item);
        self
    }

    /// The same host, where a lookup finds `item` at `address`.
    #[must_use]
    pub fn with_item(mut self, address: &str, item: Item) -> Self {
        self.at.insert(address.to_owned(), item);
        self
    }

    /// The same host, where a lookup of items of `kind` finds `items`. It gives the page that is asked
    /// for, 10 items when no number is, and heeds neither words, terms, authors, dates, fields, nor an
    /// order. A lookup of [every kind](crate::theme::Items::all) finds all items that it was given.
    #[must_use]
    pub fn with_items(mut self, kind: &str, items: Vec<Item>) -> Self {
        self.kinds.insert(kind.to_owned(), items);
        self
    }

    /// The same host, where `around` is around the item at `address`.
    #[must_use]
    pub fn with_around(mut self, address: &str, around: Around) -> Self {
        self.around.insert(address.to_owned(), around);
        self
    }

    /// The same host, where `items` are directly below the item at `address`, or at the top for `/`. A
    /// lookup of the items below any other finds none.
    #[must_use]
    pub fn with_below(mut self, address: &str, items: Vec<Item>) -> Self {
        self.below.insert(address.to_owned(), items);
        self
    }

    /// The same host, of a site with these listings.
    #[must_use]
    pub fn with_listings(mut self, listings: Vec<ListingLink>) -> Self {
        self.listings = listings;
        self
    }

    /// The same host, whose theme has the location `name` with these entries.
    #[must_use]
    pub fn with_menu(mut self, name: &str, entries: Vec<MenuEntry>) -> Self {
        self.menus.insert(name.to_owned(), entries);
        self
    }

    /// The same host, where the theme's file `path` below `assets/` has `address`.
    #[must_use]
    pub fn with_asset(mut self, path: &str, address: &str) -> Self {
        self.assets.insert(path.to_owned(), address.to_owned());
        self
    }

    /// The same host, as on a site that does not grant `read-content`.
    #[must_use]
    pub fn denying_content(mut self) -> Self {
        self.refusing = Some(-2);
        self
    }

    /// The same host, for a handler that has looked up as much as it may.
    #[must_use]
    pub fn over_lookups(mut self) -> Self {
        self.refusing = Some(-3);
        self
    }

    /// The same host, as on a site without a search: a lookup by words is refused.
    #[must_use]
    pub fn without_search(mut self) -> Self {
        self.unsearched = Some(-4);
        self
    }

    /// The same host, while too many others are searching: a lookup by words is refused.
    #[must_use]
    pub fn with_busy_search(mut self) -> Self {
        self.unsearched = Some(-5);
        self
    }

    /// The same host, which takes no proposal, and says `error` to each.
    ///
    /// ```
    /// use whispercms::{Host, ProposeError, Recorder, Status};
    ///
    /// let host = Recorder::new().refusing_proposals(ProposeError::Denied);
    /// assert_eq!(host.propose(Status::GONE), Err(ProposeError::Denied));
    /// assert_eq!(host.proposals(), []);
    /// ```
    #[must_use]
    pub fn refusing_proposals(mut self, error: ProposeError) -> Self {
        self.unproposed = Some(error);
        self
    }

    /// The proposals that were taken, in order.
    ///
    /// ```
    /// use whispercms::{Host, Recorder, Redirect};
    ///
    /// let host = Recorder::new();
    /// host.propose(Redirect::to("/new/")).unwrap();
    /// assert_eq!(host.proposals(), [Redirect::to("/new/").into()]);
    /// ```
    #[must_use]
    pub fn proposals(&self) -> Vec<Proposal> {
        self.proposals.borrow().clone()
    }

    /// The same host, which takes no event of the plugin, and says `error` to each.
    #[must_use]
    pub fn refusing_events(mut self, error: EmitError) -> Self {
        self.unsent = Some(error);
        self
    }

    /// The events of the type `E` that were emitted, in order.
    #[must_use]
    pub fn emitted<E: PluginEvent>(&self) -> Vec<E> {
        let all = self.emitted.borrow();
        let of = all.iter().filter(|(name, _)| name == E::NAME);
        of.filter_map(|(_, values)| E::from_values(values).ok())
            .collect()
    }

    /// The same host, where `service` answers with `answer` when a handler waits for it, or fails. More of
    /// them are given in order; after the last one, and without any, nobody answers at the service:
    /// [`CallFailure::NoConnection`]. What comes of a call that is not waited for is given to its handler
    /// by the test, as an [`Outcome`].
    #[must_use]
    pub fn with_answer<S: Service>(
        self,
        _: &S,
        answer: Result<ServiceAnswer, CallFailure>,
    ) -> Self {
        let mut answering = self.answering.borrow_mut();
        answering.entry(S::HOST).or_default().push_back(answer);
        drop(answering);
        self
    }

    /// The same host, where the site gives `setting` this `value`. Every other setting has its default, as it
    /// is declared. Rules are not checked.
    ///
    /// ```
    /// use whispercms::{Host, Recorder, SettingError};
    ///
    /// whispercms::setting! { pub Days = "days": integer { min: 1, default: 14 } }
    /// whispercms::plugin! { settings: [Days] }
    ///
    /// assert_eq!(Recorder::new().setting(&Days), Ok(14));
    /// assert_eq!(Recorder::new().with_setting(&Days, 30).setting(&Days), Ok(30));
    /// let host = Recorder::new().denying_settings();
    /// assert_eq!(host.setting(&Days), Err(SettingError::Denied));
    /// ```
    #[must_use]
    pub fn with_setting<K: SettingKey>(
        mut self,
        _: &K,
        value: impl Into<<K::Setting as Setting>::Value>,
    ) -> Self {
        self.set(K::Setting::NAME, value.into().write());
        self
    }

    /// Gives the setting `name` the value `value`, or none.
    fn set(&mut self, name: &'static str, value: Option<Value>) {
        match value {
            Some(value) => self.settings.insert(name, value),
            None => self.settings.remove(name),
        };
    }

    /// The same host, as on a site that does not grant `read-settings`.
    #[must_use]
    pub fn denying_settings(mut self) -> Self {
        self.unset = true;
        self
    }

    /// The same host, which takes no call of a service, and says `refusal` to each.
    #[must_use]
    pub fn refusing_calls(mut self, refusal: CallRefusal) -> Self {
        self.uncalled = Some(refusal);
        self
    }

    /// The calls of services that were taken, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<RecordedCall> {
        self.calls.borrow().clone()
    }

    /// Takes a call, or says why not.
    fn take(&self, head: &[u8], message: &[u8], waited: bool) -> Result<RecordedCall, CallRefusal> {
        let call = RecordedCall::read(head, message, waited).ok_or(CallRefusal::Malformed);
        let call = self.uncalled.map_or(call, Err)?;
        self.calls.borrow_mut().push(call.clone());
        Ok(call)
    }

    /// The answers that the host was given, in order, as JSON. Calling a handler gives its answer to
    /// the test, not to the host.
    #[doc(hidden)]
    #[must_use]
    pub fn answers(&self) -> Vec<Vec<u8>> {
        self.answers.borrow().clone()
    }

    /// The page of `items` that `asked` asks for.
    fn listing(items: &[Item], asked: &Asked) -> Listing {
        let size = usize::from(asked.per_page.unwrap_or(10).max(1));
        let page = asked.page.unwrap_or(1).max(1);
        let pages = items.chunks(size);
        let at = usize::try_from(page - 1).unwrap_or(usize::MAX);
        let shown = pages.clone().nth(at).unwrap_or_default();
        Listing {
            items: shown.to_vec(),
            page,
            pages: u64::try_from(pages.len()).unwrap_or(u64::MAX),
            total: u64::try_from(items.len()).unwrap_or(u64::MAX),
            ..Listing::default()
        }
    }

    /// The lines that were written, in order.
    #[must_use]
    pub fn lines(&self) -> Vec<(Level, String)> {
        self.lines.borrow().clone()
    }
}

impl Host for Recorder {
    fn write(&self, level: Level, text: &str) -> i32 {
        let mut lines = self.lines.borrow_mut();
        if self.denying {
            1
        } else if self.limit.is_some_and(|limit| lines.len() >= limit) {
            2
        } else {
            lines.push((level, text.to_owned()));
            0
        }
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        copy(self.event.as_deref(), into)
    }

    fn write_proposal(&self, proposal: &[u8]) -> i32 {
        if let Some(error) = self.unproposed {
            return error.number();
        }
        self.proposals.borrow_mut().extend(Proposal::read(proposal));
        0
    }

    fn write_script(&self, proposal: &[u8]) -> i32 {
        self.write_proposal(proposal)
    }

    fn write_event(&self, event: &[u8]) -> i32 {
        let mut emitted = self.emitted.borrow_mut();
        let judged = self.unsent.map_or_else(
            || judge(event, emitted.len()).map_err(EmitError::Refused),
            Err,
        );
        judged.map_or_else(EmitError::number, |event| {
            emitted.push(event);
            0
        })
    }

    fn write_call(&self, head: &[u8], message: &[u8]) -> i32 {
        let taken = self.take(head, message, false);
        taken.map_or_else(CallRefusal::number, |_| 0)
    }

    fn write_wait(&self, head: &[u8], message: &[u8]) -> i32 {
        self.take(head, message, true)
            .map_or_else(CallRefusal::number, |call| {
                let mut answering = self.answering.borrow_mut();
                let answers = answering.get_mut(call.service.as_str());
                let answer = answers.and_then(VecDeque::pop_front);
                let answer = answer.unwrap_or(Err(CallFailure::NoConnection));
                *self.outcome.borrow_mut() = Some(Outcome::told(&call, answer));
                0
            })
    }

    fn read_outcome(&self, into: &mut [u8]) -> i32 {
        let outcome = self.outcome.borrow();
        copy(outcome.as_ref().map(|(told, _)| told.as_slice()), into)
    }

    fn read_setting(&self, name: &str, into: &mut [u8]) -> i32 {
        if self.unset {
            return -2;
        }
        let value = self.settings.get(name).map(Value::to_string);
        value.map_or(-3, |value| copy(Some(value.as_bytes()), into))
    }

    fn setting<K: SettingKey>(&self, _: &K) -> Result<<K::Setting as Setting>::Value, SettingError>
    where
        K::Setting: Listed,
    {
        if self.unset || self.settings.contains_key(K::Setting::NAME) {
            crate::setting::read::<K::Setting>(|name, into| self.read_setting(name, into))
        } else {
            crate::setting::unset::<K::Setting>()
        }
    }

    fn read_content(&self, into: &mut [u8]) -> i32 {
        let outcome = self.outcome.borrow();
        copy(
            outcome.as_ref().map(|(_, content)| content.as_slice()),
            into,
        )
    }

    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        if let Some(refused) = self.refusing {
            return refused;
        }
        let asked: Asked = serde_json::from_slice(lookup).unwrap_or_default();
        if let Some(refused) = self.unsearched.filter(|_| asked.words.is_some()) {
            return refused;
        }
        let found = if asked.shown.is_some() {
            serde_json::to_vec(&self.shown)
        } else if let Some(address) = &asked.item {
            serde_json::to_vec(&self.at.get(address))
        } else if let Some(address) = &asked.around {
            serde_json::to_vec(&self.around.get(address))
        } else if let Some(name) = &asked.menu {
            serde_json::to_vec(&self.menus.get(name))
        } else if asked.listings {
            serde_json::to_vec(&self.listings)
        } else {
            let items = match (&asked.below, &asked.items) {
                (Some(address), _) => self.below.get(address).cloned(),
                (None, Some(kind)) => self.kinds.get(kind).cloned(),
                (None, None) => Some(self.kinds.values().flatten().cloned().collect()),
            };
            serde_json::to_vec(&items.map(|items| Self::listing(&items, &asked)))
        };
        let mut last = self.lookup.borrow_mut();
        *last = found.unwrap_or_default();
        i32::try_from(last.len()).unwrap_or(i32::MAX)
    }

    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        copy(Some(&self.lookup.borrow()), into)
    }

    fn write_sitemap(&self, answer: &[u8]) -> i32 {
        self.answers.borrow_mut().push(answer.to_vec());
        0
    }
}

/// What the recorder heeds of a lookup.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Asked {
    shown: Option<Value>,
    item: Option<String>,
    items: Option<String>,
    around: Option<String>,
    listings: bool,
    menu: Option<String>,
    below: Option<String>,
    words: Option<String>,
    page: Option<u32>,
    per_page: Option<u8>,
}

/// Copies `data` into `into`, if it fits, and gives its length; `-1` when there is none.
fn copy(data: Option<&[u8]>, into: &mut [u8]) -> i32 {
    data.map_or(-1, |data| {
        if let Some(room) = into.get_mut(..data.len()) {
            room.copy_from_slice(data);
        }
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    })
}

impl Site for Recorder {
    fn read_request(&self, into: &mut [u8]) -> i32 {
        copy(self.request.as_deref(), into)
    }

    fn read_found(&self, into: &mut [u8]) -> i32 {
        copy(self.found.as_deref(), into)
    }

    fn read_asset(&self, name: &str, into: &mut [u8]) -> i32 {
        let address = self.assets.get(name);
        address.map_or(-3, |address| copy(Some(address.as_bytes()), into))
    }

    fn answer(&self, answer: &[u8]) -> i32 {
        self.answers.borrow_mut().push(answer.to_vec());
        0
    }
}
