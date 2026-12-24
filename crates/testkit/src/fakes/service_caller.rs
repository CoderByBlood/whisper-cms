//! The fake of the `ServiceCaller` port.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::extensions::outbound::{Ready, ServiceCaller};
use domain::policy::ExtensionId;
use domain::service::{CallFailure, ServiceAnswer, ServiceCall};

/// What came of an attempt.
pub type Attempted = Result<ServiceAnswer, CallFailure>;

/// Reaches nobody. Every service answers 200 with the method, the path, and the message of the call,
/// unless it was told what comes of it. Copies share what they were asked.
#[derive(Clone, Debug, Default)]
pub struct FakeServiceCaller {
    results: BTreeMap<String, VecDeque<Attempted>>,
    // Interior mutability: the port works through `&self`, and tests look at the calls afterwards.
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// How often each service was called.
    counts: BTreeMap<String, usize>,
    called: Vec<Called>,
}

/// An attempt that was to be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    /// The plugin that calls.
    pub plugin: ExtensionId,
    /// The call.
    pub call: ServiceCall,
    /// The header with the key, if it has one, and its value.
    pub key: Option<(String, String)>,
}

impl FakeServiceCaller {
    /// A fake in which the calls to `service` give `results`, one after the other, and the last one
    /// again and again.
    #[must_use]
    pub fn giving(mut self, service: &str, results: impl IntoIterator<Item = Attempted>) -> Self {
        let results = results.into_iter().collect();
        self.results.insert(service.to_owned(), results);
        self
    }

    /// The attempts, in their order.
    #[must_use]
    pub fn called(&self) -> Vec<Called> {
        self.lock().called.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What comes of the next `call`.
    fn result(&self, call: &ServiceCall) -> Attempted {
        let service = call.service().as_str();
        let mut state = self.lock();
        let count = state.counts.entry(service.to_owned()).or_default();
        let told = self.results.get(service);
        let told = told.and_then(|results| results.get(*count).or_else(|| results.back()));
        *count += 1;
        told.map_or_else(|| echo(call), Clone::clone)
    }
}

/// The answer that has the `call`.
fn echo(call: &ServiceCall) -> Attempted {
    let mut content = format!("{} {}\n", call.method(), call.path()).into_bytes();
    content.extend_from_slice(call.message());
    ServiceAnswer::new(200, Vec::new(), content)
}

impl ServiceCaller for FakeServiceCaller {
    fn call(&self, ready: Ready, done: impl FnOnce(Attempted) + Send + 'static) {
        let key = ready.key();
        let called = Called {
            plugin: ready.plugin().clone(),
            call: ready.call().clone(),
            key: key.map(|key| (key.header().to_owned(), key.value().to_owned())),
        };
        self.lock().called.push(called);
        done(self.result(ready.call()));
    }
}
