# Implementation Plan: Extension SDK

**Branch**: `024-extension-sdk` | **Date**: 2026-12-21 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/024-extension-sdk/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Two guest SDKs and the tools that build, test, and start plugins in either language (research R1).

**Rust**:

- The crate `whispercms` gives typed events, a typed `Host` for commands, and the macro `plugin!` (R3, R4, R7, R8).
- Its only `unsafe` is the bridge to the host's imports and exports, which runs only in WebAssembly.
- `whispercms-test` lets Rust tests use the harness (R14).

**AssemblyScript**:

- The package `@whispercms/sdk` gives the same types and commands. Handlers are exports named after their events, and the build
  generates the entry points (R5, R6).
- Its package file is at the repository's root, so that npm can install it by Git address (R16).

**`whisper`**:

- `extension new` writes a starter in either language (R15).
- `extension build` compiles the project and checks the module as the host does. It writes the manifest from the module and the
  project's settings: the events from the handlers, and the capabilities from the imports (R10, R11).
- `extension test` runs language-neutral test files against the built package through the server's own check, sandbox,
  invocation, and budgets (R12, R13).

New code in `application` (use cases `build`, `trial`, `starter`, and the ports `Toolchain` and `PackageFolder`), `domain` (project
settings, manifest writing, the trial model), `adapter-config` (test files), and a new adapter, `adapter-toolchain`, which runs
the compilers. The server's behaviour does not change.

## Technical Context

**Language/Version**:

- Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024, which gains the target `wasm32-unknown-unknown`. Safe
  Rust except the reviewed bridge of `crates/sdk` (Principle XIV). Functional style (Principle XV). Tooling per
  `docs/contributing/engineering-standards.md`.
- AssemblyScript 0.28 for the AssemblyScript SDK and its fixtures, run by Node.js 24 LTS (R19).

**Primary Dependencies**:

- **No new Rust crate.**
  - `serde` and `serde_json` (`sdk`, `sdk-test`, `adapter-toolchain`);
  - `wasmparser` (`adapter-toolchain`, to read exports and the custom section);
  - `toml` (`adapter-config`);
  - `tempfile` (tests).
- **New tools of the build, not linked into WhisperCMS**: Node.js 24, AssemblyScript `0.28.21`, and Binaryen's `wasm-ctor-eval`,
  which AssemblyScript installs (Dependency Register).

**Storage**: none. Package folders and test files are files of the author's project.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two
recorded deviations of Complexity Tracking.

| Crate | What is tested |
|-------|----------------|
| `sdk` | natively: every event's decoding (the host's documented examples, unknown fields, missing values), `Host`'s commands and their results, the dispatcher with `Recorder`, the type-checking half of `plugin!`, and compile errors for the mistakes of R4 (doctests with `compile_fail`) |
| `sdk-test` | against the real `whisper` |
| `domain` | `ProjectSettings`, `compose`, `Manifest::to_toml` (a property test: parse ∘ write = identity), the trial model, and `Expectation::compare` |
| `application` | `build`, `trial`, and `starter`, with `FakeToolchain`, `MemoryFolder`, and the existing sandbox fake |
| `adapter-toolchain` | the conformance suites on fixture projects in both languages |
| `adapter-config` | `test_file`: every key, and every refusal with its line |
| `whisper` | `extension new`, `build`, and `test` end to end in both languages |

The `whisper` tests also cover:

- **Parity** (R18): every event and command is in both SDKs.
- **Data** (SC-003): each event arrives exactly as the host sent it.
- **Cost** (SC-006): at most 2,000,000 units of work for the largest event.
- **Size** (SC-007): each starter's module is at most 256 KiB.
- **Harness against server** (SC-005): the same plugin gives the same outcomes through the harness and through `whisper serve`.
- **The starters**: built twice and compared (FR-011), and tested (SC-002).

**Target Platform**: authoring on macOS, Windows, and Linux, where the SDKs, starters, and tools are built and tested in CI. Modules
run on the server's sandbox on all three. The admin clients are not affected.

**Project Type**:

- **Added**: `sdk` and `sdk-test`, a new role `sdk` outside the circles; `adapter-toolchain`, an adapter.
- **Changed**: `domain`, `application`, `adapter-config`, `testkit`, `whisper`, and `xtask`.
- **Also added**: the AssemblyScript sources in `sdk/assemblyscript/`, and the root `package.json`.

**Performance Goals**:

- Reading and handling the largest event takes at most 10 % of one invocation's work (SC-006).
- Starter modules are at most 256 KiB (SC-007).
- A runaway handler is stopped within one second, by the invocation limits of 100 ms and 20 million units (US3).

**Constraints**:

- Building and testing work offline once dependencies are present (FR-017).
- The build never seals or signs (FR-012).
- The SDKs add no command that the host interface lacks (FR-004).

**Scale/Scope**: plugins only; host interface 0.3.0. Six events and two commands.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan
is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | DX (VII.1.4): typed, explicit extension points in two languages, with no global hooks. **Safety is unchanged**: a plugin built with the SDK runs in the same sandbox, with the same capabilities, budgets, and signature checks; the SDK cannot ask for anything the host interface lacks. The generated manifest makes a plugin's requests equal to what its module imports, which the host checks at load anyway. The harness runs unsigned packages, but only in `extension test`, never in `serve` or `install`. **Performance is unchanged** on the server, and SC-006 and SC-007 bound what the SDK costs a plugin. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `Host` is a trait used through generics and implemented by the zero-sized `Wasm`, so commands compile to the import call. The dispatcher is a `match` on the event number. Evidence: the SC-006 work test in both languages, the SC-007 size test, and the server benchmarks, which are unchanged because the server's code paths do not change (`invoke` keeps its behaviour). |
| 3 | Crates added or changed, circle of each, edges inward | I | **Added**: `sdk` and `sdk-test`, a new role `sdk` that may depend on no workspace crate and that no workspace crate may depend on (the server never links guest code); `adapter-toolchain`, an adapter on `domain` and `application`. **Changed**: `domain`, `application`, `adapter-config`, `testkit`, `whisper`, `xtask`. The `dependency-graph` guardrail and `engineering-standards.md` gain the role. No edge between adapters. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | No new crate. New build tools: Node.js 24, AssemblyScript 0.28.21, and Binaryen through it (Dependency Register). III.1: the AssemblyScript JSON reader is written for the SDK, because no maintained library works without a compiler transform (R7). |
| 6 | Data stores | IV | None. |
| 7 | Extension write paths | V | None. The SDKs offer only host interface 0.3.0's commands, which write nothing that persists. |
| 8 | No model on the request path | VI | Yes. No request-path crate changes behaviour. `adapter-toolchain` is used only by `extension build` and is not added to `crates/xtask/request-path.toml`. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: every plugin built with the SDK is a module like any other: sandboxed, with capabilities checked against its manifest at load. The SDK gets no capability the host interface does not give. IX.5: handlers are reached only through `whispercms_event` and `whispercms_start`, and nothing an extension does can register another's handlers (FR-008). IX.7: plugins are loaded only at a server's start, unchanged. IX.10: the build never signs, and validation and serving still require the publisher's signature; the harness's unsigned run happens on the author's computer and never loads into a server. The build runs the author's own compilers on their own project, as running `cargo` or `npm` would. |
| 10 | Content/configuration only through Git; schemas validated | X | N/A: no site content or configuration. Generated manifests are validated with the manifest's own checks. |
| 11 | Deterministic, no global mutable state | XI | Yes. Manifests are written in a fixed order (R20); modules are the same on every build of one platform; test results do not depend on the platform when `over-budget` is used. The guest's panic hook is set per invocation, in an instance of its own, so nothing persists. |
| 12 | Administration local-first | XII | Yes. Everything works offline once dependencies are present; nothing calls home. |
| 13 | Tracing, typed errors, containment | XIII | Yes. Spans `whisper.extension.build` and `whisper.extension.test`. Typed `ToolchainError`, `BuildError`, `SettingsProblem`, `TestFileProblem`, and `Difference`. A failing invocation ends only itself, and is reported, as on a server (FR-016). |
| 14 | New `unsafe` | XIV | Yes, in `sdk` only: the imports and the exports of the host interface, which only FFI can reach (XIV.1). The module is the smallest that can hold them, behind a safe API, with `SAFETY:` comments and one `[[unsafe]]` entry (Unsafe Register). XIV.2 holds: nothing in `domain` or `application`. XIV.5: the `wasm32`-only code cannot run under Miri; Miri runs the crate's native tests. |
| 15 | Pure logic, no panics, documented | XV | Yes. Settings, composing, the trial model, comparison, and starter files are pure functions in `domain` and `application`; every public item is documented, in both languages. |
| 16 | Contracts and their tests | XVI | contracts/: both SDKs, the test file, the three commands, and the library API. The new ports `Toolchain` and `PackageFolder` get fakes and conformance suites in `testkit`. `invoke_observed` is new; `invoke` keeps its contract. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for all native Rust code, with no exclusions. Two deviations, in Complexity Tracking: code that runs only in WebAssembly (`sdk`'s bridge and the exports of `plugin!`, about 40 lines), and the AssemblyScript SDK. Both are reached by contract tests that run built modules, but no tool can measure them (R17). |
| 18 | Platforms and how each is built and tested | XVIII | `sdk`, `sdk-test`, `adapter-toolchain`, the commands, the fixtures, and both starters are built and tested on macOS, Windows, and Linux in CI, with Node.js and the `wasm32` target installed on each. `sdk` is not an admin-client crate. |
| 19 | Within core scope | Scope | Yes. The tooling of the host interface's guest side; arc42 05's Developer Experience names typed events and commands for authors. |
| 20 | Quality targets affected | Targets | **Extension API** ("0 runtime panics caused by extension API misuse"): misuse is a compile error or a typed error value, tested. **Extension isolation**: unchanged, tested by running SDK modules in the sandbox. **Feedback loop**: `cargo test` gains the SDK suites, prepared by the `tests` guardrail (R19). **New DX scenarios D-07 and D-08** for arc42 10. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on**: `miri`, by `sdk`'s first `[[unsafe]]` entry. **Extended**: `tests` (fixtures prepared; Node.js and `wasm32` required), `toolchain` (checks both), `audit` (`npm audit` of the fixtures' lock file), `source-rules` (AssemblyScript exports documented, and each named in a fixture), `allowlist` (one entry), `dependency-graph` (role `sdk`). **Applies**: fmt, clippy, tests and doctests on every desktop platform, merged coverage, deny, mobile builds (unchanged list), arc42 updated. **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 04 (the SDK as the authors' entry point); 05 (`sdk`, `sdk-test`, `adapter-toolchain`, the ports, the AssemblyScript package, the role `sdk`); 06 (building and testing a plugin, with a new diagram `WhisperCMS-Flow-Extension-Build.puml`); 08 (extension development: handlers, generated manifests, the harness, test files); 09 (AD-087 to AD-090); 10 (D-07, D-08); 11 (R-29, TD-51, TD-52); 12 (glossary: SDK, Handler, Harness, Test file, Starter, Package folder). `workspace.dsl` gains the new crates. |

**New decisions**:

- **AD-087**: Extension authors get one SDK per language, Rust and AssemblyScript to begin with, with the same events and commands.
  The build, the manifest, and the harness are `whisper`'s, for every language.
- **AD-088**: A plugin's manifest is generated: its events from its handlers, its capabilities from its module's imports, and its
  identity and needs from its project's settings.
- **AD-089**: The harness is the server's own check, sandbox, invocation, and budget path with one plugin and chosen grants. It
  takes language-neutral test files, and the Rust library runs the same command.
- **AD-090**: The SDKs are used from the repository by Git address until the first release. The AssemblyScript package's
  `package.json` is the repository's root.

**New risk**:

- **R-29**: an SDK whose decoding or dispatch is wrong would mislead every plugin built with it, in ways the host cannot see.
  Mitigated by:
  - the parity tests against the host's own event constructors and tables (SC-003, SC-008);
  - the harness-against-server tests (SC-005);
  - every SDK module still being checked and sandboxed like any other.

**New technical debt**:

- **TD-51**: the code that runs only in WebAssembly (`sdk`'s bridge, `plugin!`'s exports, and the AssemblyScript SDK) is covered by
  contract tests, but its lines are not measured (Complexity Tracking).
- **TD-52**: a Rust module differs between platforms by the separators of its embedded source paths, until a stable Rust can leave
  them out (R20).

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `whispercms`: `HOST_INTERFACE`, `Event`, the event types, `Level`, `LogError`, `ReadError`, `Host`, `Recorder`, `Handlers`, `plugin!` | sdk | public API, macro | contracts/sdk-rust.md |
| `whispercms-test`: `Plugin`, `Test`, `Step`, `Expect`, `Report`, `Outcome`, `Error` | sdk-test | public API | contracts/sdk-rust.md |
| `@whispercms/sdk` and `@whispercms/sdk/entry` | sdk/assemblyscript | package API | contracts/sdk-assemblyscript.md |
| `ProjectSettings`, `compose`, `Manifest::to_toml`, the trial model, `Expectation::compare`, `StarterSpec` | domain | types, fns | contracts/library-api.md |
| `Toolchain`, `PackageFolder` | application | port traits | contracts/library-api.md |
| `extensions::build`, `extensions::trial::{load, run}`, `extensions::starter::files`, `invoke_observed` | application | fns | contracts/library-api.md |
| `Compilers`, `Folders` | adapter-toolchain | port impls | contracts/library-api.md |
| `test_file` | adapter-config | fn | contracts/library-api.md |
| The test file | whisper | file format | contracts/test-file.md, `docs/schemas/extension-test.schema.json` |
| `whisper extension new`, `build`, `test` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Dependency | Used by | Purpose | Why this one (maintenance, licence, advisories, unsafe) |
|------------|---------|---------|----------------------------------------------------------|
| `serde`, `serde_json` (workspace) | sdk, sdk-test, adapter-toolchain | decoding event data in modules; JSON of `cargo metadata`, `package.json`, and the test command's output | already the workspace's JSON crates |
| `wasmparser` (workspace) | adapter-toolchain | reading a module's exports and custom section | already used by `adapter-wasm` |
| Node.js 24 LTS (tool) | CI, authors of AssemblyScript plugins | runs the AssemblyScript compiler | the runtime that AssemblyScript requires; LTS releases are maintained by the OpenJS Foundation; pinned in CI by `actions/setup-node`, itself pinned by commit |
| AssemblyScript 0.28.21 (npm, tool) | AssemblyScript SDK fixtures and starter | compiles AssemblyScript to WebAssembly | the language the user chose. Apache-2.0; organisation-backed; released 2026-11; no known advisories; exact in lock files. Not linked into WhisperCMS |
| Binaryen (npm, through AssemblyScript) | the AssemblyScript build | `wasm-ctor-eval` removes the start section (R6) | the WebAssembly project's optimizer; Apache-2.0; installed with AssemblyScript, so nothing more to install |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | `unsafe extern "C"` imports of `whispercms:log.write` and `whispercms:events.read`, and the `unsafe` blocks that call them | A module reaches the host only through imports, and Rust calls an import only in `unsafe` (XIV.1, FFI) | `[[unsafe]] crate = "sdk", module = "wasm"`; `wasm32` only, so Miri cannot run it; covered by contract tests of built modules |
| `crates/sdk/src/plugin.rs` | `#[unsafe(no_mangle)]` on the exported entry points and `#[unsafe(link_section)]` on the custom section, in `plugin!`'s expansion | The host calls the functions by fixed export names, which only these attributes give; the build reads the section (XIV.1) | None: the `allowlist` guardrail counts `unsafe` blocks, functions, implementations, traits, and extern blocks, and an entry for these attributes would match nothing, which the guardrail refuses (found in implementation). The module's documentation says why the attributes are needed; as above for tests |

## Project Structure

### Documentation (this feature)

```text
specs/024-extension-sdk/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/{sdk-rust,sdk-assemblyscript,test-file,whisper-cli,library-api}.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
package.json, index.ts, entry.ts     # @whispercms/sdk (private) and its two re-exports, research R16
sdk/assemblyscript/assembly/{index,events,log,json,host,entry}.ts (new)
rust-toolchain.toml                   # + wasm32-unknown-unknown
allowlist.toml                        # one [[unsafe]] entry
Cargo.toml                            # exclude the Rust fixtures workspace
crates/
├── sdk/ (new)                        # whispercms
│   ├── src/{lib,events,host,recorder,dispatch,plugin,wasm}.rs
│   └── tests/it/{events,host,dispatch,plugin}.rs
├── sdk-test/ (new)                   # whispercms-test
│   ├── src/{lib,test,report,process}.rs
│   └── tests/it/{build,run}.rs
├── domain/src/extension/{project,trial,starter}.rs (new), src/extension/manifest.rs (to_toml)
├── application/
│   ├── src/extensions/{build,trial,starter,toolchain}.rs (new)
│   └── src/extensions/{invoke,ports}.rs
├── adapter-toolchain/ (new)
│   ├── src/{lib,cargo,assemblyscript,node,folder,module}.rs
│   └── tests/it/{conformance,rust,assemblyscript}.rs
├── adapter-config/src/test_file.rs (new)
├── testkit/src/{fakes,conformance}/{toolchain,folder}.rs (new)
├── xtask/src/{dependency_graph,source_rules,tools,runner}.rs
└── whisper/
    ├── starters/{rust,assemblyscript}/… (new, embedded)
    ├── src/extension/{new,build,test}.rs (new), src/cli.rs
    └── tests/it/{sdk,sdk_serve,sdk_server,sdk_parity,sdk_timing,starter}.rs (new)
        └── fixtures/sdk/{rust (a Cargo workspace), assemblyscript (an npm project)}/… (new)
.github/workflows/ci.yml              # Node.js 24 on every check job and coverage
docs/
├── extensions.md, usage.md, changelog.md, engineering-standards.md
├── schemas/extension-test.schema.json (new)
├── flows/WhisperCMS-Flow-Extension-Build.puml (new), workspace.dsl
└── arc42/04–06, 08–12
```

**Structure Decision**:

- **The guest SDKs** have a role of their own, `sdk`, outside the circles: they run inside modules or authors' tests, not in
  WhisperCMS.
- **The tooling** is in the circles as usual: pure rules in `domain`, use cases and ports in `application`, compilers and the
  file system in `adapter-toolchain`, test-file parsing in `adapter-config`, and the composition in `whisper`.

## Spec Changes (approved and applied 2026-12-21)

1. **FR-009, US2 scenario 2, and US2's independent test**: a plugin's capabilities are those its module uses (the capability of
   each import, plus `observe-requests` for request, content, and response events). Each need is `optional` when the project's
   settings say so, and `required` otherwise. Both SDKs write failure messages through `log`, so every SDK plugin requests `log`.
   Scenario 2 becomes "Given a project whose settings mark a capability as optional…". The reason: need is an author's decision,
   not a fact the code can show (research R9, R10).
2. **FR-011**: "The same sources MUST give a byte-identical manifest on every build and on macOS, Windows, and Linux, and a
   byte-identical module on every build on the same platform." A Rust module embeds source paths with the platform's separators,
   which stable Rust cannot remove (research R20, TD-52).
3. **FR-010**: `kind` is always `plugin` in this feature, not a setting. Themes come with feature 25.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | About 40 lines run only inside a WebAssembly module: `sdk`'s bridge to the imports, and the exports and custom section of `plugin!`. Contract tests cover them by running every fixture and starter module through the harness and a server on all three platforms, but `llvm-cov` cannot measure code inside a module (TD-51) | Instrumenting coverage inside WebAssembly needs nightly Rust and a coverage runtime in the module. The bridge cannot run natively: the imports it calls exist only in a WebAssembly instance |
| XVII.1: 100 % of lines, regions, and functions | The AssemblyScript SDK is not Rust, and no maintained coverage tool exists for AssemblyScript. Every export is reached by fixture plugins and test files run by the `whisper` tests, and `source-rules` fails on an export that no fixture names (TD-51) | Leaving the AssemblyScript SDK unchecked is not acceptable; writing a coverage tool for AssemblyScript is a project of its own |
