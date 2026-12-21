# Data Model: Extension SDK

**Feature**: 024-extension-sdk | **Date**: 2026-12-21 | **Plan**: [plan.md](plan.md)

There are three groups: what runs in a module (the two SDKs), what an author's project says (settings), and what the harness works
with (test files and their results). Names are those of the Rust code; the AssemblyScript names follow in parentheses where they
differ.

## Inside a module (both SDKs)

### Event data

One type per event of host interface 0.3.0. The values are exactly those of the event's canonical JSON (specs/022 research R5).
Unknown fields are ignored. Every type has `cut: Vec<String>` and `was_cut(&str) -> bool` (`wasCut`).

| Type | Event | Values |
|------|-------|--------|
| `RequestReceived` | `request.received` (1) | `method: String`, `path: String`, `query: Option<String>` (`string \| null`), `headers: RequestHeaders` |
| `ContentResolved` | `content.resolved` (2) | `kind: String`, `address: String` |
| `ResponseAnswering` | `response.answering` (3) | `status: u16`, `headers: ResponseHeaders` |
| `ResponseSent` | `response.sent` (4) | `status: u16`, `bytes: u64`, `complete: bool`, `milliseconds: u64` |
| `SystemStarted` | `system.started` (5) | `commit: String` |
| `SystemStopping` | `system.stopping` (6) | `commit: String` |

The header types:

- `RequestHeaders` has one optional value per name of `REQUEST_HEADERS`: `accept`, `accept_language`, `content_length`,
  `content_type`, `if_modified_since`, `if_none_match`, `origin`, `referer`, `user_agent`. AssemblyScript names them in
  lowerCamelCase and gives them as `string | null`.
- `ResponseHeaders` likewise has `cache_control`, `content_length`, `content_type`, `etag`, `last_modified`, `location`.

**Rules**:

- The Rust trait `Event` is sealed. Each event type implements it, with `NAME` (as in manifests) and `NUMBER` (1–6).
- Reading fails with `ReadError::Malformed { reason }` when a value is missing or of another type. The reason names the value,
  such as `path is missing`.
- A value is never changed by the SDK. What the host cut stays cut, and is named in `cut`.

### Commands

| Command | Capability | Phases | Rust | AssemblyScript | Results |
|---------|------------|--------|------|----------------|---------|
| Write a line | `log` | start, propose, finalize, system | `host.log(level, text)`, `host.debug/info/warning/error(text)` | `log.debug/info/warning/error(text)` | `Ok(())` / `Written`; `Denied`; `OverLimit` |
| Read the event | none | propose, finalize, system | `host.event::<E>()` (the dispatcher calls it before a handler) | `events.read<E>()` | the data; `OutOfPhase`; `Malformed` |

The level is `Level` (`Debug`, `Info`, `Warning`, `Error` ↔ 0–3). A line over 1,000 bytes is cut by the host and is still
`Written`.

### Handler registration

| Rust | AssemblyScript | Rules |
|------|----------------|-------|
| `plugin! { start: f, <event>: g, … }`; the event names are `request_received`, `content_resolved`, `response_answering`, `response_sent`, `system_started`, `system_stopping` | exports of the entry file named `start`, `requestReceived`, `contentResolved`, `responseAnswering`, `responseSent`, `systemStarted`, `systemStopping` | at most one handler per event; nothing else may be named; a handler's parameter is its event's type (Rust also takes `&impl Host`); `start` takes no event |

The dispatcher, for event number `n` and data length `length`:

1. No handler for `n`: return without calling the host.
2. Otherwise, read the data, decode it, and call the handler.
3. If reading or decoding fails, write the reason at the error level and trap.

### `Handlers<H>` (Rust; `Handlers` in AssemblyScript)

One optional function per event, plus `start`. `Handlers::NONE` has none. Only `plugin!` (Rust) or the generated entry
(AssemblyScript) builds one.

### The custom section `whispercms-sdk` (Rust)

UTF-8 lines, one per item:

- `host-interface=^0.3`;
- then one line per handled event's manifest name, in the order of their numbers.

The host ignores custom sections. `whisper extension build` reads this one.

## An author's project

### `Language`

`Rust` | `AssemblyScript`. A `Cargo.toml` in the project means Rust, and a `package.json` means AssemblyScript. Both, or neither, is an
error.

### `ProjectSettings`

| Field | Rust source | AssemblyScript source | Rules |
|-------|-------------|-----------------------|-------|
| `id` | `[package.metadata.whispercms] id` | `whispercms.id` | `ExtensionId` (`publisher/name`) |
| `version` | `package.version` | `version` | a semantic version, as the manifest requires |
| `name` | `[package.metadata.whispercms] name` | `whispercms.name` | `ShownText` of the manifest's length |
| `description` | `package.description` | `description` | as the manifest |
| `license` | `package.license` | `license` | as the manifest |
| `homepage` | `package.homepage` | `homepage` | `HomePage`, optional |
| `optional` | `[package.metadata.whispercms] optional` | `whispercms.optional` | capability names; each must be one that the module uses |

Validation reuses the manifest's own checks and problem codes. A wrong value gives the manifest field, the setting it comes from,
and the code.

### `Built` (the port `Toolchain` returns it)

| Field | Meaning |
|-------|---------|
| `module` | the bytes of the module |
| `handled` | the set of `EventName` with a handler |
| `host_interface` | the SDK's version range of the host interface (`VersionReq`) |

### Generated manifest

A `Manifest`, as the existing type, written as canonical TOML:

1. `schema`, `id`, `version`, `kind = "plugin"`, `host_interface`, `name`, `description`, `license`, `homepage`;
2. `events`, in the order of their numbers;
3. `[capabilities.<name>] need = …`, sorted by name.

| Field | Rule |
|-------|------|
| `events` | exactly `Built::handled` |
| `capabilities` | the capability of each import that needs one, and `observe-requests` when an event in `events` needs it; `need` is `optional` for the names in `ProjectSettings::optional`, `required` for the others |

**State**: a project is *unbuilt*, *built* (the package folder has `extension.toml` and `module.wasm`), or *sealed* (also
`files.sha256` and its signature). Building again returns it to *built*, removing a stale seal.

## Tests

### `TestFile`

| Field | Rules |
|-------|-------|
| `format` | `1`; anything else is refused |
| `tests` | one or more `Trial`s, with unique `name`s |

### `Trial`

| Field | Rules |
|-------|-------|
| `name` | non-empty text, unique in its file |
| `grants` | optional set of capability names. By default, every capability the manifest requests; a name the manifest does not request is refused |
| `start` | optional `Expectation` for the start invocation, only when the module exports `start` |
| `steps` | zero or more `Step`s, run in order |

### `Step`

| Field | Rules |
|-------|-------|
| `send` | an event's manifest name |
| inputs | those of the event's constructor: `method`, `path`, `query`, and `headers` (request.received); `kind` and `address` (content.resolved); `status` and `headers` (response.answering); `status`, `bytes`, `complete`, and `milliseconds` (response.sent); `commit` (system events). Each has a default given in contracts/test-file.md; an input of another event is refused |
| `expect` | optional `Expectation` |

### `Expectation`

Every field is optional. Only what is given is compared.

| Field | Rules |
|-------|-------|
| `outcome` | `completed`, `fault`, `out-of-work`, `out-of-time`, `busy`, `over-budget` (matches `out-of-work` or `out-of-time`), `not-loaded`, `not-subscribed`, `quarantined` |
| `fault` | text that the reason of a fault must contain; only with `outcome = "fault"` |
| `lines` | a list of `{ level, text }`, compared exactly and in order |
| `lines-left-out` | a count |
| `denied` | a table of capability names to counts. Those not named must be 0 when `denied` is given |
| `out-of-phase` | a table of host calls (`log.write`, `events.read`) to counts, in the same way |

### `StepResult` and `Difference`

`StepResult` holds the observed outcome, fault reason, lines, lines left out, denials, calls out of phase, and work, as reported in
JSON.

A `Difference` names the file, the trial, the step (`start` or the event, with the step's number), the field, what was expected,
and what was found.

**Rules**:

- A trial passes when it has no `Difference`, and a file passes when all its trials do.
- `whisper extension test` exits with 0 only when every file passes, and with 1 when a test fails. Before anything runs, it
  exits with 65 when a file or the package is refused, and with 66 when there is no package or no test file
  (contracts/whisper-cli.md).

## The starter

### `StarterFile`

A relative path and its text. `StarterSpec` gives the language, the `ExtensionId`, the display name (the id's name, capitalised),
the crate or package name (`<publisher>-<name>`), and the `SdkSource`, which is either `Git { tag }` or `Path(path)`.

**Rules**:

- The paths are fixed for each language (research R15).
- Text is filled by replacing named placeholders, and every placeholder must be filled.
- The folder must not exist, or must be empty.
