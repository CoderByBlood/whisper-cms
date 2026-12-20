# Contract: Library API

## Ports (`application::extensions`)

```rust
/// Changed: says what the module is, beside whether it is valid. Also refuses vector instructions and a start section.
pub trait ModuleReader { fn check(&self, modules: &[&[u8]]) -> Vec<Result<ModuleShape, ModuleError>>; }

/// Runs modules, each invocation in an instance of its own. Adapter: `adapter-sandbox`.
pub trait Sandbox: Send + Sync {
    /// A module that is ready to run. Dropping it gives everything back.
    type Module: Send + Sync;
    /// Makes `module` ready. Runs nothing of it. Error: the engine does not accept it, with the reason.
    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError>;
    /// Runs `entry` once in a new instance, which is gone afterwards. An entry point that the module lacks completes at once.
    /// Never panics, and returns `TIME` plus 10 ms after the call at the latest. Waits for a free place within that time.
    /// Same module, entry, and access: same result and work, unless time ran out or there was no place.
    fn run(&self, module: &Self::Module, entry: EntryPoint, access: &Access) -> Invocation;
}
pub enum EntryPoint { Start }
pub struct Invocation { pub ending: Ending, pub work: u64, pub lines: Vec<LogLine>, pub lines_left_out: u64, pub denied: BTreeMap<Capability, u64> }

/// Keeps the state of each extension while the server runs. Adapter: `adapter-sandbox`.
pub trait ExtensionStates: Send + Sync {
    /// Applies `change` to the state of `extension` as one step, beginning with `ExtensionState::default()`.
    fn update<T>(&self, extension: &ExtensionId, change: impl FnOnce(ExtensionState) -> (ExtensionState, T)) -> T;
}
pub struct ExtensionState { pub health: Health, pub voice: Voice }
```

## Use cases

```rust
/// As before; also compares the module's shape with the host interface and the requests.
pub fn check_package(..) -> Result<CheckedPackage, CheckError>;

/// Replaces `check_installed` at a start: checks every package, decides its access, prepares it, and tries it once.
/// A package that fails any step is in `refused`, with its reason. Never fails because of a package.
pub fn load_installed(ports: &LoadPorts<..>, top: &Path, policy: &PolicySet) -> LoadedExtensions<S::Module>;
pub struct LoadedExtension<L> { pub package: CheckedPackage, pub access: Access, pub module: L }

/// Invokes one extension, unless it is in quarantine. `now` is the time since the server began.
/// Span `whisper.extension.invoke`; writes the extension's lines, denials, failures, and changes of quarantine to the log; counts.
pub fn invoke(ports: &InvokePorts<..>, extension: &LoadedExtension<S::Module>, entry: EntryPoint, now: Duration) -> Invoked;
pub enum Invoked { Completed, Failed(Ending), Busy, Quarantined { until: Duration } }

/// What a site's policy and its installed packages say about each other.
pub fn review_grants(installed: &InstalledExtensions, top: &Path, policy: &PolicySet) -> (Vec<Problem>, Vec<Notice>);
/// How to grant an extension everything it requests: what to do, and the lines. `None` when nothing is missing.
pub fn grant_advice(policy: &PolicySet, id: &ExtensionId, requests: &Requests) -> Option<GrantAdvice>;
```

`check_installed` stays for `whisper validate`, which runs nothing (FR-020). `Installed` gains `policy`, by which the report of an install says what is granted. `StartPorts` gains `sandbox`; `Started.extensions` is `LoadedExtensions`. `LoadedExtensions::fingerprint` covers each package, its granted capabilities, and each refusal.
`PolicySet::with_grants` and `granted(&ExtensionId)`; the policy's fingerprint covers grants, and that of a policy without any is unchanged.

## Fakes and conformance suites (`testkit`)

`FakeSandbox` (says for each module how it ends), `FakeExtensionStates`; suites `sandbox` and `extension_states`; `module_reader` is extended. `testkit::attackers`: the hostile modules of research R12, with how each must end. `testkit::random_modules`: the random module of a seed.

## Telemetry

| Metric | Labels |
|--------|--------|
| `whisper.extension.invocations` (counter) | `entry`: `start`; `outcome`: `completed`, `fault`, `out-of-work`, `out-of-time`, `busy`, `quarantined` |
| `whisper.extension.invocation.duration` (histogram, seconds) | `entry` |
| `whisper.extension.denials` (counter) | `capability` |
| `whisper.extension.quarantines` (counter) | `change`: `began`, `extended`, `ended` |
| `whisper.extension.lines` (counter) | `outcome`: `written`, `left-out` |

Extensions are named in spans and logs, not in labels.

| Event | Level |
|-------|-------|
| an extension is loaded (requested, granted) | info |
| a line of an extension | as it says: debug, info, warn, error |
| an extension was denied a capability; an extension is slow; an invocation failed | warn |
| an extension is in quarantine (reason, until, what to do) | error |
| an extension is out of quarantine | info |
