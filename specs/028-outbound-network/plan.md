# Implementation Plan: Outbound Network Capability

**Branch**: `028-outbound-network` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/028-outbound-network/spec.md`

## Summary

A plugin declares the services that it calls, and the site's grant names those that it may. The plugin never gets a connection: it hands over a call, and WhisperCMS makes it.

- **Background calls**: checked and given room at once, made after the handler ended, repeated after fixed pauses, and answered to a handler of their own (research R2, R3, R10, R11).
- **Waiting calls**, for endpoints only: the instance is stopped and gives its places back while it waits, at most 3 seconds (R8).
- **One way out**: a new adapter looks a name up, checks the addresses, and connects to one that it checked. It cannot follow a redirect or keep anything (R5, R6). Servers that reach the internet only through a proxy call through that, encrypted all the way to the service (R5a). Automatic certificates are obtained through the same proxy (R5b).
- **Keys** come from the secrets store, are added last, and are looked for in every answer (R9).
- **Both SDKs and test files** offer all of it, without a network (R13).

The host interface becomes 0.3.5. The constitution is 5.0.0, as approved with the spec (R15).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only but for the SDK's reviewed bridge (Principle XIV); functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: for the new adapter `tokio`, `hyper` (its client), `hyper-util`, `tokio-rustls`, `rustls`, and, new as direct ones, `rustls-platform-verifier` and `http-body-util`. All are in the lock file.

**Storage**: none new. Keys are read from the store of feature 06. Calls are in memory only.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 27 and 81 (Complexity Tracking).

| What | How |
|------|-----|
| Hosts, grants, calls, addresses, pauses | `domain`: each rule and refusal; property tests: an address is judged alike in each way of writing it, and no accepted path or header changes the call |
| Queue, shares, repeats, chains, stopping | `application`, with given moments and fakes: nothing waits |
| The way out | `adapter-outbound` against servers on this machine: slow, endless, cut off, too large, compressed, redirecting, echoing the key, a wrong and an expired certificate, names with several addresses. The lookup is a parameter, so that a test can give any addresses |
| Proxies | `adapter-outbound` against a proxy on this machine: it sees the host and no byte of the call; password, refusal, silence; a tunnel to a server with another name gets nothing; internal and direct hosts go around it. `whisper`: setting, variables, `"none"` |
| Certificates through a proxy | `adapter-acme`: the existing suite of the port, with the test authority behind the proxy; password, refusal, and a direct authority. `whisper serve` obtains its first certificate and renews it through the proxy |
| Waiting | `adapter-sandbox` and `adapter-http`: with one place, another handler runs while the first waits; the clock stands still; a place that does not come back |
| Phases | every phase with every call: `wait` only at endpoints |
| A million hostile calls (SC-004) | in a release build; fewer in the normal run |
| Together (SC-005 to SC-007, SC-009) | `whisper`: serve, validate, install, build, test; the same plugin in both languages; a key is searched for in all output |
| Speed | timing tests `services_timing` for SC-001 to SC-003; benchmarks `extensions/service-call` and `serving/endpoint` as before |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-sandbox` still build for mobile; `adapter-outbound` is the server's.

**Project Type**: one new crate, `adapter-outbound`. Changed: `domain`, `application`, `adapter-acme`, `adapter-http`, `adapter-sandbox`, `adapter-config`, `adapter-policy`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`.

**Performance Goals**: within 2 % without services (SC-001); 95 % of pages under 50 ms while services misbehave (SC-002); 95 % of outcomes within 100 ms (SC-003).

**Constraints**: pages never wait; at most 56 MiB for calls with up to 16 such plugins, and at most 8 waiting instances of 16 MiB; nothing is started without a granted service.

**Scale/Scope**: 20 services and 120 calls in a minute for each plugin; messages and answers up to 1 MiB.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **Safety** first: no connection for plugins, a grant for each host, checked addresses, keys kept from plugins. **Performance** is protected: pages never wait, outcomes have one thread, waiting holds no place; SC-001 to SC-003 are timing tests. DX: tests without a service. UX is unchanged for visitors. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports stay generic. A module that does not ask for services costs one more comparison. Existing benchmarks must not get slower. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-outbound`, circle of adapters, for the external concern *other people's services*; it depends on `application` and `domain` only. Rules in `domain::service`, use case in `application::extensions::outbound`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `rustls-platform-verifier` and `http-body-util`, both in the lock file. Register below. |
| 6 | Data stores | IV | N/A: nothing is stored. |
| 7 | Extension write paths | V | None (V.2). V.6 as amended: a plugin may call a granted service that is a model. |
| 8 | No model on the request path | VI | Yes, as amended: the core calls none, handlers of pages cannot wait, and only a granted endpoint can. `adapter-outbound` and `application::extensions::outbound` are added to `request-path.toml`. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: two capabilities, and the grant names each host. IX.4: keys are added in the adapter and searched for in answers. IX.5: calls and outcomes are typed and checked. IX.7: declarations are validated and registered at the start. IX.8: a failing handler counts towards quarantine. IX.9: the grant is part of the policy. IX.10: declarations are in the signed package. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes. Keys are never in Git. |
| 11 | Deterministic, no global mutable state | XI | Yes for pages. The queue and the pauses belong to one bus. What services answer cannot be determined, and reaches no page. |
| 12 | Administration local-first | XII | Yes: keys are set by a local command. |
| 13 | Tracing, typed errors, containment | XIII | Yes: XIII.3 is this feature: circuit breaking, and fixed repeats. [configuration.md](contracts/configuration.md), *Telemetry*. |
| 14 | New `unsafe` | XIV | Only four more imports and one export in the SDK's bridge (Unsafe Register). |
| 15 | Pure logic, no panics, documented | XV | Yes. What is due is decided from given moments. An unchecked call cannot be made. |
| 16 | Contracts and their tests | XVI | Below. Two new ports, each with a fake and a suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms and how each is built and tested | XVIII | Everything on macOS, Windows, and Linux in CI; mobile builds of the three crates above. |
| 19 | Within core scope | Scope | Yes: the core gives the way out with its limits; email and the rest are plugins. |
| 20 | Quality targets affected | Targets | Request latency, isolation, model-free pages, optional features, extension API: each by a test named above. |
| 21 | Merge gates switched on / not applicable | Gates | None is new. **Extended**: `dependency-graph` and `source-rules` (request path, exported symbols and lists of the SDKs), `benchmarks`, `timing`, `tests`. **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 03 (services as neighbours), 05 (outbound network, new crate, model gateway), 06 (a new flow, *a call to a service*; the line on models), 08 (extensions, security, resilience), 09 (AD-109 to AD-113; the wording of the gateway's), 10 (S-21), 11 (R-13, R-22, R-27 updated; R-34; TD-51 extended; TD-53), 12 (service, call, outcome), `workspace.dsl`. |

**New decisions**:

- **AD-109**: Plugins hand calls over; WhisperCMS makes them, and answers to a handler of their own.
- **AD-110**: The address that is checked is the one that is called, by a client that does nothing else. Through a proxy, the certificate takes the place of that check.
- **AD-113**: One setting names the proxy for services and certificates; the usual variables stand in for it.
- **AD-111**: A handler that waits is stopped, and holds no place.
- **AD-112**: The model gateway is for agents. A plugin may call any service that it is granted, models included (constitution 5.0.0).

**New risk**: **R-34**: a grant lets a plugin send content to a model provider, and use what it answers, outside the controls that agents have. Lessened by the grant for each host, the reports, traces, and that nothing a plugin gets can change content before 58.

**New debt**: **TD-53**: calls are lost in a crash, until the operational store exists (57).

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| Calls, answers, failures, limits | domain, adapter-outbound | rules, lists | [services.md](contracts/services.md) |
| Host interface 0.3.5 | domain, adapter-sandbox | host functions, export | [host-interface.md](contracts/host-interface.md) |
| Manifest, policy, keys, reports, telemetry | whisper, application | configuration, CLI | [configuration.md](contracts/configuration.md) |
| `service::*` | domain | types, fns | [data-model.md](data-model.md) |
| `ServiceCaller`, `HandlerPlace` (new); `Surroundings`, `Sandbox`, `Toolchain`, `RequestPhases` (changed) | application | port traits | [library-api.md](contracts/library-api.md) |
| `service!`, `plugin!`, `ServiceRequest`, `Outcome`; AssemblyScript | sdk, sdk/assemblyscript | public API | [sdk.md](contracts/sdk.md) |
| Answers of services in test files | whisper, sdk-test | file format | [test-file.md](contracts/test-file.md) |

## Dependency Register

| Crate | Used by | Why | License, upkeep |
|-------|---------|-----|-----------------|
| `rustls-platform-verifier` 0.7 | `adapter-outbound` | checks certificates as the operating system does | MIT or Apache-2.0; the rustls project |
| `http-body-util` 0.1 | `adapter-outbound` | the message as a body, and an answer up to a limit | MIT; the hyper project |
| `hyper-rustls` 0.27 | `adapter-acme` | encrypts inside the tunnel for the client of `instant-acme`, which uses it already | Apache-2.0, ISC, or MIT; the rustls project |
| `hyper`, feature `client`; `hyper-util`, features `client-legacy` and `client-proxy` | `adapter-outbound`, `adapter-acme` | already built through `reqwest` and `instant-acme`; the second reads the variables for proxies | as before |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | four more imports in its `unsafe extern "C"` blocks, and their calls | a module reaches the host only through imports (XIV.1, FFI) | the entry of feature 24; `wasm32` only, so tested by built modules |
| `crates/sdk/src/plugin.rs` | one more `#[unsafe(no_mangle)]` export that `plugin!` writes | the host finds a function only by its exported name | as the exports there already |

## Project Structure

### Documentation (this feature)

```text
specs/028-outbound-network/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/{services,host-interface,configuration,library-api,sdk,test-file}.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml               # two crates; hyper's client
crates/
├── domain/src/
│   ├── service.rs, service/{host,declared,grant,key,call,answer,outcome,address,breaker}.rs (new)
│   ├── policy/grants.rs
│   └── extension/{capability,phase,interface,manifest,project,trial,version}.rs
├── application/src/
│   ├── extensions/outbound.rs, outbound/{queue,room,ports}.rs (new)
│   ├── extensions/{events,endpoints,emitting,sandbox,invoke,manifest,check,review,load,install,build,trial}.rs
│   └── secrets/use_cases.rs, telemetry/catalogue.rs
├── adapter-outbound/src/{lib,lookup,proxy,connect,exchange}.rs (new)
├── adapter-acme/src/{lib,client (new),said}.rs; application/src/certificates/error.rs
├── adapter-http/src/{endpoint,server}.rs
├── adapter-sandbox/src/{engine,host,places,services (new)}.rs
├── adapter-config/src/{render,test_file, instance settings}.rs; adapter-policy/src/{compile,translate}.rs
├── adapter-toolchain/src/{module,declared,assemblyscript}.rs
├── sdk/src/{service (new),dispatch,host,plugin,recorder,section,wasm}.rs; sdk-test/src/
├── testkit/src/{fakes,conformance}/
├── xtask/request-path.toml
└── whisper/src/{outbound (new),serve,validate}.rs, extension/; tests/it/services_*.rs (new), tests/benchmarks/
sdk/assemblyscript/assembly/{service (new),entry,host,index}.ts
docs/  features.md (28), guide/{configuration,extensions,https,policy,secrets,usage}.md, changelog.md, schemas/, flows/, arc42/
```

**Structure Decision**: One new crate, because other people's services are an external concern of their own (I.1), and because the only code that can open a connection for a plugin should be small enough to review as a whole.

## Spec Changes (approved and applied 2026-12-24)

1. **Handlers of plugin events may hand over calls** (FR-006): the spec permits it in phases, and says nothing of these handlers, which may not emit. Without it a mail plugin could not react to a shop plugin's event. What an outcome's handler emits after a visitor's request goes only to plugins that may observe requests.
2. **30 seconds are for each attempt** (FR-021, FR-023): with both repeats and their pauses of 2 and 10 seconds, a call can take 102 seconds until its plugin is told.
3. **Of the 3 seconds, a service gets 2.5** (FR-015, US5 scenario 3): the rest is for getting the handler's place back. If the server is so busy that none is free in time, the caller gets 503.
4. **Limits of finding a key** (FR-018, FR-019): keys must have at least 8 bytes. A key in an answer is found as it is, as it was sent, and in base64 or percent-encoding; a service that changes it in another way is not noticed. Compressed answers are failures.
5. **Calls through a proxy** (new FR-034, asked for by the user on 2026-12-24; FR-004): "A server that reaches the internet only through a proxy MUST be able to call services through it, by a setting of the instance or the usual variables. The call MUST be encrypted from WhisperCMS to the service, so that the proxy learns only the host. Hosts granted as internal MUST be called directly. A password for the proxy MUST come from the secrets store or the variable, and MUST be in no log or report." FR-004 gets: "Through a proxy, which looks the name up itself, nothing of a call MUST be sent before the service has proved the granted name." `no-proxy` is one more kind of failure. New US8 (P2): *A server behind a proxy*, with calls and certificates.
6. **Test files do not simulate the server's state** (FR-029): pauses, repeats, room, and calls in a minute depend on time and on other plugins.
7. **HTTP/1.1 only** (Assumptions): services that speak only HTTP/2, such as Apple's push notifications and those built on gRPC, cannot be called yet. It can be added behind the port `ServiceCaller`.
8. **Automatic certificates through the same proxy** (new FR-035, asked for by the user on 2026-12-24; extends feature 19): "A server MUST obtain and renew automatic certificates through the proxy that it calls services through, unless the authority's host is named as direct. A proxy that fails MUST be told apart from an authority that does, and MUST be tried again in the same way. The documentation MUST say that the authority must still be able to reach the server."

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | The new imports and the export run only inside a module. Contract tests run them through built plugins on every platform, but `llvm-cov` cannot measure it (TD-51, as in features 24 to 27 and 81) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | The new functions of the AssemblyScript SDK are not Rust, and no maintained coverage tool exists for it. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |
