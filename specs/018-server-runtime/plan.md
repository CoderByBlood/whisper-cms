# Implementation Plan: Server Runtime

**Branch**: `018-server-runtime` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/018-server-runtime/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

`whisper serve` runs one ordered startup use case over the existing ports (research R4): get and verify the
repository, check its integrity, load configuration and policy, index the content if needed, and only then
listen. Everything is read from the served commit, never from the working copy (R3). Answering an address
is a use case without HTTP (R2), built on the same `Visitors::resolve` as `whisper address resolve`; a new
crate, `adapter-http`, puts it on the network with `hyper` (R1), with limits (R10) and a graceful stop (R11).
Media comes from Git objects through a cache of files (R7). Rendered content is kept in memory with the
interval in which it is valid (R6), in a new crate, `adapter-cache`. Two guardrail rules make a path from
request-answering code to a model fail the build (R13).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only
(Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `hyper`, `hyper-util`, and `tokio`, in `adapter-http` only; all
are in the lock file already. See the Dependency Register.

**Storage**: the content index, schema version 8 (a digest in its build record); a new derived cache of media
files. See the Data Store Register.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: media paths and types, reserved addresses, settings; properties.
- `application`: startup order and each failure with fakes; `ServedSite` against `resolve_address` on generated
  sites (SC-004); validity of rendered content against rendering anew.
- Conformance: new suites for `MediaFiles` and `RenderedItems`, on the fakes and the adapters, with broken fakes.
- `adapter-http`: contracts/http.md over real connections with a fake `Answers`, slow, failing, and panicking.
- `whisper`: the CLI contract end to end, Ctrl+C through a pseudo-terminal, no other network (FR-026).
- `xtask`: fixtures that breach each request-path rule.
- Timing tests and two benchmarks (R15).

**Target Platform**: Server: macOS, Windows, Linux. The changed core crates still build for mobile.

**Project Type**: `domain`, `application`, `adapter-http` (new), `adapter-cache` (new), `adapter-git`,
`adapter-index`, `adapter-config`, `testkit`, `xtask`, binary `whisper`.

**Performance Goals**: ready in under 1 s with 1,000 posts (SC-001); p95 under 50 ms with 10,000 posts and 50
visitors (SC-002); idle under 50 MB (SC-005). The trial measured 0.31 s, 3.0 ms, and 12 MB.

**Constraints**: nothing listens before startup succeeded; no model and no other service on the request path;
answers depend on commit, configuration, and moment only.

**Scale/Scope**: 10,000 posts; 1,000 connections; media files of any size.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: only verified commits are served, read from Git objects; hidden and missing are one answer; loopback by default; fixed limits; media cannot run script. Performance comes second, by a quick start and by rendering once. No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports are dispatched statically. The trial measured p95 3.0 ms; the timing tests and the benchmarks `answer` and `reuse` hold it. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-http`, `adapter-cache` (adapters) → `application`, `domain`. Changed: `domain`, `application`, `adapter-git`, `adapter-index`, `adapter-config`, `testkit`, `xtask`, `whisper`. |
| 4 | New `dyn` uses | II | None in workspace code. |
| 5 | New dependencies | III | Four direct ones, two crates new to the lock file; all healthily maintained. Written ourselves, with reasons: the cache (R6), ranges and media types (R7). |
| 6 | Data stores | IV | One new derived store, the media cache; the index's schema version changes. See the register. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes. This feature makes the build enforce it (R13). |
| 9 | Trust boundaries and capabilities | IX | Every request is untrusted: parsed into types, bounded, and answered without trusting `Host` or forwarding headers. No extension runs yet. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: both are read from the served commit and checked. Integrity and signers are checked at startup. Listening settings are local to the instance. |
| 11 | Deterministic, no global mutable state | XI | Yes: one fixed order; configuration loaded once; a fingerprint of the state, with one expected value on every platform (R5). |
| 12 | Administration local-first | XII | Yes: a server with a repository starts offline. No admin interface is offered. |
| 13 | Tracing, typed errors, containment | XIII | Yes: spans, events, and metrics (R14); typed errors; a panic ends one request. The remote is contacted once at startup, so circuit breaking has nothing to break until feature 39. The ingress controller is feature 19; until then `adapter-http` validates each request. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: the clock's moment is an argument; shared mutable state is only in adapters, behind ports: kept results, the media cache, and the count of connections. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/http.md, contracts/whisper-cli.md. `MediaFiles`, `RenderedItems`, and `Answers` have fakes; the first two have conformance suites, and `Answers` is checked by the tests of `ServedSite`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: signals differ by platform, and each platform's are covered there. |
| 18 | Platforms and how each is built and tested | XVIII | Server crates and acceptance tests on macOS, Windows, and Linux in CI. `adapter-http` and `adapter-cache` are not used by admin clients. |
| 19 | Within core scope | Scope | Yes: serving, startup, and stopping are core primitives. |
| 20 | Quality targets affected | Targets | Startup, request latency, idle footprint, determinism, content integrity, model-free request path, platform support: research R15. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** the request-path rules of `dependency-graph` and `source-rules`. **Extended:** timing tests and benchmarks. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (two adapters, `application::serving`); 06.2 and 06.3 with both flow diagrams; 07 (running a server); 08 (performance, observability, errors); 09 (AD-064 "The server answers from a commit", AD-065 "HTTP/1.1 on `hyper`, without a framework", AD-066 "Rendered content is kept in memory for an interval", AD-067 "The build refuses a way from a request to a model"); 10 (how startup, latency, and idle memory are checked); 11 (TD-33 a file of media is read whole once; TD-34 integrity checks grow with history; TD-35 no limits for each visitor until feature 19); 12 (glossary). Regenerate diagrams. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `ServerSettings`, `MediaPath`, `MediaType`, `Address::is_servers`, `StateFingerprint`, `HEALTH_ADDRESS` | domain | types | data-model.md |
| `MediaFiles`, `RenderedItems` | application | port traits | contracts/library-api.md; new conformance suites |
| `serving::{start, ServedSite, Answer, Answers}` | application | use cases, trait | contracts/library-api.md |
| `load_site_at`, `index_commit`, `IndexBuild::digest` | application | fns, type | contracts/library-api.md |
| `Server`, `Limits`, `Stopper` | adapter-http | types | contracts/library-api.md, contracts/http.md |
| `MemoryItems` | adapter-cache | type implementing `RenderedItems` | the conformance suite |
| `CommitMedia`, `clone_from` | adapter-git | type implementing `MediaFiles`; changed fn | the conformance suites |
| `whisper serve` | whisper | CLI | contracts/whisper-cli.md |
| The HTTP interface | whisper | HTTP | contracts/http.md |
| `request-path.toml` and its two rules | xtask | guardrail | contracts/library-api.md |

## Dependency Register

| Crate | Version | Used by | Why this one | Maintenance and licence |
|-------|---------|---------|--------------|-------------------------|
| `tokio` | 1.54: `rt-multi-thread`, `net`, `time`, `signal`, `sync`, `macros` | `adapter-http` | The standard async runtime; signals on each platform | Many maintainers; December 2026. MIT. Adds `tokio-macros` (July 2026, MIT) and, on Unix, `signal-hook-registry` (December 2026, MIT or Apache-2.0) to the lock file |
| `hyper` | 1.13: `http1`, `server` | `adapter-http` | The standard HTTP implementation, with time and size limits (R1) | hyperium; December 2026. MIT |
| `hyper-util` | 0.1.22: `tokio` | `adapter-http` | `hyper` on `tokio` | hyperium; December 2026. MIT |
| `gix`, feature `parallel` | 0.91, as before | `adapter-git` | Lets threads share one repository, which delivering media needs (R7). Found while implementing. Adds `crossbeam-deque` and `crossbeam-epoch` | crossbeam-rs; 2026. MIT or Apache-2.0 |

No approval is needed under III.3 or III.4. `tokio`, `hyper`, and their kin stay banned from the core.

## Data Store Register

| Store | Classification | Engine and rationale | Owner crate | Backup / rebuild procedure |
|-------|----------------|----------------------|-------------|----------------------------|
| Media cache, `<site directory>/cache/media` | derived | Plain files named by blob id: Git objects cannot be read in pieces, files can (R7) | `adapter-git` | None needed: emptied at each start, filled from Git on demand; at most the size of the site's media |
| Content index, schema version 8 | derived | `redb`, unchanged; at most 8 MiB of it in memory (R12), 4 MiB since feature 25 | `adapter-index` | `whisper rebuild-index`, or the next start of a server |

Kept rendered content is memory of one process, not a store.

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/018-server-runtime/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http.md
│   ├── library-api.md
│   └── whisper-cli.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── adapter-http/ (new)
│   ├── src/lib.rs, src/{server,respond,range,media,pages,signals,stream}.rs
│   └── tests/it/{addresses,media,health,limits,stopping,failures}.rs, tests/telemetry.rs
├── adapter-cache/ (new)
│   ├── src/lib.rs
│   └── tests/it/conformance.rs
├── domain/
│   ├── src/configuration/{settings,site,state}.rs, src/address/{site,target}.rs, src/media.rs (new)
│   └── tests/it/media.rs (new), {addresses,configuration}.rs (extended)
├── application/
│   ├── src/serving.rs and src/serving/{start,answer,rendered,ports}.rs (new), src/index/{rebuild,ports,codec}.rs,
│   │   src/configuration/{load,schema,redirects}.rs, src/visibility/render.rs, src/telemetry/catalogue.rs
│   └── tests/it/{serving_start,serving_answer,serving_rendered}.rs (new)
├── adapter-git/src/{lib,media}.rs, tests/it/media.rs (new)
├── adapter-index/src/store.rs
├── adapter-config/src/render.rs (starter settings)
├── testkit/src/{fakes,conformance}/{media_files,rendered_items}.rs, src/fakes/answers.rs (new)
├── xtask/
│   ├── request-path.toml, src/request_path.rs (new), src/{dependency_graph,source_rules}.rs
│   └── tests/fixtures/ (breaches)
└── whisper/
    ├── src/serve.rs (new), src/{cli,main,instance,repository}.rs
    └── tests/it/{serve,serve_addresses,serve_stop,serve_timing}.rs (new),
        tests/benchmarks/serving.rs (new)
docs/
├── usage.md, configuration.md, observability.md, engineering-standards.md, content.md, changelog.md
├── schemas/serve.schema.json (new)
├── flows/WhisperCMS-Flow-Server-{Startup,Delivery}.puml
└── arc42/05–12
```

**Structure Decision**: Two new adapters. The order of startup and what an address is answered with are rules of
the CMS, so `application`; HTTP is one external concern, so `adapter-http`; keeping results needs shared
mutable state, which the core may not hold (XV.3), so `adapter-cache` behind a port.

## Complexity Tracking

No deviation from the constitution.

**Spec wording changed by this plan**, approved with it on 2026-12-19 and applied to spec.md:

1. User Stories 4 and 5: while the server is finishing, new connections are refused, also to the health address. A
   health request on a connection that is already open is answered unhealthy.
2. User Story 5, scenario 4: a signal during startup ends the process at once, with the platform's own status. An
   interrupted clone leaves only a temporary folder, which the next start removes.
3. Edge case on large media: a file is read from Git as a whole once, when it is first delivered after a start, one
   file at a time. After that it is delivered in pieces from a private copy on disk.
4. FR-011 and SC-004: for a malformed address the server answers 400 where `whisper address resolve` says "not
   found"; and it delivers files below `/media/`, which that command does not know.
5. FR-018: content may not use addresses below `/_whisper/`. An item's address, a declared redirect, or a base address
   there is reported as a problem. (Found while implementing: an item can never lead there, since a name that starts
   with `_` is already refused; the rule matters for redirects and base addresses.)
6. SC-001 and SC-005 are measured with a history of 300 commits and an index that is up to date, since checking the
   repository's integrity takes longer with a longer history.
