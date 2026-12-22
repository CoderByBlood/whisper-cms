# Implementation Plan: Event Bus and Request Phases

**Branch**: `022-event-bus-phases` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/022-event-bus-phases/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Six typed events (research R1) are defined in `domain`, with their data, its limits, and the lists of headers that may be passed
(R5); the phases and the host calls each allows are a table there too (R6). Plugins subscribe in the manifest (R2); request-time events
need the new capability `observe-requests` (R3). At a start, the loaded extensions' subscriptions are registered once (R9). For each
request, `adapter-http` drives the phases of `application::extensions::events`: observe, propose, apply, finalize, each a type made
only from the one before (R7). Handlers fetch their event as canonical JSON through `whispercms:events.read`, the one new import of
host interface 0.3.0 (R4), and share a fixed budget for each request (R8). `whisper serve` dispatches `system.started` and
`system.stopping` (R10). Handlers cannot yet change a response: that is response proposals (26).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional
style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: none new. `serde_json`, already in the workspace, becomes a dependency of `adapter-sandbox` (R5).

**Storage**: none. Subscriptions are state of a running server, made at its start.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: `EventName`, `EventData` (lists and limits, property tests for every header and size), `Phase::allows`, `RequestBudget`,
  `Subscriptions`.
- `application`: the manifest's `events` by every problem; `check_package`; `subscriptions`; `EventBus` with fakes: order, phases,
  shares, skipped handlers, failures and quarantine, no subscriptions; `invoke` with `Call`.
- `adapter-sandbox`: conformance suite extended (events, `read`, out of phase, limits of a call); hostile handlers.
- `adapter-http`: the phases are driven for every kind of answer, never for the health address or a refused request; *sent* after
  the body, also when writing ends early.
- `whisper`: commands and `serve` end to end with signed packages; the example of the documentation; timing tests `events_timing`
  for SC-001 to SC-003; the determinism test of SC-004; a benchmark `extensions/dispatch`.

**Target Platform**: server on macOS, Windows, Linux. The rules in `domain` and `application` build for mobile as before.

**Project Type**: `domain`, `application`, adapters `adapter-sandbox`, `adapter-wasm`, `adapter-http`, binary `whisper`.

**Performance Goals**: a site without subscriptions within 2 % of today (SC-001); 20 handlers that do nothing add at most 2 ms at the
95th percentile (SC-002; an invocation that does nothing takes 2 to 50 µs); handlers never add more than 50 ms (SC-003).

**Constraints**: 40 million units and 50 ms for the handlers of a request; event data 16 KB, each value 4 KB.

**Scale/Scope**: tens of extensions; each request dispatches at most three events before its answer, and one after.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan
is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety, the highest: extensions take part only through typed events with data that excludes personal data and credentials. Performance is bounded by the request budget (SC-002, SC-003); a site without subscriptions pays nothing (SC-001). |
| 2 | Evidence that new abstractions are zero-cost | VIII | Static dispatch: `RequestPhases` is a generic of `adapter-http`'s site, and the phases are types without boxes. No subscriptions, no work (SC-001). Benchmark `extensions/dispatch`; timing tests `events_timing`. |
| 3 | Crates added or changed, circle of each, edges inward | I | None added. Changed: `domain`; `application`; `adapter-sandbox` (adds `serde_json`); `adapter-wasm`; `adapter-http`; `testkit`; `whisper`. No edge between adapters. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None new to the workspace. `serde_json` for `adapter-sandbox`. |
| 6 | Data stores | IV | None. |
| 7 | Extension write paths | V | None: handlers can write log lines only. |
| 8 | No model on the request path | VI | Yes: no host call reaches a model; the invariant tests of feature 18 cover the new path. |
| 9 | Trust boundaries and capabilities | IX | IX.3: request-time events need `observe-requests`, requested and granted, checked on load and logged. IX.4: no secret, cookie, or credential is in any event. IX.5: core code never calls extension code inline: it dispatches typed events through the bus, in phases, under budgets. IX.6: plugins only; themes are refused events. IX.7: subscriptions registered only at a start. IX.8: a failing handler ends only its call and counts towards quarantine. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: subscriptions and grants are versioned and validated. |
| 11 | Deterministic, no global mutable state | XI | Yes: the order of events and handlers is fixed, and shares depend only on registration (R8). XI.4: phases are types; no host call dispatches. The data is the same for the same request, except the time that *sent* reports. |
| 12 | Administration local-first | XII | Yes. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a span per dispatch, counters, typed outcomes (R11). |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: names, data, limits, phases, and shares are pure functions in `domain`. |
| 16 | Contracts and their tests | XVI | contracts/. `Sandbox::run` changes, with its fake and conformance suite; `RequestPhases` is new, tested through `EventBus` and with a fake in `testkit` for `adapter-http`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. |
| 18 | Platforms and how each is built and tested | XVIII | Server crates tested on macOS, Windows, and Linux in CI; the determinism test runs on each. |
| 19 | Within core scope | Scope | Yes: the event bus is named by the constitution (IX.5, XI.4). |
| 20 | Quality targets affected | Targets | Request latency, determinism, extension isolation, optional features, extension API; scenarios S-01 and P-02. |
| 21 | Merge gates switched on / not applicable | Gates | **Extended:** timing tests (`events_timing`), benchmarks (`extensions/dispatch`), sandbox penetration tests (hostile handlers). **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, allowlists, source rules, deny, audit, mobile builds, dependency graph, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (event bus, phases, host services); 06 (request flow steps 3, 6, 7; ready and stopping; delivery and startup diagrams); 08 (event data and privacy, budgets); 09 (AD-081 to AD-083); 10 (P-02; new P-18); 11 (risk and debt below); 12 (glossary: Event, Subscription, Handler, Phase, Dispatch). |

New decisions: **AD-081** request handling runs in four phases that are types, and handlers of one request share a budget in equal,
fixed shares; **AD-082** handlers fetch their event as canonical JSON through one host call, and the host writes nowhere it was not
asked; **AD-083** request-time events need `observe-requests`, and pass only listed headers, never cookies, credentials, or the visitor's
address.

New risk **R-27**: headers that are passed, such as `referer` and `user-agent`, tell an extension something about a visitor; with an
outbound network grant (28) it could send them away. Mitigated by the grant, which the administrator reviews, and by R-22. New
technical debt **TD-47**: the order of handlers is by name until 26.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `EventName`, `Event`, `EventData`, `EventLimits`, `Phase`, `HostCall`, `RequestBudget`, `Subscriptions` | domain | types | data-model.md, contracts/library-api.md |
| `Capability::ObserveRequests`, `EntryPoint::Event`, `Manifest::events` (changed) | domain | types | data-model.md |
| `Sandbox::run` (changed), `Call`, `invoke` (changed) | application | port, fn | contracts/library-api.md |
| `subscriptions`, `RequestPhases`, `EventBus`, `Answer::NoTheme` (changed) | application | fn, trait, types | contracts/library-api.md |
| `extension.toml` `events` | application | file format | research R2 |
| Host interface 0.3.0 | adapter-sandbox | WebAssembly | contracts/host-interface.md |
| `whisper extension validate`, `install`, `validate`, `serve` (output extended) | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `serde_json` (workspace) | domain, tests only | Reads events' JSON in tests | Already in the workspace; the JSON itself is made by `domain` (research R5) |

## Project Structure

### Documentation (this feature)

```text
specs/022-event-bus-phases/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/{library-api,host-interface,whisper-cli}.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/extension/{events,phase}.rs (new), src/extension/{capability,interface,manifest,version}.rs
├── application/
│   ├── src/extensions/events.rs (new), src/extensions/{sandbox,invoke,load,check,manifest,review}.rs
│   └── src/serving/{answer,ports}.rs, src/configuration/problem.rs, src/telemetry/catalogue.rs
├── adapter-sandbox/src/{engine,host}.rs
├── adapter-wasm/src/shape.rs
├── adapter-http/src/{respond,stream,server}.rs
├── testkit/src/{attackers,random_requests}.rs, src/{fakes,conformance}/sandbox.rs, src/fakes/request_phases.rs (new)
└── whisper/
    ├── src/extension/{validate,install,report}.rs, src/{validate,serve}.rs
    └── tests/it/{events,events_timing}.rs (new), tests/benchmarks/extensions.rs
docs/
├── extensions.md, usage.md, observability.md, changelog.md, schemas/
├── flows/WhisperCMS-Flow-Server-{Startup,Delivery}.puml, workspace.dsl
└── arc42/05, 06, 08–12
```

**Structure Decision**: No new crate. The bus's rules are in `domain` and `application`, as arc42 05 places them; the sandbox only
carries events; `adapter-http` only says when each phase begins.

## Proposed Spec Change

1. **SC-004**: "with the same data" becomes "with the same data, except the time that *sent* reports", since how long a request took
   depends on the machine (R5).

## Complexity Tracking

No deviations.
