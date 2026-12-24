# Implementation Plan: Plugin Events

**Branch**: `081-plugin-events` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/081-plugin-events/spec.md`

## Summary

A plugin declares events in its manifest and emits them through one new host function. WhisperCMS checks each at once, keeps it until the current host event was handled by everyone, and then sends it to the plugins that subscribe (research R1, R5).

- **One level**: a handler of a plugin event cannot emit, and sending never calls itself (R5).
- **The emitter pays**: its subscribers share what it left of its own share, so nobody else gets less and no request takes longer than today's limit (R6).
- **Subscribers name the values they use**, get only those, and are checked against the installed emitter before a server answers (R2, R4).
- **`emit-events`** is needed to emit, and `observe-requests` to receive anything during a request (R7). Subscribers may propose as any handler (R8).
- **Typed in both SDKs**: from the code in Rust, from `package.json` in AssemblyScript (R10, R11). Decimals arrive exactly, for which two readers of numbers are corrected (R9).

The host interface becomes 0.3.3; plugins made before keep working (R13).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only but for the SDK's reviewed bridge (Principle XIV); functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: none new. The feature `float_roundtrip` of `serde_json`, which the project has, is switched on.

**Storage**: none.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 26 (Complexity Tracking).

| What | How |
|------|-----|
| Declarations, matching, emissions | `domain`: each type, limit, refusal, and mismatch; property tests: what is emitted and read again is the same, and `fits` holds exactly when every emission can be given to the subscriber |
| Hostile plugins (SC-005) | a million random emissions in a release build; a smaller number in the normal run |
| Order, one level, parts, who receives (SC-006) | `application`, with fakes: every combination of grants and host events; plugins that need each other |
| Together | `whisper`: serve, validate, install, build, test; the four pairs of languages with every type and limit (SC-009); SC-004 by comparing with a log written in the test; SC-007 with one site for each mismatch |
| Speed | timing tests `plugin_events_timing` for SC-001 to SC-003; benchmarks `extensions/emit` and `extensions/dispatch`, which exists |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-sandbox` still build for mobile.

**Project Type**: changed: `domain`, `application`, `adapter-sandbox`, `adapter-config`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`. No new crate.

**Performance Goals**: within 2 % without plugin events (SC-001); at most 3 ms more with 20 subscribers (SC-002).

**Constraints**: model-free request path (VI); the handlers' budget of feature 22 stays; one level.

**Scale/Scope**: 50 events for each plugin, 50 values each, 16 emitted by a handler, 16 KB each.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | DX: plugins build on each other. **Safety** is protected: a grant to emit, `observe-requests` to receive, checked copies of named values, one level. **Performance** is protected: the emitter pays from its own share; SC-001 to SC-003 are timing tests. UX is unchanged. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports are generic. Without a plugin that emits, nothing is collected or sent. A new benchmark, and the existing ones must not get slower. |
| 3 | Crates added or changed, circle of each, edges inward | I | No crate and no edge is added. Rules in `domain::plugin_event`, use case in `application::extensions`, adapters outside. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None new to the project; one more feature of `serde_json`, and `adapter-toolchain` uses `serde` directly, which it had through `serde_json`. |
| 6 | Data stores | IV | N/A. |
| 7 | Extension write paths | V | None. An event persists nothing. |
| 8 | No model on the request path | VI | Yes. `application::extensions::emitting` becomes a root in `request-path.toml`. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: plugins stay in the sandbox and reach each other only through WhisperCMS, which checks and copies; uses without a grant are denied and logged. IX.4: no secret is passed. IX.5: emitting is a typed command, and receiving a typed event. IX.6: unchanged; themes take no part. IX.7: declarations and subscriptions are read and matched at the start. IX.8: a failed handler loses only its own events; using up a part given by another plugin is nobody's failure. IX.9: `emit-events` is part of the policy. IX.10: declarations are in the signed package. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: the manifest's new tables are validated and in the installed package. |
| 11 | Deterministic, no global mutable state | XI | Yes. Order, parts of work, and receivers are fixed; subscriptions are part of the fingerprint. No dispatch inside another, and no loop (XI.4). As before, only running out of time depends on the machine. |
| 12 | Administration local-first | XII | N/A for clients; everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Yes: [configuration.md](contracts/configuration.md), *Telemetry*. No values are recorded. |
| 14 | New `unsafe` | XIV | Only one more import in the SDK's bridge (Unsafe Register). |
| 15 | Pure logic, no panics, documented | XV | Yes. Checking, matching, parts, and order are pure. An unchecked emission cannot be made. |
| 16 | Contracts and their tests | XVI | Below. No port is new; the changed ones extend their fakes and suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two deviations of features 24 to 26 cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms and how each is built and tested | XVIII | Everything on macOS, Windows, and Linux in CI; mobile builds of the three crates above. |
| 19 | Within core scope | Scope | Yes: the core gives the mechanism, and shops and the like remain extensions. |
| 20 | Quality targets affected | Targets | Request latency, isolation, determinism, optional features, extension API: each by a test named above. |
| 21 | Merge gates switched on / not applicable | Gates | None is new. **Extended**: `source-rules` (request path, exported symbols of the SDK), `benchmarks`, `timing`, `tests`. **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (host interface, manifest), 06 (6.3 with its delivery flow), 08 (events, extensions), 09 (AD-102 to AD-104), 10 (S-19, P-23), 11 (R-32; TD-51 extended), 12 (plugin event, emitter, subscriber). |

**New decisions**:

- **AD-102**: Plugin events are commands, sent after the current dispatch, one level deep.
- **AD-103**: A subscription names the values it uses, and is matched by them, not by versions.
- **AD-104**: The emitter pays for its subscribers from its own share.

**New risk**: **R-32**: plugins come to depend on each other, so that removing or updating one stops another. Lessened by optional subscriptions, the check before a server answers, and the notice when a new version of an emitter is installed.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| Host interface 0.3.3 | domain, adapter-sandbox | host function, event | [host-interface.md](contracts/host-interface.md) |
| Manifest, policy, reports, telemetry | whisper, application | configuration, CLI | [configuration.md](contracts/configuration.md) |
| `plugin_event::*` | domain | types, fns | [data-model.md](data-model.md) |
| `Surroundings`, `Sandbox`, `Toolchain` (changed); `matching::settle` | application | port traits, fn | [library-api.md](contracts/library-api.md) |
| `event!`, `plugin!`, `Host::emit`; generated classes | sdk, sdk/assemblyscript | public API | [sdk.md](contracts/sdk.md) |
| Plugin events in test files | whisper, sdk-test | file format | [test-file.md](contracts/test-file.md) |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | one more import in its `unsafe extern "C"` blocks, and its call | a module reaches the host only through imports (XIV.1, FFI) | the entry of feature 24; `wasm32` only, so tested by built modules |

## Project Structure

### Documentation (this feature)

```text
specs/081-plugin-events/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/{host-interface,configuration,library-api,sdk,test-file}.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml               # float_roundtrip
crates/
├── domain/src/
│   ├── plugin_event.rs, plugin_event/{name,shape,emission,refusal}.rs (new)
│   └── extension/{capability,phase,interface,manifest,events,health,project,trial,version}.rs
├── application/src/
│   ├── extensions/{emitting,matching}.rs (new)
│   ├── extensions/{events,sandbox,invoke,manifest,check,review,load,install,build,trial}.rs
│   └── proposals/{collect,trace}.rs, telemetry/catalogue.rs
├── adapter-sandbox/src/{host,events (new)}.rs
├── adapter-config/src/test_file.rs
├── adapter-toolchain/src/{module,assemblyscript,assemblyscript_events (new)}.rs
├── sdk/src/plugin_event.rs (new), dispatch.rs, host.rs, plugin.rs, recorder.rs, section.rs, wasm.rs; sdk-test/src/
├── testkit/src/{fakes,conformance}/
├── xtask/request-path.toml
└── whisper/src/{serve,validate}.rs, extension/; tests/it/plugin_events_*.rs (new), tests/benchmarks/
sdk/assemblyscript/assembly/{plugin-events,number (new),entry,events,host,index,theme}.ts
docs/  guide/{extensions,policy,usage}.md, changelog.md, schemas/, flows/, arc42/
```

**Structure Decision**: No crate is added. The rules are in `domain::plugin_event`, apart from `domain::extension::events`, which has what WhisperCMS itself tells.

## Spec Changes (approved and applied 2026-12-22)

1. **Declarations in AssemblyScript** (FR-023): the build takes them from `package.json` and writes the typed classes from it, instead of reading them from the code. AssemblyScript cannot list the fields of a class. In Rust they come from the code, as the spec says.
2. **When the part is too small** (FR-019): the least amount is decided for all calls that one handler's events cause, so either all are made or none. This keeps the result independent of what earlier subscribers used.
3. **Installing before the emitter** (FR-006): `install` reports a required subscription without a match as a notice and installs, so that plugins can be installed in any order. `whisper validate` reports it as a problem, and a server does not load the plugin.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | The new import runs only inside a module. Contract tests run it through built plugins on every platform, but `llvm-cov` cannot measure it (TD-51, as in features 24 to 26) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | The new functions of the AssemblyScript SDK are not Rust, and no maintained coverage tool exists for it. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |
