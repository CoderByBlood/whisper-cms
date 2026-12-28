//! What requests are answered from as a whole: the site, its plugins, and its rules
//! (specs/040-blue-green-swaps research R2). A swap exchanges all of it at once.

use std::fmt;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use application::extensions::RequestPhases;
use application::live::{Live, Present};
use application::serving::Current;
use application::shared::Shared;
use domain::serving_way::SiteHosts;

use crate::ingress::IngressRules;

/// What one request is answered from, from its first check until its answer is made. Whoever has it, keeps all of it. While
/// the answer is sent, the request keeps only its place among those that are to be [finished](Self::finishing).
pub struct Instance<A, P> {
    /// The site as it is now; each request takes it once. Its content may change within the instance.
    pub(crate) answers: A,
    /// Runs the phases of each request that is answered from the site, and has its endpoints.
    pub(crate) phases: Arc<P>,
    pub(crate) rules: IngressRules,
    /// The hosts of `rules`.
    pub(crate) hosts: SiteHosts,
    /// The last field, so that the others are gone when it says so. Requests whose answers are sent have it too.
    pub(crate) left: Arc<Left>,
}

impl<A, P> fmt::Debug for Instance<A, P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Instance")
            .field("rules", &self.rules)
            .finish_non_exhaustive()
    }
}

impl<A, P> Instance<A, P> {
    /// What answers from `answers`, by `rules`, and drives each request through `phases`.
    pub fn new(answers: A, phases: Arc<P>, rules: IngressRules) -> Self {
        let hosts = SiteHosts::new(&rules.base_address, rules.additional_hosts.clone());
        Self {
            answers,
            phases,
            rules,
            hosts,
            left: Arc::default(),
        }
    }

    /// The site.
    pub const fn answers(&self) -> &A {
        &self.answers
    }

    /// What runs the phases of its requests.
    pub const fn phases(&self) -> &Arc<P> {
        &self.phases
    }

    /// What says when the last request that took it is finalized, and whoever else has it gave it up. Ask once no request can
    /// take it any more.
    ///
    /// Keep its [`phases`](Self::phases) for as long as you wait: a request whose answer was sent is finalized by them, and
    /// by nobody once they are gone.
    #[must_use]
    pub fn finishing(&self) -> Finishing {
        Finishing(Arc::clone(&self.left.0))
    }
}

/// An instance whose requests are being finished.
#[derive(Clone)]
pub struct Finishing(Arc<Bell>);

impl fmt::Debug for Finishing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Finishing").finish_non_exhaustive()
    }
}

impl Finishing {
    /// Waits until nobody has the instance any more: every request that took it is finalized then. Whether that was so
    /// within `at_most`, and before nobody was to [wait](Self::hurry) any more. Blocks.
    #[must_use]
    pub fn wait(&self, at_most: Duration) -> bool {
        let state = self.0.state.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = |state: &mut State| *state == State::Answering;
        let waited = self.0.rung.wait_timeout_while(state, at_most, waiting);
        *waited.unwrap_or_else(PoisonError::into_inner).0 == State::Gone
    }

    /// Nobody waits for its requests any more.
    pub fn hurry(&self) {
        self.0.ring(State::Hurried);
    }
}

/// Says when an instance is gone.
#[derive(Default)]
struct Bell {
    /// Interior mutability: the last request ends on any thread.
    state: Mutex<State>,
    rung: Condvar,
}

/// How far an instance is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    /// Somebody has it.
    #[default]
    Answering,
    /// The same, and nobody is to wait for that.
    Hurried,
    /// Nobody has it.
    Gone,
}

impl Bell {
    /// Wakes those who wait, as the instance is `now` so, unless it is gone already.
    fn ring(&self, now: State) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if *state != State::Gone {
            *state = now;
        }
        drop(state);
        self.rung.notify_all();
    }
}

/// Rings when it is dropped.
#[derive(Default)]
pub(crate) struct Left(Arc<Bell>);

impl Drop for Left {
    fn drop(&mut self) {
        self.0.ring(State::Gone);
    }
}

/// Gives the instance that requests which come now are answered from.
pub trait Instances: Send + Sync + 'static {
    /// The site of each instance.
    type Answers: Current;
    /// The phases of each instance.
    type Phases: RequestPhases;

    /// The present instance. A request asks once, before anything is decided about it.
    fn present(&self) -> Arc<Instance<Self::Answers, Self::Phases>>;

    /// The one that is present when the server stops, whose plugins are told so. No other follows it.
    fn last(&self) -> Arc<Instance<Self::Answers, Self::Phases>> {
        self.present()
    }
}

/// Those that a running server exchanges.
impl<A: Current, P: RequestPhases, L: Shared<Present<Instance<A, P>>>> Instances
    for Live<Instance<A, P>, L>
{
    type Answers = A;
    type Phases = P;

    fn present(&self) -> Arc<Instance<A, P>> {
        Self::present(self)
    }

    fn last(&self) -> Arc<Instance<A, P>> {
        self.end();
        Self::present(self)
    }
}

/// An instance that is never exchanged.
impl<A: Current, P: RequestPhases> Instances for Arc<Instance<A, P>> {
    type Answers = A;
    type Phases = P;

    fn present(&self) -> Self {
        Self::clone(self)
    }
}

/// An instance of `I`.
pub(crate) type InstanceOf<I> = Instance<<I as Instances>::Answers, <I as Instances>::Phases>;
