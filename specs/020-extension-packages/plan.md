# Implementation Plan: Extension Packages and Manifests

**Branch**: `020-extension-packages` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/020-extension-packages/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

One function, `check_package`, makes every check and is the only way to get a `CheckedPackage` (research R9). `validate`, `install`, and the server's start call it, over a folder or a commit. A package is a folder with a list of its
files in the format of `sha256sum`, signed by `ssh-keygen` for this purpose only (R3, R4). The trusted publishers are a new kind of policy file (R5). WebAssembly is checked by `wasmparser` in a new adapter, with limits on counts
and work, as a valid module of 13 MB was found that takes 35 seconds to check (R6, R7). `adapter-git` places a package in the working copy and keeps Git from altering it (R11, R12).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `wasmparser`, `semver`; `ssh-key` and `gix`, which are in use. See the register.

**Storage**: Git, as files of the site repository. No new store.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: paths, lists, versions, and ranges, with property tests (`parse(text())` is the same; nothing else parses).
- `application`: each reason of data-model.md once at least, with fakes; every byte of every file of a package changed, with the real adapters in `whisper`'s tests.
- `adapter-wasm`: conformance suite, with the hostile modules of research R7.
- `adapter-git`: an install stopped after each step; `git add` by the real Git with hostile settings (R12).
- `adapter-signing`: signatures by the real `ssh-keygen` on all three desktop platforms.
- `whisper`: the three commands, `validate`, and `serve` end to end; timing tests for SC-005, 006, 008, which measure memory too; a benchmark `extensions/check`.

**Target Platform**: commands and server on macOS, Windows, Linux. The crates that check also build for mobile.

**Project Type**: `domain`, `application`, adapters `adapter-wasm` (new), `adapter-config`, `adapter-signing`, `adapter-git`, binary `whisper`.

**Performance Goals**: 20 extensions of 1 MB add under 200 ms to a start, which stays under 1 s (SC-005); a package at the limits is validated in under 2 s (SC-006). The first is the tightest goal: expected are 110 to 150 ms here, partly by assumption (R8).

**Constraints**: at most 128 MB for checking any package, and for checking all of them at a start; idle under 50 MB with 20 extensions (SC-008, R18); no network; nothing of a package is run; every limit is counted, none timed.

**Scale/Scope**: 64 MB and 2,000 files for each package; tens of extensions for each site.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety, the highest. It costs Performance only at start, bounded by SC-005; a request costs nothing more. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Static dispatch only; nothing is on the request path. Start by timing test, the check by benchmark. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-wasm` (adapter; depends on `application`, `domain`). Changed: `domain`; `application`; `adapter-config`, `adapter-signing`, `adapter-git`; `testkit`; `whisper`. No edge between adapters. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `wasmparser` and `semver`; see the register. |
| 6 | Data stores | IV | None new. Packages are in Git. |
| 7 | Extension write paths | V | None: no extension runs. |
| 8 | No model on the request path | VI | Yes; no model anywhere. |
| 9 | Trust boundaries and capabilities | IX | Packages are untrusted until `check_package` returned, and still untrusted code afterwards. IX.10: verified on install and on every load, by the same function. IX.7: compatibility by semantic version, loaded only at start. IX.3: no capability can be granted yet; a manifest that asks for one is refused. IX.9: no command changes the policy; `install` writes only to the administrator's own working copy, and the signed commit that puts it in force is judged by the policy, as for content. IX.2, IX.5, IX.8 begin with feature 21. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: packages and publishers are versioned; manifest and policy file are validated by schema. |
| 11 | Deterministic, no global mutable state | XI | Yes: what is loaded depends on the commit and this version. Limits are counted. Checks on several processors give results in order. |
| 12 | Administration local-first | XII | Yes: all commands work without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a span, a counter, and a duration for each check; typed errors; a refused package never keeps the site from being served (S-11). |
| 14 | New `unsafe` | XIV | None in our crates. |
| 15 | Pure logic, no panics, documented | XV | Yes: lists, versions, compatibility, and reasons are pure; input and output are behind ports. |
| 16 | Contracts and their tests | XVI | contracts/. New ports `PackageFiles`, `ModuleReader`, `PackageSeal`, `PackagePlace`, each with a fake and a conformance suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: the writer of `adapter-git` can be told to stop after each step, as its update can today. |
| 18 | Platforms and how each is built and tested | XVIII | Commands and server tested on macOS, Windows, and Linux in CI. `adapter-wasm` joins the crates built for mobile. |
| 19 | Within core scope | Scope | Yes: extension loading is a core concern. |
| 20 | Quality targets affected | Targets | Startup (SC-005), determinism (SC-007), error transparency (SC-004), scenarios S-11 and D-01. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** extension signature tests (negative tests for IX.10). **Extended:** timing tests, benchmarks, dependency graph (`wasmparser` not in the core), mobile builds (`adapter-wasm`). **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** sandbox fuzz and penetration tests (21), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 04 (adapter names); 05 (package checks in the application circle, `adapter-wasm`, package contents); 06 (startup step and its diagram); 07 (layout of `extensions/`); 08 (signed inputs, limits); 09 (AD-031 made exact; AD-073 to AD-076 below); 10 (S-11 and D-01 made exact); 11 (R-21; new debt below); 12 (glossary: Manifest without dependencies; Package, Publisher, Host Interface). |

New decisions: **AD-073** packages are checked by one use case in the application circle, not by the extension host; **AD-074** a package is a folder with a signed list of digests, signed by `ssh-keygen`; **AD-075** publishers are trusted by the policy, and no command adds one;
**AD-076** modules are core WebAssembly 2.0, limited by counted work.

New technical debt to record: **TD-41** replacing a package takes two renames, with a repair by the next install; **TD-42** trust in a publisher's key has no expiry date, and packages are not checked against a list of withdrawn versions; **TD-43** `wasmparser` has to stay at the version of the engine
that feature 21 chooses.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `PackagePath`, `Digest`, `FileList`, `PackageFingerprint`, `Manifest`, `ExtensionVersion`, `HostRequirement`, `HostInterface` | domain | types | data-model.md |
| `Publisher`, `PolicySet::with_publishers` | domain | type, fn | contracts/library-api.md |
| `PackageFiles`, `ModuleReader`, `PackageSeal`, `PackagePlace` | application | port traits | contracts/library-api.md |
| `SignatureVerifier::verify` (changed: one more argument) | application | port trait | contracts/library-api.md |
| `check_package`, `CheckedPackage::read`, `check_installed`, `seal_package`, `install_package` | application | fn | contracts/library-api.md |
| `start`, `StartPorts`, `Started`, `StateFingerprint::of` (changed) | application, domain | fn, types | contracts/library-api.md |
| `extension.toml`, `policy/publishers.toml` | application | file formats | contracts/manifest.md |
| `whisper extension validate`, `seal`, `install`; `whisper validate` and `serve` (output extended) | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `wasmparser` 0.264 (`std`, `validate`, `features`, `simd`) | adapter-wasm | Check that a module is valid WebAssembly | The parser of the Bytecode Alliance, below Wasmtime; released continuously; Apache-2.0 or MIT. Adds one package, as `bitflags` 2 is in the tree |
| `semver` 1.0 | domain | Versions and ranges | The one Cargo uses; no dependencies; MIT or Apache-2.0; in the lock file already |

To be confirmed by `cargo deny` in the first task. No new licence is expected.

## Project Structure

### Documentation (this feature)

```text
specs/020-extension-packages/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/{library-api,manifest,whisper-cli}.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/
│   ├── src/extension.rs, src/extension/{path,list,version,manifest}.rs, src/policy/publisher.rs (new)
│   └── src/policy/{set,fingerprint}.rs, src/configuration/state.rs
├── application/
│   ├── src/extensions.rs, src/extensions/{ports,check,manifest,list,module,commit,installed,seal,install}.rs (new)
│   └── src/policy/{schema,validate}.rs, src/configuration/{problem,walk}.rs, src/repository/{ports,verify}.rs, src/serving/start.rs, src/telemetry/catalogue.rs
├── adapter-wasm/ (new): src/{lib,work}.rs, tests/it/
├── adapter-config/src/package.rs (new)
├── adapter-signing/src/lib.rs
├── adapter-git/src/package.rs (new)
├── testkit/src/packages.rs, src/{fakes,conformance}/{package_files,module_reader,package_seal,package_place}.rs (new)
├── whisper/
│   ├── src/extension.rs, src/extension/{validate,seal,install,report}.rs (new), src/{cli,validate,serve}.rs
│   └── tests/it/extension_{validate,seal,install,load,timing}.rs (new), tests/benchmarks/extensions.rs (new)
└── xtask/banned-core-crates.toml
docs/
├── extensions.md, schemas/extension-report.schema.json (new)
├── policy.md, usage.md, observability.md, configuration.md, engineering-standards.md, changelog.md, features.md, schemas/serve.schema.json
├── flows/WhisperCMS-Flow-Server-Startup.puml, workspace.dsl
└── arc42/04–12
```

**Structure Decision**: One new crate. Reading WebAssembly is a concern of its own with a dependency of its own, and admin clients need it without an engine, so it is apart from the extension host of feature 21.

## Complexity Tracking

No deviation from the constitution.

**Spec wording changed by this plan**. Approved with it on 2026-12-20 and applied to spec.md:

1. FR-004 and an edge case: a module is also limited in what it contains (10,000 types, 50,000 of anything else in a section) and in the work it takes to check. Beyond that it is refused as too complex. Without this, SC-008 cannot be met (R7).
2. FR-001 and an assumption: a module is a core module of WebAssembly 2.0. Components and later proposals are refused for now (R6).
3. FR-003: names consist of ASCII letters, digits, `.`, `-`, and `_`, do not begin or end with `.`, and have at most 200 bytes and 8 levels (R10).
4. FR-019 and an edge case: the install adds rules to `extensions/.gitattributes` and `extensions/.gitignore`, so that Git neither alters a package's files nor leaves them out (R12).
5. The edge case "disk full or stopped during an install", and SC-002: if the program is stopped in the instant between the two renames of a *replacement*, the old package is kept whole outside the working copy, and the next install puts it back; `whisper validate` reports it.
   The two files with the rules may remain after an interrupted install (R11).
6. FR-016: "a site at hand" means one named with `--site` (R15).
7. SC-008: the ceiling of 128 MB holds for checking all extensions at a start as well, and an idle server with 20 extensions stays under 50 MB (R18).
