//! Calls of plugins to the services of others (specs/028-outbound-network data-model.md): which are
//! granted, the room and the turns of each plugin, when a call is made, repeated, or given up, and what
//! is to be told of it. It decides, and does no I/O of its own: a [`ServiceCaller`] makes the calls.
//!
//! Every moment is given, so that nothing here waits but [`Outbound::rest`].

mod keys;
mod ports;
mod queue;
mod room;
mod waited;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use domain::extension::Capability;
use domain::policy::ExtensionId;
use domain::service::{
    Attempt, CallFailure, CallRefusal, Outcome, ServiceAnswer, ServiceCall, ServiceGrant,
    ServiceGrants, ServiceHost, ServiceKey, Services, Turn,
};

pub use keys::{KeyWarning, ServiceKeys, take_keys};
pub use ports::{HandlerPlace, NoPlace, NoServices, ServiceCaller};
use queue::{Queue, UnderWay, Waiting};
use room::Shares;
pub use waited::Waited;

use super::LoadedExtensions;

/// The services that plugins may call: of each plugin with `call-services` those that it declares, and
/// those of them that it is granted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceTable(BTreeMap<ExtensionId, (Services, ServiceGrants)>);

impl ServiceTable {
    /// The table of these plugins, each with what it declares and what it is granted of that. One
    /// without a granted service is left out.
    #[must_use]
    pub fn new(plugins: impl IntoIterator<Item = (ExtensionId, Services, ServiceGrants)>) -> Self {
        let plugins = plugins.into_iter();
        let plugins = plugins.map(|(id, services, grants)| {
            let grants = grants.among(&services);
            (id, (services, grants))
        });
        Self(
            plugins
                .filter(|(_, (_, grants))| !grants.is_empty())
                .collect(),
        )
    }

    /// Whether no plugin may call anything.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The plugins, in the order of their names.
    pub fn plugins(&self) -> impl Iterator<Item = (&ExtensionId, &Services, &ServiceGrants)> {
        let plugins = self.0.iter();
        plugins.map(|(id, (services, grants))| (id, services, grants))
    }
}

/// The services that the `extensions` may call.
#[must_use]
pub fn service_table<L, C>(extensions: &LoadedExtensions<L, C>) -> ServiceTable {
    let granted = extensions.loaded.iter().filter(|one| {
        let granted = one.access.granted();
        granted.contains(&Capability::CallServices)
    });
    ServiceTable::new(granted.map(|one| {
        let services = one.package.manifest().services.clone();
        (one.id().clone(), services, one.access.services().clone())
    }))
}

/// What caused a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    chain: u8,
    of_a_request: bool,
}

impl Origin {
    /// The most calls that follow from each other.
    const CHAIN: u8 = 5;

    /// Something that is not the outcome of a call: a request of a visitor, or not.
    #[must_use]
    pub const fn first(of_a_request: bool) -> Self {
        Self {
            chain: 1,
            of_a_request,
        }
    }

    /// The outcome of a call with this origin.
    pub(in crate::extensions) const fn next(self) -> Self {
        Self {
            chain: self.chain + 1,
            ..self
        }
    }

    /// Whether the first call of the chain was made during a request.
    #[must_use]
    pub const fn of_a_request(self) -> bool {
        self.of_a_request
    }
}

/// Which attempt it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AttemptId(u64);

/// An attempt of a call that is to be made now, with everything that this needs. Only [`Outbound`]
/// makes one, so that nothing else can reach a service:
///
/// ```compile_fail,E0451
/// use std::sync::Arc;
///
/// use application::extensions::outbound::{AttemptId, Ready};
/// use domain::policy::ExtensionId;
/// use domain::service::{ServiceCall, ServiceGrant};
///
/// fn unasked(id: AttemptId, plugin: ExtensionId, call: ServiceCall, grant: ServiceGrant) -> Ready {
///     Ready { id, plugin, call: Arc::new(call), grant, key: None, time: Default::default() }
/// }
/// ```
#[derive(Debug)]
pub struct Ready {
    id: AttemptId,
    plugin: ExtensionId,
    call: Arc<ServiceCall>,
    grant: ServiceGrant,
    key: Option<Arc<ServiceKey>>,
    time: Duration,
    repeats: bool,
}

impl Ready {
    /// Which it is, for [`Outbound::ended`].
    #[must_use]
    pub const fn id(&self) -> AttemptId {
        self.id
    }

    /// The plugin that calls.
    #[must_use]
    pub const fn plugin(&self) -> &ExtensionId {
        &self.plugin
    }

    /// The call.
    #[must_use]
    pub fn call(&self) -> &ServiceCall {
        &self.call
    }

    /// Where it may go, and how.
    #[must_use]
    pub const fn grant(&self) -> &ServiceGrant {
        &self.grant
    }

    /// The key that goes with it.
    #[must_use]
    pub fn key(&self) -> Option<&ServiceKey> {
        self.key.as_deref()
    }

    /// The time in which it has to end.
    #[must_use]
    pub const fn time(&self) -> Duration {
        self.time
    }

    /// Whether an attempt of the same call failed before.
    #[must_use]
    pub const fn repeats(&self) -> bool {
        self.repeats
    }
}

/// A call that ended. Its room is taken until it is [`Outbound::gone`].
#[derive(Debug)]
pub struct Ended {
    /// The place of the plugin among the callers.
    caller: usize,
    plugin: ExtensionId,
    number: usize,
    call: Arc<ServiceCall>,
    outcome: Outcome,
    origin: Origin,
    span: tracing::Span,
    attempts: u32,
    time: Duration,
}

impl Ended {
    /// The plugin that is told.
    #[must_use]
    pub const fn plugin(&self) -> &ExtensionId {
        &self.plugin
    }

    /// The number of the service in the plugin's manifest.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// What came of it.
    #[must_use]
    pub const fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    /// The origin of what its handler does.
    #[must_use]
    pub const fn origin(&self) -> Origin {
        self.origin
    }

    /// The span of the call.
    #[must_use]
    pub const fn span(&self) -> &tracing::Span {
        &self.span
    }

    /// How often it was tried. It may be never.
    #[must_use]
    pub const fn attempts(&self) -> u32 {
        self.attempts
    }

    /// The time from the first attempt to the end of the last one.
    #[must_use]
    pub const fn time(&self) -> Duration {
        self.time
    }
}

/// That a service is paused for a plugin, or works again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turned {
    /// The plugin.
    pub plugin: ExtensionId,
    /// The service.
    pub service: ServiceHost,
    /// What changed.
    pub turn: Turn,
}

/// What is to be done now.
#[derive(Debug)]
pub enum Due {
    /// This attempt is to be made.
    Attempt(Ready),
    /// The plugin is to be told of this call.
    Ended(Ended),
    /// The log is to say this.
    Turned(Turned),
    /// Nothing until that moment, or until something else happens.
    Nothing(Option<Instant>),
}

/// How much is on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutboundLoad {
    /// The calls that wait to be made.
    pub waiting: usize,
    /// The bytes of messages and notes that are held.
    pub held: usize,
}

/// A service that a plugin may call.
#[derive(Debug)]
struct Target {
    number: usize,
    grant: ServiceGrant,
    key: Key,
}

/// The key of a service.
#[derive(Debug)]
enum Key {
    /// It wants none.
    Needless,
    /// It wants one in this header, which the server has or not.
    Wanted(String, Option<Arc<ServiceKey>>),
}

/// A plugin that may call services.
#[derive(Debug)]
struct Caller {
    plugin: ExtensionId,
    targets: BTreeMap<ServiceHost, Target>,
}

/// A plugin, and the service that one of its calls is for.
type Whose<'a> = (&'a Caller, &'a Target);

/// What changes while the server runs.
#[derive(Debug)]
struct State {
    /// One for each caller, in the same order.
    queues: Vec<Queue>,
    /// Whose turn it is.
    next: usize,
    under_way: BTreeMap<AttemptId, UnderWay>,
    ended: VecDeque<Ended>,
    turned: VecDeque<Turned>,
    attempts: u64,
    /// How many handlers wait for a call.
    waits: usize,
    /// Whether something happened that [`Outbound::rest`] has not told of.
    news: bool,
    stopped: bool,
}

/// Leave for an attempt, with its key.
type Leave = (Option<Arc<ServiceKey>>, Attempt);

impl State {
    /// The number of the next attempt.
    const fn next_id(&mut self) -> AttemptId {
        self.attempts += 1;
        AttemptId(self.attempts)
    }

    /// Leave for the caller `at` to try `service`, which wants `key`, at `now`; or why there is none:
    /// the key is missing, or the service is paused.
    fn leave(
        &mut self,
        at: usize,
        service: &ServiceHost,
        key: &Key,
        now: Instant,
    ) -> Result<Leave, CallFailure> {
        let key = match key {
            Key::Needless => None,
            Key::Wanted(_, key) => Some(key.clone().ok_or(CallFailure::NoKey)?),
        };
        let queue = self.queues.get_mut(at);
        let breaker = queue.map(|queue| queue.breakers.entry(service.clone()).or_default());
        let leave = breaker.and_then(|breaker| breaker.may_try(now));
        leave.map(|leave| (key, leave)).ok_or(CallFailure::Paused)
    }

    /// Takes note that an attempt of the caller `at` with this `leave` ended at `now`, `well` or not.
    /// Gives what that changed.
    fn tried(
        &mut self,
        at: usize,
        service: &ServiceHost,
        leave: Attempt,
        well: bool,
        now: Instant,
    ) -> Option<Turn> {
        let queue = self.queues.get_mut(at);
        let breaker = queue.map(|queue| queue.breakers.entry(service.clone()).or_default());
        breaker.and_then(|breaker| breaker.ended(leave, well, now))
    }
}

/// The span of a `call` of `plugin`.
fn span_of(plugin: &ExtensionId, call: &ServiceCall) -> tracing::Span {
    tracing::info_span!(
        parent: None,
        "whisper.service.call",
        extension = %plugin,
        host = %call.service(),
        method = call.method().as_str(),
        outcome = tracing::field::Empty,
        status = tracing::field::Empty,
        attempts = tracing::field::Empty,
    )
}

/// All calls to services. It is changed under one lock, which is never held during a call or a
/// handler.
#[derive(Debug)]
pub struct Outbound {
    callers: Vec<Caller>,
    shares: Shares,
    state: Mutex<State>,
    bell: Condvar,
}

impl Outbound {
    /// The calls to the services of `table`, with these `keys`.
    #[must_use]
    pub fn new(table: &ServiceTable, keys: &ServiceKeys) -> Self {
        let callers: Vec<_> = table
            .plugins()
            .map(|(plugin, services, grants)| {
                let declared = services.all().iter().enumerate();
                let targets = declared.filter_map(|(number, (host, service))| {
                    let grant = grants.get(host)?.clone();
                    let key = service.key().map_or(Key::Needless, |need| {
                        Key::Wanted(need.by.header().to_owned(), keys.get(plugin, host))
                    });
                    Some((host.clone(), Target { number, grant, key }))
                });
                Caller {
                    plugin: plugin.clone(),
                    targets: targets.collect(),
                }
            })
            .collect();
        let queues = callers.iter().map(|_| Queue::default()).collect();
        Self {
            shares: Shares::among(callers.len()),
            callers,
            state: Mutex::new(State {
                queues,
                next: 0,
                under_way: BTreeMap::new(),
                ended: VecDeque::new(),
                turned: VecDeque::new(),
                attempts: 0,
                waits: 0,
                news: false,
                stopped: false,
            }),
            bell: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state, and wakes who rests.
    fn tell(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.lock();
        change(&mut state);
        state.news = true;
        drop(state);
        self.bell.notify_all();
    }

    /// Takes room for `call` of `plugin` with this `origin`, at `now`. The handler that wants it
    /// `handed` over so many before.
    ///
    /// # Errors
    ///
    /// Why the call is refused.
    pub fn reserve(
        &self,
        plugin: &ExtensionId,
        origin: Origin,
        handed: usize,
        call: ServiceCall,
        now: Instant,
    ) -> Result<Reserved<'_>, CallRefusal> {
        let (at, target) = self.target(plugin, &call)?;
        if origin.chain > Origin::CHAIN {
            return Err(CallRefusal::Chain);
        }
        let mut state = self.lock();
        let stopped = state.stopped;
        let queue = state.queues.get_mut(at).filter(|_| !stopped);
        let queue = queue.ok_or(CallRefusal::Room)?;
        queue
            .room
            .reserve(&self.shares, queue.waiting.len(), handed, call.held(), now)?;
        drop(state);
        Ok(Reserved {
            outbound: self,
            at,
            number: target.number,
            origin,
            now,
            call: Some(call),
        })
    }

    /// The place of `plugin`, and the service that `call` is for, if it may call that.
    fn target(
        &self,
        plugin: &ExtensionId,
        call: &ServiceCall,
    ) -> Result<(usize, &Target), CallRefusal> {
        let at = self.callers.binary_search_by(|one| one.plugin.cmp(plugin));
        let at = at.map_err(|_| CallRefusal::Service)?;
        let caller = self.callers.get(at);
        let target = caller.and_then(|caller| caller.targets.get(call.service()));
        let target = target.ok_or(CallRefusal::Service)?;
        // The header of the key is WhisperCMS's to set, also while the key is missing.
        let sets = |header: &str| {
            call.headers()
                .iter()
                .any(|(name, _)| name.as_str() == header)
        };
        match &target.key {
            Key::Wanted(header, _) if sets(header) => Err(CallRefusal::Malformed),
            _ => Ok((at, target)),
        }
    }

    /// What is to be done at `now`. Attempts come before handlers, as those take a while.
    pub fn due(&self, now: Instant) -> Due {
        let mut state = self.lock();
        if let Some(turned) = state.turned.pop_front() {
            return Due::Turned(turned);
        }
        let mut soonest = None;
        let count = self.callers.len();
        for step in 0..count {
            let at = (state.next + step) % count;
            while let Some((waiting, whose)) = self.take(&mut state, at, now) {
                state.next = at + 1;
                if let Some(ready) = Self::begin(&mut state, at, waiting, whose, now) {
                    return Due::Attempt(ready);
                }
            }
            let queue = state.queues.get(at);
            let next = queue.and_then(|queue| queue.soonest(&self.shares));
            soonest = soonest.into_iter().chain(next).min();
        }
        let ended = state.ended.pop_front();
        ended.map_or(Due::Nothing(soonest), Due::Ended)
    }

    /// The next call of the caller `at` that is to be made at `now`, if there is one and room for it.
    fn take(&self, state: &mut State, at: usize, now: Instant) -> Option<(Waiting, Whose<'_>)> {
        let queue = state.queues.get_mut(at);
        let waiting = queue.and_then(|queue| queue.take(&self.shares, now));
        let known = waiting.zip(self.callers.get(at));
        known.and_then(|(waiting, caller)| {
            let target = caller.targets.get(waiting.call.service());
            target.map(|target| (waiting, (caller, target)))
        })
    }

    /// Begins an attempt of what was `waiting`, or ends the call if none can be made: without its key,
    /// or while its service is paused.
    fn begin(
        state: &mut State,
        at: usize,
        waiting: Waiting,
        (caller, target): Whose<'_>,
        now: Instant,
    ) -> Option<Ready> {
        let (key, leave) = match state.leave(at, waiting.call.service(), &target.key, now) {
            Ok(both) => both,
            Err(failure) => {
                // One that was tried ends with what came of that.
                let last = waiting.last.clone();
                let outcome = last.unwrap_or_else(|| Outcome::of(&waiting.call, Err(failure)));
                let ended = waiting.end(at, &caller.plugin, outcome, now);
                state.ended.push_back(ended);
                return None;
            }
        };
        let id = state.next_id();
        let call = Arc::clone(&waiting.call);
        let ready = Ready {
            id,
            plugin: caller.plugin.clone(),
            time: call.time(),
            call,
            grant: target.grant.clone(),
            key,
            repeats: waiting.attempts > 0,
        };
        let waiting = Waiting {
            attempts: waiting.attempts + 1,
            began: waiting.began.or(Some(now)),
            ..waiting
        };
        let under_way = UnderWay { at, waiting, leave };
        state.under_way.insert(id, under_way);
        Some(ready)
    }

    /// Takes note that the attempt `id` ended at `now` with `result`. The call is tried again later, or
    /// its plugin is to be told. After a stop nothing happens.
    pub fn ended(&self, id: AttemptId, result: Result<ServiceAnswer, CallFailure>, now: Instant) {
        self.tell(|state| {
            let one = state.under_way.remove(&id);
            let one = one.and_then(|one| self.callers.get(one.at).map(|caller| (one, caller)));
            let Some((UnderWay { at, waiting, leave }, caller)) = one else {
                return;
            };
            let outcome = Outcome::of(&waiting.call, result);
            let service = waiting.call.service();
            let turn = state.tried(at, service, leave, !outcome.failed(), now);
            state.turned.extend(turn.map(|turn| Turned {
                plugin: caller.plugin.clone(),
                service: service.clone(),
                turn,
            }));
            match waiting.pause() {
                Some(pause) if outcome.repeats(&waiting.call) => {
                    let queue = state.queues.get_mut(at);
                    let _ = queue.map(|queue| queue.again(waiting, outcome, now + pause));
                }
                _ => {
                    let ended = waiting.end(at, &caller.plugin, outcome, now);
                    state.ended.push_back(ended);
                }
            }
        });
    }

    /// Gives back the room of a call whose plugin was told, or cannot be.
    pub fn gone(&self, ended: Ended) {
        let Ended { caller, call, .. } = ended;
        let mut state = self.lock();
        let queue = state.queues.get_mut(caller);
        let _ = queue.map(|queue| queue.room.gone(call.held()));
    }

    /// Waits until `until`, or until something happens. Gives whether there may be anything to do ever
    /// again, which is not so after a stop.
    pub fn rest(&self, until: Option<Instant>) -> bool {
        let mut state = self.lock();
        while !state.news && !state.stopped {
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));
            state = match left {
                Some(Duration::ZERO) => break,
                Some(left) => {
                    let waited = self.bell.wait_timeout(state, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                None => {
                    let waited = self.bell.wait(state);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
        state.news = false;
        !state.stopped
    }

    /// Stops: nothing is done from now on, and no call is taken. Gives how many calls of each plugin
    /// are lost, which are all that it was not told of yet.
    pub fn stop(&self) -> BTreeMap<ExtensionId, usize> {
        let mut lost = BTreeMap::new();
        self.tell(|state| {
            state.stopped = true;
            let under_way = std::mem::take(&mut state.under_way).into_values();
            let ended = std::mem::take(&mut state.ended).into_iter();
            let mut all: Vec<_> = under_way
                .map(|one| one.at)
                .chain(ended.map(|one| one.caller))
                .collect();
            for (at, queue) in state.queues.iter_mut().enumerate() {
                all.extend(std::mem::take(&mut queue.waiting).iter().map(|_| at));
            }
            for caller in all.into_iter().filter_map(|at| self.callers.get(at)) {
                *lost.entry(caller.plugin.clone()).or_default() += 1;
            }
        });
        lost
    }

    /// How much is on its way.
    #[must_use]
    pub fn load(&self) -> OutboundLoad {
        let state = self.lock();
        let queues = state.queues.iter();
        queues.fold(OutboundLoad::default(), |all, queue| OutboundLoad {
            waiting: all.waiting + queue.waiting.len(),
            held: all.held + queue.room.held(),
        })
    }
}

/// Room for one call, whose handler still runs. It is given back when this is dropped, unless the call
/// is [committed](Self::commit).
#[derive(Debug)]
#[must_use]
pub struct Reserved<'a> {
    outbound: &'a Outbound,
    at: usize,
    number: usize,
    origin: Origin,
    now: Instant,
    call: Option<ServiceCall>,
}

impl Reserved<'_> {
    /// Hands the call over, as its handler came to its end. The present span caused it.
    pub fn commit(mut self) {
        let caller = self.outbound.callers.get(self.at);
        let call = self.call.take().zip(caller);
        let (at, now) = (self.at, self.now);
        let waiting = call.map(|(call, caller)| Waiting {
            number: self.number,
            origin: self.origin,
            span: span_of(&caller.plugin, &call),
            call: Arc::new(call),
            attempts: 0,
            began: None,
            not_before: None,
            last: None,
        });
        self.outbound.tell(|state| {
            let stopped = state.stopped;
            let queue = state.queues.get_mut(at).filter(|_| !stopped);
            if let Some((queue, waiting)) = queue.zip(waiting) {
                waiting.span.follows_from(tracing::Span::current());
                queue.room.commit(now);
                queue.waiting.push_back(waiting);
            }
        });
    }
}

impl Reserved<'_> {
    /// The call, which nobody makes. Its room stays taken.
    pub(in crate::extensions) fn into_call(mut self) -> Option<ServiceCall> {
        self.call.take()
    }
}

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        if let Some(call) = &self.call
            && let Some(queue) = self.outbound.lock().queues.get_mut(self.at)
        {
            queue.room.release(call.held());
        }
    }
}
