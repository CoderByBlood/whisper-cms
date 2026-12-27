# Research: Event Bus and Request Phases

Decisions for [plan.md](plan.md). Each has what was chosen, why, and what else was considered.

## R1. Names of events

**Decision**: Six events, each named `family.event`:

| Name | Family | When | Spec |
|------|--------|------|------|
| `request.received` | request | A request passed ingress and is not for the health address | FR-002 |
| `content.resolved` | content | Its address was resolved to an item that visitors see | FR-002 |
| `response.answering` | response | Its status and headers are known, before anything is written | FR-002 (*answering*) |
| `response.sent` | response | It was written, or writing ended | FR-002 (*sent*) |
| `system.started` | system | The server is ready, before it listens | FR-002 |
| `system.stopping` | system | The server was asked to stop and refuses new requests | FR-002 |

**Rationale**: The family is part of the name, so the manifest, the reports, and the metrics say the same, and plugin events (81)
can be added as `plugin-name.event` without a clash.

**Alternatives**: One name per family (`request`, `response`) cannot tell *answering* from *sent*. Numbers are unreadable in manifests.

## R2. Subscriptions in the manifest

**Decision**: A top-level array `events = ["request.received", "system.started"]` in `extension.toml`. `events` leaves the list of
reserved settings of feature 20. Problems: `unknown-event` (with the closest name), `duplicate-event`, `theme-events` (a theme with
events), `events-without-handler` (a name listed, no `whispercms_event` exported), `handler-without-events` (exported, none listed),
and `capability-not-requested` (a request-time event without `observe-requests` among the capabilities).

**Rationale**: The same shape as `capabilities`, checked by the same code paths in `check_package`, so `whisper extension validate`,
`install`, and every load agree (FR-006).

**Alternatives**: A table per event, with options such as a priority, is not needed: order is by name (spec), and an order set by the
administrator belongs to site configuration (26).

## R3. The capability `observe-requests`

**Decision**: A second `Capability`, `ObserveRequests`, named `observe-requests`. Unlike `log` it has no import module: it decides
which subscriptions are registered. `Capability::import_module` becomes an `Option`. Requests and grants work as in feature 21:
required and not granted keeps the plugin from loading (`capability-not-granted`); optional and not granted loads it without its
request-time subscriptions, which the start report names.

**Rationale**: The policy, the reports, and the review of grants (`review_grants`) of feature 21 apply unchanged.

## R4. The host interface 0.3.0

**Decision**:

| Kind | Name | Type | Capability |
|------|------|------|------------|
| export | `whispercms_event` | `(event: i32, length: i32) -> ()` | — |
| import | `whispercms:events` `read` | `(address: i32, capacity: i32) -> i32` | none; only while an event is handled |

`event` is the number of the event (1 to 6, in the order of R1); `length` the bytes of its data. `read` copies the data into the
exported memory at `address` when `capacity` is at least `length`, and returns `length` either way, so a module can ask again with
more room; it returns `-1` outside an event (out of phase, R6). Each byte copied costs the units that `log.write` charges per byte.
The version becomes 0.3.0. As for any 0.x version under Cargo's rules, `^0.2` does not accept it: extensions declare `^0.3`.

**Rationale**: One export keeps the module's shape small and lets the host check it before anything runs. The module asks for the
data into memory it chose, so the host never writes where the module did not ask, and needs no allocator exported by the module.

**Alternatives**: An export per event: six names to keep in step with the manifest for nothing. The host writing into memory that
an exported allocator returns: an extra call into untrusted code for each event, and one more way to fail. A function per field
(`path`, `header`, …): many calls, and a new function for each field later.

## R5. The data of an event

**Decision**: Canonical JSON: UTF-8, keys in a fixed documented order, no spaces, numbers as integers, made by `Event` in `domain`
with a small encoder of its own, so that the limits apply to the very bytes an extension reads. (The plan had `adapter-sandbox`
make it with `serde_json`; doing it in `domain` needs no dependency, and `serde_json` is only a test dependency of `domain`.)
`content.resolved` gives the kind's name: `post`, `page`, or the slug of a declared type.

| Event | Data |
|-------|------|
| `request.received` | `method`, `path`, `query` (or `null`), `headers` (an object, names in lower case, in the order of the list below), `cut` |
| `content.resolved` | `kind` (`post`, `page`, or a declared type), `address`, `cut` |
| `response.answering` | `status`, `headers` (of the response list below), `cut` |
| `response.sent` | `status`, `bytes` (of the body written), `complete` (written to the end), `milliseconds` (from admission to the end), `cut` |
| `system.started`, `system.stopping` | `commit` (the served commit) |

Request headers passed, when present: `accept`, `accept-language`, `content-length`, `content-type`, `if-modified-since`,
`if-none-match`, `origin`, `referer`, `user-agent`. Never: `cookie`, `authorization`, `proxy-authorization`, `forwarded`,
`x-forwarded-for`, `x-real-ip`, or any other. Response headers passed: `cache-control`, `content-length`, `content-type`, `etag`,
`last-modified`, `location`. The visitor's address is in no event.

Limits (FR-004): a value over 4 KB, or what would make the data over 16 KB, is cut at a character; `cut` lists the names of the
values that were cut, such as `["path", "headers.user-agent"]`. A header value that is not visible ASCII is passed with each
other byte replaced by U+FFFD, and named in `cut` too.

**Rationale**: Any language that compiles to WebAssembly can read JSON, and the documentation shows it as it is. Fixed order makes the
bytes the same on every platform (FR-001, SC-004). The SDK (24) reads it for authors.

**Alternatives**: A binary layout of our own: smaller, but every author would write a reader. MessagePack or CBOR: a library in every
module for little gain at 16 KB.

**Note on SC-004**: `milliseconds` of `response.sent` depends on the machine. The plan proposes to say so in SC-004.

## R6. Phases and the host calls each allows

**Decision**: A table in `domain`, `Phase::allows(HostCall) -> bool`:

| Phase | Extension code that runs | Host calls allowed |
|-------|--------------------------|--------------------|
| start | `whispercms_start` | `log.write` |
| observe | none: the host gathers the request, resolves it, and works out the answer | — |
| propose | handlers of `request.received`, `content.resolved`, `response.answering`, in that order | `log.write`, `events.read` |
| apply | none in this version: the theme (25) | — |
| finalize | handlers of `response.sent`, after the response is written | `log.write`, `events.read` |
| system | handlers of `system.started` and `system.stopping` | `log.write`, `events.read` |

A call that its phase does not allow returns `-1`, is counted as `out-of-phase` with the capability metrics of feature 21, and is
logged at most once a minute for each extension, as slowness is (feature 21; denials share the 100 lines a minute of the log). In this version the one such call is `events.read` in
`whispercms_start`.

**Rationale**: The table is data, tested once, and later features add rows (26 adds proposing calls only in propose).

## R7. Order and no re-entry

**Decision**: The application has the phases as types: `Observed` → `Proposed` → `Applied` → `Finalized`, each made only by consuming
the one before, so no phase can be skipped or repeated (FR-009). Handlers of one event run one after another in the order of
`LoadedExtensions::loaded`, which is the order of full names. No host function dispatches anything, so a handler cannot cause another
event (FR-012); the conformance suite checks that every host function of `HostInterface::FUNCTIONS` is in the table of R6 and none
dispatches.

## R8. Budgets

**Decision**: Each request has a budget of 40 million units, about 20 ms on an ordinary machine (feature 21 measured 20 million in
about 10 ms), and 50 ms of time (of processor time since AD-158, 2026-12-27). Its handlers are those registered for `request.received`, `content.resolved`, and
`response.answering`, counted at startup, so the count is the same for every request: `n`. Each handler gets `min(40 M / n, 20 M)`
units and `min(50 ms / n, 100 ms)` of time. Handlers of `response.sent` have a budget of the same size of their own. Handlers of
system events get the limits of one invocation. A handler that is skipped (quarantine, no free place) leaves its share unused, so
that the shares of the others never depend on what happened before.

`Sandbox::run` gets the event and the limits of the call: `run(&module, &Call, &access)` with
`Call { entry, event: Option<EventData>, work, time }`.

**Rationale**: Shares fixed by registration are deterministic and fair: no handler is starved because another came first.

**Alternatives**: A shared pool that each handler draws from until it is empty: later extensions would be the first to go without,
and the result would depend on the others.

## R9. Where the phases run

**Decision**: `application::extensions::events` holds the registry (`Subscriptions`) and `RequestEvents`, which `adapter-http` drives
through the trait `RequestPhases`:

1. `observe(facts)` when the answer is known, in the blocking task that `respond.rs` already uses;
2. `propose`, `apply` right after, in the same task;
3. after the body is written or writing ended, `finalize(sent)` in a blocking task of its own, so the visitor does not wait.

`Answer::NoTheme` gains the found item's kind and address, which `content.resolved` needs. With no subscription, `observe` returns
an empty value and nothing else runs (SC-001).

**Rationale**: The rules stay in `application`; `adapter-http` only says when.

## R10. System events in `whisper serve`

**Decision**: `system.started` is dispatched after the extensions are loaded and the index is ready, before the server listens.
`system.stopping` is dispatched when the stop signal closes the listener, in a blocking task beside the requests that are finishing.

## R11. Telemetry

**Decision**: A span `whisper.extension.dispatch` with `event` and `handlers`. A counter `whisper.extension.handled` by `event` and
`outcome` (`completed`, `failed`, `quarantined`, `busy`), one for each handler a dispatch reached; a counter
`whisper.extension.out_of_phase` by `call`; a histogram `whisper.extension.dispatch.duration` by `event`. A call out of phase is also
logged with the extension's name, at most once a minute for each extension, as slowness is. (The metric name has `_` for `-`: metric names allow no `-`.) Invocations keep their metrics of
feature 21 with `entry = event`. Event data is in none of them (FR-020).

## R12. Tests that prove the success criteria

**Decision**:

- SC-001, SC-002, SC-003: timing tests `events_timing` in `whisper`, against a server with 0 and 20 plugins.
- SC-004: 1,000 generated requests twice against one site, comparing the record of every handler call (event, extension, data),
  on every platform in CI.
- SC-005: a generator of random requests in `testkit` (random headers, among them every forbidden one, and random addresses); a
  million go through the making of `request.received`, and none of the forbidden names or the visitor's address is in the data.
- SC-006: hostile handlers in `testkit`: `events.read` in `whispercms_start`, reading with wrong sizes and addresses, loops, and
  many reads; each is refused or ends only that call.
- SC-007: the example of the documentation is built and run by a test, as in feature 21.
- A benchmark `extensions/dispatch`: one request with 5 handlers that do nothing, counted in instructions.
