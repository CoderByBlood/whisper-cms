# Contract: The Rust SDK

Two crates: `whispercms` (`crates/sdk/`), compiled into the module, and `whispercms-test` (`crates/sdk-test/`), for an author's
native tests. Every item is documented, and every example is a doctest.

## `whispercms`

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
whispercms = { git = "https://github.com/CoderByBlood/whisper-cms", tag = "v0.1.0" }

[package.metadata.whispercms]
id = "acme/hello"
name = "Hello"
optional = []          # capability names whose need is "optional"
```

### Items

| Item | Contract |
|------|----------|
| `HOST_INTERFACE: &str` | `"^0.3"`: the host interface versions this SDK supports; it becomes the manifest's `host_interface` |
| `trait Event: Sized` (sealed) | `const NAME: &str`, `const NUMBER: i32`, and `fn from_json(&[u8]) -> Result<Self, ReadError>`, which ignores unknown fields |
| `RequestReceived`, `ContentResolved`, `ResponseAnswering`, `ResponseSent`, `SystemStarted`, `SystemStopping` | the data of each event (data-model.md); `Clone + Debug + PartialEq + Eq`, with public fields and `was_cut(&self, &str) -> bool` |
| `RequestHeaders`, `ResponseHeaders` | an `Option<String>` per header the host passes |
| `enum Level { Debug, Info, Warning, Error }` | the levels of host interface 0.3.0 |
| `enum LogError { Denied, OverLimit }` | why a line was not written |
| `enum ReadError { OutOfPhase, Malformed { reason: String } }` | why the event was not read |
| `trait Host` | required: `fn write(&self, level: Level, text: &str) -> i32` and `fn read(&self, into: &mut [u8]) -> i32`, which are the host interface's calls with their documented results. Provided: `log`, `debug`, `info`, `warning`, `error` → `Result<(), LogError>`; `event::<E: Event>() -> Result<E, ReadError>` |
| `struct Recorder` (not on `wasm32`) | a `Host` for native unit tests. `Recorder::new()` grants `log`; `.denying_log()`, `.over_limit_after(n)`, and `.with_event(&E)` set it up; `.lines() -> Vec<(Level, String)>`. Documented as deciding nothing as a server does |
| `struct Handlers<H>` | one `Option<fn(&E, &H)>` field per event, named as in data-model.md, and `start: Option<fn(&H)>`; `const NONE: Self` |
| `fn dispatch<H: Host>(host: &H, event: i32, length: i32, handlers: &Handlers<H>) -> Result<(), Failed>` | the dispatcher of data-model.md. After writing the reason of a failure, it returns `Err`, and the export of `plugin!` traps. Hidden from documentation: only `plugin!` calls it |
| `macro_rules! plugin` | `plugin! { start: f, <event>: g, … }`, where every entry is optional and at most one is given per event. It expands to the handlers function, and on `wasm32` to the exports and the custom section `whispercms-sdk` |

### What `plugin!` guarantees

- On every target, the table type-checks, so mistakes are compile errors naming the function (research R4).
- On `wasm32`, the module:
  - exports `whispercms_event` when any event is handled, and `whispercms_start` when `start` is given;
  - imports `whispercms:log.write`, which failure messages need (research R9), and `whispercms:events.read` when it handles an
    event;
  - and has no other import.
- Each invocation installs the panic hook of research R9 first.

### Example (a doctest)

```rust
use whispercms::{Host, RequestReceived, Recorder};

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

whispercms::plugin! {
    request_received: on_request,
}

let host = Recorder::new();
on_request(&RequestReceived::example("/hello"), &host);
assert_eq!(host.lines(), [(whispercms::Level::Info, "/hello".to_owned())]);
```

`RequestReceived::example(path)` (native only) gives a request as the host would send for `GET path`.

## `whispercms-test`

```toml
[dev-dependencies]
whispercms-test = { git = "https://github.com/CoderByBlood/whisper-cms", tag = "v0.1.0" }
```

| Item | Contract |
|------|----------|
| `Plugin::build(project: impl AsRef<Path>) -> Result<Plugin, Error>` | runs `whisper extension build PROJECT`. On failure, the error carries the command's output |
| `Plugin::at(package: impl AsRef<Path>) -> Plugin` | a package folder that is already built |
| `plugin.test(name) -> Test` | a builder for one test |
| `Test::grant(capability)`, `Test::grant_nothing()` | the grants; by default, everything the manifest requests |
| `Test::send(step: Step) -> Test` | adds a step |
| `Step::request(method, path)`, `.query(q)`, `.header(name, value)`; `Step::content(kind, address)`; `Step::answering(status)`; `Step::sent(status, bytes)`; `Step::started(commit)`; `Step::stopping(commit)` | the inputs of each event, with the defaults of contracts/test-file.md |
| `Step::expect(e: Expect)`, `Expect::outcome(o)`, `.line(level, text)`, `.denied(capability, n)`, `.lines_left_out(n)` | expectations, as in a test file |
| `Test::run() -> Result<Report, Error>` | runs `whisper extension test --format json -` with the test written as a test file on standard input |
| `Report::passed() -> bool`, `Report::steps() -> &[StepResult]`, `Report::assert_passed()` | the results. `assert_passed` panics with the command's human report when anything failed, for use in `#[test]` |
| `enum Outcome` | the outcomes of contracts/test-file.md |
| `enum Error` | `WhisperNotFound { looked: String }`, `Failed { status, output }`, `Unreadable { reason }`. Each says what to do |

**Finding `whisper`**: the environment variable `WHISPER`, else `whisper` on the `PATH`.

**Rules**:

- Nothing in the crate decides an outcome itself.
- A `Test` run here and the same test as a file give the same `Report` (SC-009).
