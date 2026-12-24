//! A host for native unit tests of handlers.

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde::Deserialize;

use crate::plugin_event::{Values, judge};
use crate::theme::{Found, Item, Listing, Request, Site};
use crate::{EmitError, Event, Host, Level, PluginEvent, Proposal, ProposeError};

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
    /// The items by address, and by kind; `None` when the site does not grant `read-content`.
    at: BTreeMap<String, Item>,
    kinds: BTreeMap<String, Vec<Item>>,
    refusing: Option<i32>,
    /// What it says to every proposal, if it takes none.
    unproposed: Option<ProposeError>,
    /// The proposals that it took.
    proposals: RefCell<Vec<Proposal>>,
    /// What it says to every event that is emitted, if it takes none.
    unsent: Option<EmitError>,
    /// The events that it took.
    emitted: RefCell<Vec<(String, Values)>>,
    /// What the last lookup gave.
    lookup: RefCell<Vec<u8>>,
    /// The answers that were given.
    answers: RefCell<Vec<Vec<u8>>>,
    // Interior mutability: a handler writes through `&self`, as it does to the real host.
    lines: RefCell<Vec<(Level, String)>>,
}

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

    /// The same host, where a lookup finds `item` at `address`.
    #[must_use]
    pub fn with_item(mut self, address: &str, item: Item) -> Self {
        self.at.insert(address.to_owned(), item);
        self
    }

    /// The same host, where a lookup of items of `kind` finds `items`. It gives the page that is asked
    /// for, 10 items when no number is, and heeds neither terms, authors, dates, fields, nor an order.
    #[must_use]
    pub fn with_items(mut self, kind: &str, items: Vec<Item>) -> Self {
        self.kinds.insert(kind.to_owned(), items);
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
}

/// What the recorder heeds of a lookup.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Asked {
    item: Option<String>,
    items: String,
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

    fn find(&self, lookup: &[u8]) -> i32 {
        if let Some(refused) = self.refusing {
            return refused;
        }
        let asked: Asked = serde_json::from_slice(lookup).unwrap_or_default();
        let found = asked.item.as_ref().map_or_else(
            || {
                let items = self.kinds.get(&asked.items);
                let listing = items.map(|items| Self::listing(items, &asked));
                serde_json::to_vec(&listing)
            },
            |address| serde_json::to_vec(&self.at.get(address)),
        );
        let mut last = self.lookup.borrow_mut();
        *last = found.unwrap_or_default();
        i32::try_from(last.len()).unwrap_or(i32::MAX)
    }

    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        copy(Some(&self.lookup.borrow()), into)
    }
}
