//! The commands of host interface 0.3.15 and their results (docs/guide/extensions.md, *Functions*).

use std::fmt;

use crate::plugin_event::message;
use crate::site::Content;
use crate::{
    Awaited, CallFailure, CallRefusal, EmitError, Emits, Event, Insert, Listed, Outcome, Proposal,
    Propose, ProposeError, Script, Service, ServiceAnswer, ServiceRequest, Setting, SettingError,
    SettingKey, WaitError,
};

/// How much a line of the log matters.
///
/// ```
/// use whispercms::Level;
///
/// assert_eq!(Level::Warning.code(), 2);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// For the plugin's developers.
    Debug,
    /// What happens.
    Info,
    /// What should be looked at.
    Warning,
    /// What went wrong.
    Error,
}

impl Level {
    /// The number that `whispercms:log.write` takes for it.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Self::Debug => 0,
            Self::Info => 1,
            Self::Warning => 2,
            Self::Error => 3,
        }
    }
}

/// Why a line was not written.
///
/// ```
/// use whispercms::LogError;
///
/// assert_eq!(LogError::Denied.to_string(), "the site does not grant `log`");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogError {
    /// The site does not grant the capability `log`.
    Denied,
    /// The invocation wrote as many lines as it may.
    OverLimit,
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Denied => "the site does not grant `log`",
            Self::OverLimit => "the invocation wrote as many lines as it may",
        })
    }
}

impl std::error::Error for LogError {}

/// Why the event was not read.
///
/// ```
/// use whispercms::ReadError;
///
/// let error = ReadError::Malformed { reason: "path is missing".to_owned() };
/// assert_eq!(error.to_string(), "the event's data is malformed: path is missing");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReadError {
    /// There is no event to read where it was asked, as in `start`.
    OutOfPhase,
    /// The data is not what this version of the SDK knows.
    Malformed {
        /// Which value, and what is wrong with it, such as `path is missing`.
        reason: String,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfPhase => f.write_str("there is no event to read here"),
            Self::Malformed { reason } => write!(f, "the event's data is malformed: {reason}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// What a plugin can ask of the host. A handler is given one, and in a native test it is a
/// [`Recorder`](crate::Recorder).
///
/// ```
/// use whispercms::{Host, Level, LogError};
///
/// /// Takes every line, and has no event.
/// struct Quiet;
///
/// impl Host for Quiet {
///     fn write(&self, _: Level, _: &str) -> i32 {
///         0
///     }
///     fn read(&self, _: &mut [u8]) -> i32 {
///         -1
///     }
/// }
///
/// assert_eq!(Quiet.info("hello"), Ok(()));
/// assert_eq!(Quiet.event::<whispercms::SystemStarted>(), Err(whispercms::ReadError::OutOfPhase));
/// ```
pub trait Host {
    /// `whispercms:log.write`: writes `text` at `level`, and returns `0` when the line was taken
    /// (one over 1,000 bytes is cut), `1` when the site does not grant `log`, and `2` when the
    /// invocation wrote as many lines as it may.
    fn write(&self, level: Level, text: &str) -> i32;

    /// `whispercms:events.read`: copies the data of the event being handled into `into`, if it is
    /// large enough, and returns its length either way; `-1` when there is no event to read.
    fn read(&self, into: &mut [u8]) -> i32;

    /// `whispercms:response.propose`: proposes what the JSON `proposal` says, and returns `0` when it
    /// was taken, `-1` where nothing can be proposed, `-2` when the site does not grant
    /// `propose-responses`, and otherwise the number of a [`Refusal`](crate::Refusal). A host that does
    /// not have the function grants nothing.
    fn write_proposal(&self, proposal: &[u8]) -> i32 {
        let _ = proposal;
        -2
    }

    /// `whispercms:script.propose`: does so with a script, which also needs `add-scripts`.
    fn write_script(&self, proposal: &[u8]) -> i32 {
        let _ = proposal;
        -2
    }

    /// Proposes `what` for the answer to the visitor: a [`Status`](crate::Status), a
    /// [`Redirect`](crate::Redirect), a [`Header`](crate::Header), or an [`Insert`]. The theme accepts
    /// it or not, which the plugin is not told.
    ///
    /// ```
    /// use whispercms::{Header, Host, Insert, Meta, Recorder};
    ///
    /// let host = Recorder::new();
    /// let _ = host.propose(Header::new("x-robots-tag", "noindex"));
    /// let _ = host.propose(Insert::head_end(Meta::name("description", "Boats")));
    /// assert_eq!(host.proposals().len(), 2);
    /// ```
    ///
    /// # Errors
    ///
    /// [`ProposeError`], when the host did not take it.
    fn propose(&self, what: impl Propose) -> Result<(), ProposeError> {
        let proposal: Proposal = what.into();
        ProposeError::result(self.write_proposal(proposal.to_string().as_bytes()))
    }

    /// Proposes to add a script to the page.
    ///
    /// # Errors
    ///
    /// As [`Host::propose`].
    fn add_script(&self, script: Insert<Script>) -> Result<(), ProposeError> {
        let proposal: Proposal = script.into();
        ProposeError::result(self.write_script(proposal.to_string().as_bytes()))
    }

    /// `whispercms:plugin-events.emit`: sends what the JSON `event` says to the plugins that listen to
    /// it, and returns `0` when it was taken, `-1` where nothing can be emitted, `-2` when the site does not
    /// grant `emit-events`, and otherwise the number of an [`EmitRefusal`](crate::EmitRefusal). A host
    /// that does not have the function grants nothing.
    fn write_event(&self, event: &[u8]) -> i32 {
        let _ = event;
        -2
    }

    /// `whispercms:endpoint.request`: copies the data of the request to an endpoint into `into`, if it is
    /// large enough, and returns its length either way; `-1` when none is answered.
    fn read_endpoint(&self, into: &mut [u8]) -> i32 {
        let _ = into;
        -1
    }

    /// `whispercms:endpoint.message`: does so with the message that came with it.
    fn read_message(&self, into: &mut [u8]) -> i32 {
        let _ = into;
        -1
    }

    /// `whispercms:endpoint.answer`: answers with the JSON `head` and the `content`, and returns `0` when
    /// it was taken, `-1` where nothing is answered, and `-2` when the site does not grant
    /// `serve-endpoints`. The last answer counts.
    fn write_answer(&self, head: &[u8], content: &[u8]) -> i32 {
        let _ = (head, content);
        -2
    }

    /// `whispercms:services.call`: hands over the call that the JSON `head` and the `message` say, and
    /// returns `0` when it was taken, and otherwise the number of a [`CallRefusal`]. A host that does not
    /// have the function grants nothing.
    fn write_call(&self, head: &[u8], message: &[u8]) -> i32 {
        let _ = (head, message);
        -2
    }

    /// `whispercms:services-wait.wait`: does so, and returns when the call has ended.
    fn write_wait(&self, head: &[u8], message: &[u8]) -> i32 {
        let _ = (head, message);
        -2
    }

    /// `whispercms:services.outcome`: copies the data of the outcome that is handled, or of the last call
    /// that was waited for, into `into`, if it is large enough, and returns its length either way.
    fn read_outcome(&self, into: &mut [u8]) -> i32 {
        let _ = into;
        -1
    }

    /// `whispercms:services.content`: does so with the content of the answer.
    fn read_content(&self, into: &mut [u8]) -> i32 {
        let _ = into;
        -1
    }

    /// `whispercms:content.find`: asks a lookup, and returns the length of what it gives; `-1` where nothing can
    /// be looked up, `-2` when the site does not grant `read-content`, `-3` after too many, and for a lookup by
    /// words `-4` when the site has no search, and `-5` when too many others are searching. A host that does
    /// not have the function grants nothing.
    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        let _ = lookup;
        -2
    }

    /// `whispercms:content.read`: copies what the last lookup gave into `into`, if it is large enough, and
    /// returns its length either way.
    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        let _ = into;
        -1
    }

    /// `whispercms:sitemap.answer`: takes what is decided about the sitemap, and returns 0, or `-2` when nothing is
    /// asked. A host that does not have the function asks nothing.
    fn write_sitemap(&self, answer: &[u8]) -> i32 {
        let _ = answer;
        -2
    }

    /// The published content of the site, as its visitors see it while this request is handled. It needs the
    /// capability `read-content`.
    ///
    /// ```
    /// use whispercms::site::Item;
    /// use whispercms::{Header, Host, Recorder};
    ///
    /// /// Keeps pages with less than ten words out of search engines.
    /// fn describe(host: &impl Host) {
    ///     let Ok(Some(item)) = host.site().shown_text() else { return };
    ///     let words = item.text.unwrap_or_default().split(' ').count();
    ///     if words < 10 {
    ///         let _ = host.propose(Header::new("x-robots-tag", "noindex"));
    ///     }
    /// }
    ///
    /// let short = Item { text: Some("Soon.".to_owned()), ..Item::default() };
    /// let host = Recorder::new().with_shown(short);
    /// describe(&host);
    /// assert_eq!(host.proposals().len(), 1);
    /// ```
    fn site(&self) -> Content<'_, Self> {
        Content::of(self)
    }

    /// `whispercms:settings.read`: copies the value of the extension's setting `name` as JSON into `into`, if
    /// it is large enough, and returns its length either way; `-2` when the site does not grant
    /// `read-settings`, `-3` when the setting has no value, and `-4` when there is no such setting. A host
    /// that does not have the function grants nothing.
    fn read_setting(&self, name: &str, into: &mut [u8]) -> i32 {
        let _ = (name, into);
        -2
    }

    /// The value of `setting`, which [`setting!`](crate::setting) declared: that of the site, or its default.
    /// It is the same until the server ends.
    ///
    /// # Errors
    ///
    /// [`SettingError`], when it cannot be read.
    fn setting<K: SettingKey>(
        &self,
        setting: &K,
    ) -> Result<<K::Setting as Setting>::Value, SettingError>
    where
        K::Setting: Listed,
    {
        let _ = setting;
        crate::setting::read::<K::Setting>(|name, into| self.read_setting(name, into))
    }

    /// Hands over a call to `service`, which the server makes after all handlers of the current event
    /// have run. The handler of `services` in [`plugin!`](crate::plugin) is told what came of it. If this
    /// handler fails, the call is not made.
    ///
    /// # Errors
    ///
    /// [`CallRefusal`], when the host did not take it.
    fn call<S: Service>(&self, service: &S, request: ServiceRequest) -> Result<(), CallRefusal> {
        let _ = service;
        CallRefusal::result(self.write_call(&request.head_for(S::HOST), &request.message))
    }

    /// Calls `service`, and waits for its answer, which only the handler of an endpoint may, for 2.5
    /// seconds in all. The call is not repeated.
    ///
    /// # Errors
    ///
    /// [`WaitError`], when the host did not take the call, or there is no answer.
    fn wait<S: Awaited>(
        &self,
        service: &S,
        request: ServiceRequest,
    ) -> Result<ServiceAnswer, WaitError> {
        let _ = service;
        CallRefusal::result(self.write_wait(&request.head_for(S::HOST), &request.message))
            .map_err(WaitError::Refused)?;
        // The host has an outcome now, and it is one that the SDK knows.
        read_outcome(self, 0)
            .map_or(Err(CallFailure::Other), Outcome::answer)
            .map_err(WaitError::Failed)
    }

    /// Sends `event` to the plugins that listen to it, after all handlers of the current event have
    /// run. If this handler fails, it is not sent.
    ///
    /// # Errors
    ///
    /// [`EmitError`], when the host did not take it.
    fn emit<E: Emits>(&self, event: &E) -> Result<(), EmitError> {
        EmitError::result(self.write_event(&message(event)))
    }

    /// Writes `text` to the site's log at `level`, with the plugin's name.
    ///
    /// # Errors
    ///
    /// [`LogError`], when the line was not written.
    fn log(&self, level: Level, text: &str) -> Result<(), LogError> {
        match self.write(level, text) {
            0 => Ok(()),
            1 => Err(LogError::Denied),
            _ => Err(LogError::OverLimit),
        }
    }

    /// Writes `text` at [`Level::Debug`].
    ///
    /// # Errors
    ///
    /// As [`Host::log`].
    fn debug(&self, text: &str) -> Result<(), LogError> {
        self.log(Level::Debug, text)
    }

    /// Writes `text` at [`Level::Info`].
    ///
    /// # Errors
    ///
    /// As [`Host::log`].
    fn info(&self, text: &str) -> Result<(), LogError> {
        self.log(Level::Info, text)
    }

    /// Writes `text` at [`Level::Warning`].
    ///
    /// # Errors
    ///
    /// As [`Host::log`].
    fn warning(&self, text: &str) -> Result<(), LogError> {
        self.log(Level::Warning, text)
    }

    /// Writes `text` at [`Level::Error`].
    ///
    /// # Errors
    ///
    /// As [`Host::log`].
    fn error(&self, text: &str) -> Result<(), LogError> {
        self.log(Level::Error, text)
    }

    /// The data of the event being handled, as `E`. The dispatcher reads it before it calls a
    /// handler, which gets it as its first argument.
    ///
    /// # Errors
    ///
    /// [`ReadError::OutOfPhase`] when there is no event here, and [`ReadError::Malformed`] when
    /// its data is not an `E`.
    fn event<E: Event>(&self) -> Result<E, ReadError> {
        read_event(self, 0)
    }
}

/// Reads the event's data as [`read_data`] does, and decodes it.
pub(crate) fn read_event<E: Event, H: Host + ?Sized>(
    host: &H,
    capacity: usize,
) -> Result<E, ReadError> {
    read_data(host, capacity).and_then(|data| E::from_json(&data))
}

/// Reads the outcome of a call, whose data should have `capacity` bytes, with its content.
pub(crate) fn read_outcome<H: Host + ?Sized>(host: &H, capacity: usize) -> Option<Outcome> {
    let told = read_all(capacity, |into| host.read_outcome(into)).ok()?;
    Outcome::read(&told, |bytes| {
        read_all(bytes, |into| host.read_content(into))
    })
}

/// Reads the event's data, which should have `capacity` bytes.
pub(crate) fn read_data<H: Host + ?Sized>(host: &H, capacity: usize) -> Result<Vec<u8>, ReadError> {
    read_all(capacity, |into| host.read(into))
}

/// Reads what `read` copies into a buffer of `capacity` bytes, and again into one of its length when that
/// is not enough.
pub(crate) fn read_all(
    capacity: usize,
    read: impl Fn(&mut [u8]) -> i32,
) -> Result<Vec<u8>, ReadError> {
    let mut data = vec![0; capacity];
    let length = usize::try_from(read(&mut data)).or(Err(ReadError::OutOfPhase))?;
    if length > data.len() {
        data.resize(length, 0);
        // The same thing, in the same phase, has the same length.
        let _: i32 = read(&mut data);
    }
    data.truncate(length);
    Ok(data)
}
