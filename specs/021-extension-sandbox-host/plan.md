# Implementation Plan: Extension Sandbox Host

**Branch**: `021-extension-sandbox-host` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/021-extension-sandbox-host/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

A new runtime adapter, `adapter-sandbox`, runs modules with the interpreter Wasmi (research R1), each invocation in a new instance with counted work, limited memory, and a limit in time (R3 to R5). What a module may import is decided by the capabilities that its manifest requests, and checked before it runs (R6);
what it gets is decided by a new kind of policy file (R7). At a start, `load_installed` checks, prepares, and tries each extension once (R11). `invoke` is the one way to run an extension afterwards, and applies quarantine, a pure state machine in `domain` (R10). Nothing but the start invokes extensions until feature 22.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `wasmi`; `wasmparser` in an older version. For tests `wat`, `wasm-smith`, and `arbitrary`. See the register.

**Storage**: Git, as files of the site repository. Quarantine is state of the running server and is not stored.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: `Access`, `HostInterface::check`, `Health`, and `Voice`, the last two with property tests of their laws.
- `application`: `load_installed`, `invoke`, and `review_grants` with fakes; manifest and policy file by every reason.
- `adapter-sandbox`: conformance suite; every attacker of R12; 200 random modules; fixed results and units on all platforms.
- `whisper`: the commands, `validate`, and `serve` end to end with signed packages; the example of the documentation; timing tests for SC-002 to SC-007; a benchmark `extensions/invoke`.

**Target Platform**: server on macOS, Windows, Linux. `adapter-sandbox` also builds for mobile.

**Project Type**: `domain`, `application`, adapters `adapter-sandbox` (new), `adapter-wasm`, binary `whisper`.

**Performance Goals**: an invocation that does nothing under 0.1 ms (measured 0.002 to 0.05); a start under 1 s with 20 extensions of 1 MB (expected 5 ms more than today); requests p95 under 50 ms under attack (SC-004).

**Constraints**: 16 MB for an instance, 256 MB for all; 100 ms and 20 million units for an invocation; no code made at run time on any platform.

**Scale/Scope**: tens of extensions for each site; 16 invocations at once.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety, the highest. An interpreter is 5 to 6 times slower than compiled code; safety and start time outweigh that, and SC-004 bounds the effect on requests. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Static dispatch: the engine's module is an associated type. A site without extensions makes no engine. Benchmark `extensions/invoke`; timing tests for SC-005 to SC-007. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-sandbox` (adapter; depends on `application`, `domain`). Changed: `domain`; `application`; `adapter-wasm`; `testkit`; `whisper`. No edge between adapters. |
| 4 | New `dyn` uses | II | None of ours. |
| 5 | New dependencies | III | `wasmi`; for tests `wat`, `wasm-smith`, `arbitrary`. See the register. |
| 6 | Data stores | IV | None. |
| 7 | Extension write paths | V | None: an extension can write only log lines. Proposals come with feature 58. |
| 8 | No model on the request path | VI | Yes: no model anywhere; the host interface has one function. |
| 9 | Trust boundaries and capabilities | IX | The sandbox is the boundary. IX.1 to IX.3: memory, work, and time are bounded, and nothing can be reached but requested *and* granted capabilities, checked on load and logged. IX.4: no secret is in reach. IX.5: the only call in this feature is the start, a typed event of the system made before the server listens; no request and no core logic calls an extension inline, and feature 22 puts the event bus in front of `invoke`. IX.7: loaded only at a start. IX.8: a failure ends one invocation and is logged; quarantine after 5 in a minute is how "quarantined" is read (spec, Clarifications; AD-080). IX.9: grants are part of the policy. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: requests and grants are versioned and validated. |
| 11 | Deterministic, no global mutable state | XI | Yes: the same module and input give the same result and units (R3). Two things depend on the moment, and are reported: the limit in time, and quarantine. State is held by an adapter value, not globally. |
| 12 | Administration local-first | XII | Yes. Grants are reviewed and committed like any policy (XII.3). |
| 13 | Tracing, typed errors, containment | XIII | Yes: a span for each invocation, five metrics, typed endings. |
| 14 | New `unsafe` | XIV | None in our crates. `wasmi` uses `unsafe` inside (R1). |
| 15 | Pure logic, no panics, documented | XV | Yes: access, misuse, quarantine, and allowance are pure functions. |
| 16 | Contracts and their tests | XVI | contracts/. New ports `Sandbox` and `ExtensionStates`, each with a fake and a conformance suite; `ModuleReader` changed. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. The limits are arguments of the adapter, so that tests reach each ending quickly on every platform. |
| 18 | Platforms and how each is built and tested | XVIII | Server crates tested on macOS, Windows, and Linux in CI. `adapter-sandbox` joins the crates built for mobile; no JIT anywhere (XVIII.4). |
| 19 | Within core scope | Scope | Yes: the extension runtime is named by the constitution. |
| 20 | Quality targets affected | Targets | Extension isolation (attackers, fuzzing), startup, request latency, idle footprint, optional features, extension API (0 panics), scenarios S-01 and P-02. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** sandbox fuzz and penetration tests. **Extended:** timing tests, benchmarks, dependency graph (`wasmi` not in the core), mobile builds. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 04 (interpreter on every platform); 05 (extension host, capability manifests, budgets, quarantine); 06 (start step, invocation; startup diagram); 08 (limits, grants, containment, metrics); 09 (AD-076 changed; AD-077 to AD-080); 10 (S-01, P-02, P-03 made exact); 11 (risks and debts below); 12 (glossary: Capability, Grant, Quarantine, Invocation). |

New decisions: **AD-077** extensions run in an interpreter, Wasmi, on every platform; **AD-078** work is counted by instruction, and time is a second limit; **AD-079** a capability is an import module, requested in the manifest as required or optional, and granted by name in the policy;
**AD-080** quarantine begins with repeated failures and ends by a trial.

New risk: **a flaw in the engine opens the sandbox** (R1). New technical debt: **TD-44** limits are fixed and cannot be set by a site; **TD-45** there is no kit for writing extensions in Rust or other languages. TD-43 is settled: checker and engine have one version, and have to move together.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `Capability`, `Requests`, `Access`, `ModuleShape`, `HostInterface::check`, `InvocationLimits`, `Ending`, `Health`, `Voice` | domain | types | data-model.md |
| `PolicySet::with_grants`, `granted` | domain | fn | contracts/library-api.md |
| `Sandbox`, `ExtensionStates` (new), `ModuleReader` (changed) | application | port traits | contracts/library-api.md |
| `load_installed`, `invoke`, `review_grants` (new); `check_package`, `start`, `StartPorts`, `Started` (changed) | application | fn, types | contracts/library-api.md |
| `extension.toml` `[capabilities]`, `policy/grants.toml` | application | file formats | research.md R7, data-model.md |
| Host interface 0.2.0 | adapter-sandbox | WebAssembly | contracts/host-interface.md |
| `whisper extension validate`, `install`; `whisper validate` and `serve` (output extended) | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `wasmi` 2.0.6 (`std`, `validate`, `memory64`, `auto-dispatch`, `deterministic`) | adapter-sandbox | Run modules | Research R1. MIT or Apache-2.0. Adds `wasmi_core`, `wasmi_ir`, `wasmi_collections`, `spin`, `libm` |
| `wasmparser` 0.228 (was 0.264) | adapter-wasm | Check modules | The version that `wasmi` uses (R2) |
| `wat` 1.228.0 | testkit | Hostile modules and the example in text form | Bytecode Alliance; Apache-2.0 or MIT; tests only |
| `wasm-smith` 0.228 (`wasmparser`) | testkit | Random valid modules | Bytecode Alliance, made for fuzzing engines; tests only. Of the release that `wasmi` uses, as a newer one brings a second `wasmparser` |
| `arbitrary` 1.5 | testkit | Gives `wasm-smith` its random bytes | It is in `wasm-smith`'s interface; tests only |

To be confirmed by `cargo deny` in the first task. No new licence is expected.

## Project Structure

### Documentation (this feature)

```text
specs/021-extension-sandbox-host/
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
├── domain/
│   ├── src/extension/{capability,access,interface,limits,health,voice}.rs (new), src/extension/manifest.rs
│   └── src/policy/grants.rs (new), src/policy/{set,fingerprint}.rs
├── application/
│   ├── src/extensions/{sandbox,load,invoke,review}.rs (new), src/extensions/{check,installed,manifest,ports}.rs
│   └── src/policy/{schema,validate}.rs, src/configuration/problem.rs, src/serving/start.rs, src/telemetry/catalogue.rs
├── adapter-sandbox/ (new): src/{lib,engine,host,places,states}.rs, tests/it/
├── adapter-wasm/src/{lib,work}.rs
├── testkit/src/attackers.rs, src/{fakes,conformance}/{sandbox,extension_states}.rs (new), src/packages.rs
├── whisper/
│   ├── src/extension/{validate,install,report}.rs, src/{validate,serve}.rs
│   └── tests/it/{sandbox,sandbox_timing}.rs (new), tests/benchmarks/extensions.rs
└── xtask/banned-core-crates.toml
docs/
├── extensions.md, policy.md, usage.md, observability.md, engineering-standards.md, changelog.md, features.md, schemas/
├── flows/WhisperCMS-Flow-Server-Startup.puml, workspace.dsl
└── arc42/04–12
```

**Structure Decision**: One new crate. `adapter-wasm` stays apart: it checks modules where nothing is run, as in `whisper extension validate`.

## Complexity Tracking

No deviation from the constitution.

**Spec wording changed by this plan**. Approved with it on 2026-12-20 and applied to spec.md:

1. SC-005: an idle server without extensions stays under 50 MB, and each loaded extension adds at most 1.5 times the size of its module and 100 KB. 50 MB with 20 modules of 1 MB cannot be reached, as 20 MB of modules stay loaded (R5). The same sentence in feature 20's SC-008 is marked as replaced.
2. FR-012, and feature 20's FR-001: modules with vector instructions are refused (R2).
3. The edge case "A module whose mere loading runs code", and FR-012: such a module is refused, and is told to export the function instead (R2, R4).
4. FR-006: an instance also has at most one memory and 50,000 table entries (R5).
5. FR-027: the limits are 1,000 bytes for a line, 20 lines for an invocation, and 100 lines a minute for an extension (R9).
6. FR-026: an invocation that uses more than half of its work or time is logged, at most once a minute, as metrics cannot name extensions (R13).
7. FR-003: nothing is passed to an extension yet; limits for that direction come with events (22) (R6).
