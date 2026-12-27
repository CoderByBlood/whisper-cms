# Data Model: Event Bus and Request Phases

Types are in `domain` unless named otherwise. Constraints refer to [research.md](research.md).

## EventName (`domain::extension::events`)

| Field | Type | Constraints |
|-------|------|-------------|
| (variant) | `RequestReceived`, `ContentResolved`, `ResponseAnswering`, `ResponseSent`, `SystemStarted`, `SystemStopping` | Names and numbers 1 to 6 as in R1 |

`as_str`, `named(&str)`, `number()`, `family()`, and `needs() -> Option<Capability>`: `ObserveRequests` for the first four, `None`
for system events (FR-007).

## Event

| Field | Type | Constraints |
|-------|------|-------------|
| `name` | `EventName` | |
| `data` | `String` | Canonical JSON as R5 lists, at most `EventLimits::EVENT` |
| `cut` | `Vec<String>` | The values that were cut or changed |

As built, the data is encoded when the event is made, in `domain`, so that it is the same bytes on every platform. An event is made
only by `Event::request`, `content`, `answering`, `sent`, `started`, and `stopping`, which apply the lists of headers and the limits
of R5 (FR-003, FR-004): a value cannot get in that the rules leave out. `kind` of `content.resolved` is `post`, `page`, or the slug of
a declared type.

## EventLimits

| Field | Value |
|-------|-------|
| `event` | 16 KB |
| `value` | 4 KB |

## Subscriptions

| Field | Type | Constraints |
|-------|------|-------------|
| `by_event` | `BTreeMap<EventName, Vec<ExtensionId>>` | Ids in the order of full names; made once at startup from the loaded extensions (FR-006) |

`handlers(EventName) -> &[ExtensionId]`; `request_handlers() -> usize` (the `n` of R8); `is_empty()`. Its text is part of
`LoadedExtensions::fingerprint` (FR-008).

## Phase and HostCall

`Phase`: `Start`, `Observe`, `Propose`, `Apply`, `Finalize`, `System`. `HostCall`: `LogWrite`, `EventsRead`.
`Phase::allows(HostCall) -> bool` is the table of R6 (FR-011).

## RequestBudget

| Field | Type | Constraints |
|-------|------|-------------|
| `work` | `u64` | 40,000,000 |
| `time` | `Duration` | 50 ms of processor time |
| `clock` | `Duration` | 1 s by the clock, with every other plugin that the request calls (since AD-158) |

`share(n) -> (u64, Duration)`: `(min(work / n, InvocationLimits::work), min(time / n, InvocationLimits::time))` (FR-014, FR-015).

## Manifest (changed)

| Field | Type | Constraints |
|-------|------|-------------|
| `events` | `BTreeSet<EventName>` | A public field, from the top-level array `events`; only for plugins (`theme-events` otherwise); each needs its capability requested (R2, R3) |

## Capability (changed)

`ObserveRequests` (`observe-requests`), which has no import module: `import_module() -> Option<&'static str>`.

## EntryPoint (changed)

`Event`: export `whispercms_event`, type `(i32, i32) -> ()`.

## Application types (`application::extensions::events`)

| Type | What |
|------|------|
| `Call` (in `extensions::sandbox`) | `{ entry: EntryPoint, event: Option<Event>, work: u64, time: Duration }`, what `Sandbox::run` gets (R8) |
| `Invocation` (changed) | gains `out_of_phase: BTreeMap<HostCall, u64>`: the calls its phase did not allow (R6) |
| `RequestFacts` | method, path, query, headers as received, the moment of admission |
| `AnswerFacts` | status, response headers, the found item if any |
| `SentFacts` | status, bytes written, complete, duration |
| `Observed`, `Proposed`, `Applied` | The phases of one request, holding the implementation's `State`; each is made only from the one before (R7). `Applied` is consumed by `finalize`. |
| `Invoked` (feature 21) | per handler, as built instead of a `DispatchOutcome`: `Completed`, `Failed`, `Quarantined`, `Busy`, counted as the outcomes `completed`, `failed`, `quarantined`, `busy` |
| `LeftOut` | an extension and the subscriptions it does not get, for want of an optional `observe-requests` |
