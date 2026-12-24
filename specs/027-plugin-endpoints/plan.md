# Implementation Plan: Plugin Endpoints

**Branch**: `027-plugin-endpoints` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/027-plugin-endpoints/spec.md`

## Summary

A plugin declares endpoints in its manifest. At the start, WhisperCMS registers those that the site grants in a fixed table, which ingress looks up after all its other checks (research R3, R4).

- **The message first**: it is read in full, within limits of size, time, and memory, before a thread or a place is taken (R5).
- **The proof next**: `domain` checks signatures and tokens in constant time, and only a proven message can make a call (R8). Secrets come from the secrets store at the start and never reach a plugin (R10).
- **Then the plugin**: by the event bus, in a sandbox apart from events and themes, on at most half of the processors (R6, R7).
- **A checked answer**: statuses, types, and headers from short lists, with headers that stop browsers from running anything in it (R11).
- **Both SDKs and test files** offer all of it, signing included (R12).

The host interface becomes 0.3.4; plugins made before keep working (R13). `README.md` is corrected (FR-029).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only but for the SDK's reviewed bridge (Principle XIV); functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: `hmac` 0.13 for `domain`, which is in the lock file already (R9).

**Storage**: none new. Secrets are read from the store of feature 06.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 26 and 81 (Complexity Tracking).

| What | How |
|------|-----|
| Declarations, table, answers, proofs, names of secrets | `domain`: each rule and refusal; property tests: no address has two owners, different plugins never share a secret's name, what `sign` makes is right and any changed bit is wrong |
| Proofs of real services (SC-010) | the examples that GitHub and Slack publish; for the others see Spec Changes 4 |
| Hostile answers and proofs (SC-004, SC-010) | a million of each in a release build; fewer in the normal run |
| Messages (SC-005) | `adapter-http`: every size from nothing to the limit, in pieces, slow, without a length, cut off, `Expect`, HTTP/1.1 and HTTP/2; the same bytes on three platforms |
| Order, grants, budgets, quarantine | `application`, with fakes |
| Together (SC-006, SC-007, SC-009) | `whisper`: serve, validate, install, build, test; the same endpoints in both languages; a site with and without the grant, compared byte by byte |
| Speed | timing tests `endpoints_timing` for SC-001 to SC-003; benchmarks `serving/endpoint` and `extensions/endpoint` |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-sandbox` still build for mobile.

**Project Type**: changed: `domain`, `application`, `adapter-http`, `adapter-sandbox`, `adapter-config`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`. No new crate.

**Performance Goals**: within 2 % without endpoints (SC-001); 95 % under 50 ms with 50 callers (SC-002), and for pages while 100 hostile callers send (SC-003).

**Constraints**: model-free request path (VI); one invocation's limits; 64 MiB for all messages, 4 MiB for one caller.

**Scale/Scope**: 50 endpoints for each plugin, messages and answers up to 1 MiB.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **Safety** first: a grant, whole and limited messages, proofs checked by the server, and answers that cannot act as the site. **Performance** is protected: messages wait without threads, and endpoints have places of their own; SC-001 to SC-003 are timing tests. DX: both SDKs and test files. UX is unchanged for visitors. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports stay generic. A request that is not below `/_whisper/` costs one comparison. New benchmarks, and the existing ones must not get slower. |
| 3 | Crates added or changed, circle of each, edges inward | I | No crate and no edge between crates is added. Rules in `domain::{endpoint, proof}`, use case in `application::extensions`, adapters outside; only the binary joins secrets and bus. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `hmac`, direct in `domain`: maintained by RustCrypto, pure Rust, in the lock file already. Register below. |
| 6 | Data stores | IV | N/A: nothing is stored. |
| 7 | Extension write paths | V | None. An endpoint changes nothing that persists (V.2); that comes with 58. |
| 8 | No model on the request path | VI | Yes. `application::extensions::endpoints` becomes a root in `request-path.toml`. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: endpoints run in the sandbox, only with `serve-endpoints`, and get no caller's address or credentials. IX.4: secrets stay in the server; a plugin cannot name another's, and gets neither secret nor proof. IX.5: request and answer are typed and checked. IX.6: no HTML, so pages stay the theme's. IX.7: declarations are validated and registered at the start. IX.8: a failure ends one invocation and counts towards quarantine. IX.9: the grant is part of the policy. IX.10: declarations are in the signed package. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: declarations are in the installed package. Secrets are never in Git. |
| 11 | Deterministic, no global mutable state | XI | Yes. The table is fixed and does not depend on order; it is part of the fingerprint. As before, only running out of time or places depends on the machine. |
| 12 | Administration local-first | XII | Yes: secrets are set by a local command, and an endpoint is no way to administer. |
| 13 | Tracing, typed errors, containment | XIII | Yes: [configuration.md](contracts/configuration.md), *Telemetry*. No value of a request, secret, or proof is recorded. |
| 14 | New `unsafe` | XIV | Only three more imports and one export in the SDK's bridge (Unsafe Register). |
| 15 | Pure logic, no panics, documented | XV | Yes. Finding, proving, and checking answers are pure. An unproven call cannot be made. |
| 16 | Contracts and their tests | XVI | Below. No port is new; the changed ones extend their fakes and suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms and how each is built and tested | XVIII | Everything on macOS, Windows, and Linux in CI; mobile builds of the three crates above. |
| 19 | Within core scope | Scope | Yes: the core gives addresses, checks, and limits; what an endpoint does is a plugin's. |
| 20 | Quality targets affected | Targets | Request latency, isolation, determinism, optional features, extension API: each by a test named above. |
| 21 | Merge gates switched on / not applicable | Gates | None is new. **Extended**: `source-rules` (request path, exported symbols and lists of the SDKs), `benchmarks`, `timing`, `tests`. **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 03 (services as callers), 05 (host interface, manifest, ingress), 06 (a new flow, *a call to an endpoint*), 08 (extensions, security, secrets), 09 (AD-105 to AD-108), 10 (S-20), 11 (R-33; TD-51 extended), 12 (endpoint, caller, message, proof). |

**New decisions**:

- **AD-105**: Endpoints have one fixed place for each plugin, below `/_whisper/plugins/`, where nothing else can be.
- **AD-106**: A message is read in full before anything of it runs.
- **AD-107**: WhisperCMS checks who sent a message; plugins never hold secrets.
- **AD-108**: Endpoints cannot answer with anything that can act as a part of the site.

**New risk**: **R-33**: anybody on the internet can start a plugin's code. Lessened by the grant, proofs, places and limits of their own, quarantine, and reports that name every open address.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| HTTP | adapter-http | addresses, statuses, lists | [http.md](contracts/http.md) |
| Host interface 0.3.4 | domain, adapter-sandbox | host functions, export | [host-interface.md](contracts/host-interface.md) |
| Manifest, secrets, policy, reports, telemetry | whisper, application | configuration, CLI | [configuration.md](contracts/configuration.md) |
| `endpoint::*`, `proof::*` | domain | types, fns | [data-model.md](data-model.md) |
| `Surroundings`, `Sandbox`, `Toolchain`, `RequestPhases` (changed) | application | port traits | [library-api.md](contracts/library-api.md) |
| `endpoint!`, `plugin!`, `Answer`; AssemblyScript | sdk, sdk/assemblyscript | public API | [sdk.md](contracts/sdk.md) |
| Calls in test files | whisper, sdk-test | file format | [test-file.md](contracts/test-file.md) |

## Dependency Register

| Crate | Used by | Why | License, upkeep |
|-------|---------|-----|-----------------|
| `hmac` 0.13 | `domain` | signatures and their comparison in constant time (R9) | MIT or Apache-2.0; RustCrypto, as `sha2` |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | three more imports in its `unsafe extern "C"` blocks, and their calls | a module reaches the host only through imports (XIV.1, FFI) | the entry of feature 24; `wasm32` only, so tested by built modules |
| `crates/sdk/src/plugin.rs` | one more `#[unsafe(no_mangle)]` export that `plugin!` writes | the host finds a function only by its exported name | as the two exports there already |

## Project Structure

### Documentation (this feature)

```text
specs/027-plugin-endpoints/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/{http,host-interface,configuration,library-api,sdk,test-file}.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml               # hmac
README.md                # FR-029
crates/
├── domain/src/
│   ├── endpoint.rs, endpoint/{name,path,declared,table,request,answer}.rs (new)
│   ├── proof.rs, proof/{form,check,sign}.rs (new)
│   ├── address/{path,pattern (from theme)}.rs, theme/pattern.rs, secrets/name.rs
│   └── extension/{capability,phase,interface,manifest,project,trial,version}.rs
├── application/src/
│   ├── extensions/endpoints.rs (new)
│   ├── extensions/{events,emitting,sandbox,invoke,manifest,check,review,load,install,build,trial}.rs
│   └── secrets/use_cases.rs, serving/start.rs, telemetry/catalogue.rs
├── adapter-http/src/{endpoint,message (new)}.rs, ingress.rs, ingress/check.rs, respond.rs, budget.rs, pages.rs, server.rs
├── adapter-sandbox/src/{engine,host,endpoint (new)}.rs
├── adapter-config/src/test_file.rs
├── adapter-toolchain/src/{module,declared,assemblyscript}.rs
├── sdk/src/{endpoint,answer (new)}.rs, dispatch.rs, host.rs, plugin.rs, recorder.rs, section.rs, wasm.rs; sdk-test/src/
├── testkit/src/{fakes,conformance}/
├── xtask/request-path.toml
└── whisper/src/{serve,validate}.rs, extension/; tests/it/endpoints_*.rs (new), tests/benchmarks/
sdk/assemblyscript/assembly/{endpoint (new),entry,host,index}.ts
docs/  guide/{extensions,policy,secrets,usage}.md, changelog.md, schemas/, flows/, arc42/
```

**Structure Decision**: No crate is added. Proofs are a module of `domain` of their own, because servers and test files must judge alike.

## Spec Changes (approved and applied 2026-12-23)

1. **Addresses below `/_whisper/` that do not exist** (FR-007, FR-008): they get a plain 404 of the server's own for every method, and no plugin or theme learns of them. Today the theme's *not found* page answers there, and other methods get 405. Without this, FR-007 and US1 scenario 3 contradict what the server does now.
2. **Messages without room or too slow** (FR-010): the spec has limits but no answers. A message for which there is no memory gets 503 with when to try again, and one that takes more than 30 seconds gets 408.
3. **Endpoints with a proof are never cached** (FR-014): whatever the plugin says, because a cache would give the answer to callers without the proof.
4. **Examples of the services** (SC-010): of the pages read, only GitHub's and Slack's have a complete example. For Stripe, Shopify, GitLab, and Standard Webhooks the test uses messages signed by an independent program that follows their documentation, or a complete example if their libraries turn out to have one.
5. **Declarations in AssemblyScript** (FR-023): they are in `package.json` and not in the code, as for plugin events (feature 81).

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | The new imports and the export run only inside a module. Contract tests run them through built plugins on every platform, but `llvm-cov` cannot measure it (TD-51, as in features 24 to 26 and 81) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | The new functions of the AssemblyScript SDK are not Rust, and no maintained coverage tool exists for it. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |
