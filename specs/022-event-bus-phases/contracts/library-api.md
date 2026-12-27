# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Rust signatures that tests are written against. Behavior and errors are documented on each item.

## domain

```rust
pub enum EventName { RequestReceived, ContentResolved, ResponseAnswering, ResponseSent, SystemStarted, SystemStopping }
impl EventName {
    pub const ALL: &'static [Self];
    pub const fn as_str(self) -> &'static str;
    pub fn named(name: &str) -> Option<Self>;
    pub const fn number(self) -> i32;
    pub const fn needs(self) -> Option<Capability>;
}
// As built: the data is canonical JSON, made in `domain` by the constructors only.
pub struct Event { /* name, data, cut */ }
impl Event {
    pub fn request(method: &str, path: &str, query: Option<&str>, headers: &[(&str, &[u8])]) -> Self;
    pub fn content(kind: &ContentKind, address: &str) -> Self;
    pub fn answering(status: u16, headers: &[(&str, &[u8])]) -> Self;
    pub fn sent(status: u16, bytes: u64, complete: bool, milliseconds: u64) -> Self;
    pub fn started(commit: &CommitId) -> Self;
    pub fn stopping(commit: &CommitId) -> Self;
    pub const fn name(&self) -> EventName;
    pub fn data(&self) -> &str;
    pub fn cut(&self) -> &[String];
}
pub const REQUEST_HEADERS: [&str; 9];
pub const RESPONSE_HEADERS: [&str; 6];
pub enum Phase { Start, Observe, Propose, Apply, Finalize, System }
pub enum HostCall { LogWrite, EventsRead }
impl Phase { pub const fn allows(self, call: HostCall) -> bool; }
pub struct RequestBudget { pub work: u64, pub time: Duration }
impl RequestBudget { pub const STANDARD: Self; pub fn share(self, handlers: usize, limits: &InvocationLimits) -> (u64, Duration); }
pub struct Subscriptions { /* … */ }
impl Subscriptions {
    pub fn handlers(&self, event: EventName) -> &[ExtensionId];
    pub fn request_handlers(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}
```

Changed: `Capability::ObserveRequests`; `Capability::import_module(self) -> Option<&'static str>`; `EntryPoint::Event`;
`Manifest.events: BTreeSet<EventName>`, a public field like the others; `HostInterface::CURRENT` is 0.3.0.

## application

```rust
// In `extensions::sandbox`.
pub struct Call { pub entry: EntryPoint, pub event: Option<Event>, pub work: u64, pub time: Duration }

pub trait Sandbox: Send + Sync {
    type Module: Send + Sync;
    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError>;
    // Changed: the call says the entry point, the event, and its limits.
    fn run(&self, module: &Self::Module, call: &Call, access: &Access) -> Invocation;
}

// Registered once at startup from the loaded extensions.
pub fn subscriptions<L>(loaded: &LoadedExtensions<L>) -> Subscriptions;

// The optional subscriptions that are left out, for the start's warning.
pub struct LeftOut { pub extension: ExtensionId, pub events: Vec<EventName> }
pub fn subscriptions_left_out<L>(loaded: &LoadedExtensions<L>) -> Vec<LeftOut>;

// What adapter-http drives for each request that passes ingress, except one for the health address.
// As built: an implementation gives the steps; the provided methods are the phases, whose results
// (`Observed`, `Proposed`, `Applied`, with private fields) cannot be skipped or reordered.
pub trait RequestPhases: Send + Sync + 'static {
    type State: Send + 'static;
    fn observes(&self) -> bool { true }   // false: the server need not gather facts
    fn observed(&self, facts: impl FnOnce() -> (RequestFacts, AnswerFacts)) -> Self::State;
    fn proposing(&self, state: &mut Self::State);
    fn applying(&self, state: &mut Self::State);
    fn finalizing(&self, state: Self::State, sent: SentFacts);
    fn closing(&self) {}                  // once, when the server stops listening; it waits for this
    fn observe(&self, facts: impl FnOnce() -> (RequestFacts, AnswerFacts)) -> Observed<Self::State>;
    fn propose(&self, observed: Observed<Self::State>) -> Proposed<Self::State>;
    fn apply(&self, proposed: Proposed<Self::State>) -> Applied<Self::State>;
    fn finalize(&self, applied: Applied<Self::State>, sent: SentFacts);
}

pub struct EventBus<S: Sandbox, T, M> { /* loaded extensions, subscriptions, shares, states, metrics, commit */ }
impl<S, T, M> EventBus<S, T, M> {
    pub fn new(sandbox: S, states: T, metrics: M, extensions: LoadedExtensions<S::Module>, commit: CommitId) -> Self;
    pub fn started(&self);
    pub fn stopping(&self);   // `closing` calls it
}
impl<S, T, M> RequestPhases for EventBus<S, T, M> { /* observes() is whether any handler hears requests */ }
```

Changed: `invoke(ports, extension, call: &Call, now)`; `Answer::NoTheme { item: Option<FoundItem> }` (gone since 2026-12-22, feature 25, which shows built-in pages instead); `LoadedExtensions::fingerprint`
includes the subscriptions; `check_package` reports the problems of R2.

`Observed`, `Proposed`, `Applied`: `#[must_use]`, not `Clone`; made only by `observe`, `propose`, and `apply`
(doctests with `compile_fail` show it). `StartWarning::EventsLeftOut(LeftOut)` is new.

## testkit

`FakeSandbox` records every `Call`; the conformance suite of `Sandbox` gains events, `read`, phases, and limits of the call. New:
`random_requests` (R12), hostile handlers in `attackers`, and `FakeRequestPhases`, which records what a server drives.
