# WhisperCMS Engineering Standards

The constitution (`.specify/memory/constitution.md`) states the rules. This document names the
tools, lints, and configuration that enforce them. When the two disagree, the constitution wins.

Changing this document needs no constitutional amendment, only a reviewed pull request. A change
MUST NOT stop enforcing any MUST rule of the constitution: replacing a tool with one that checks the
same rule is fine, dropping the check is not. Decisions recorded here are explained in
[arc42 section 09](arc42/09_architecture_decisions.md).

## Toolchain (AD-034)

- `rust-toolchain.toml` pins one specific stable Rust release, currently 1.100.1, with the
  `rustfmt`, `clippy`, and `llvm-tools-preview` components. The host's own target is always
  installed; the CI pipeline (feature 02) adds the other desktop and the mobile targets to the pin.
- Edition 2024. The minimum supported Rust version (`rust-version` in the workspace manifest)
  equals the pinned release.
- The pin changes only in its own pull request, which passes every merge gate on the new release.
- A pinned nightly is used only for tools that need it (Miri, and coverage features that require
  nightly). The product is never built with nightly.
- Guardrail tools and their minimum versions, which `cargo xtask check` verifies before running
  them: `cargo-llvm-cov` 0.9, `cargo-deny` 0.22, and `cargo-audit` 0.23. Install them with
  `cargo install --locked cargo-llvm-cov cargo-deny cargo-audit`.

## Local check

`cargo xtask check` runs every guardrail below and reports each as `PASS`, `FAIL`, or `N/A`:
`toolchain`, `fmt`, `clippy`, `tests`, `doctests`, `coverage`, `dependency-graph`, `allowlist`,
`source-rules`, `deny`, `audit`, and `miri`. It runs all of them even when one fails, and exits
with status 1 if any failed. `--only <guardrail>...` runs a subset. CI calls the same command, so
local and CI results agree. The `xtask` crate implements it
(`specs/001-workspace-guardrails/contracts/`).

## Workspace layout (AD-035)

| Crate | Role | May depend on |
| ----- | ---- | ------------- |
| `domain` | Entities, value objects, domain rules | No workspace crate |
| `application` | Use cases and port traits | `domain` |
| `adapter-*` | One external concern each | `domain`, `application` |
| Binaries | Composition roots | `domain`, `application`, `adapter-*` |
| `testkit` | Port fakes and conformance suites | `domain`, `application` |
| `xtask` | Development tooling (`cargo xtask check`), outside the circles | No workspace crate |

`testkit` is a dev-dependency only: any crate MAY list it under `[dev-dependencies]`, and no crate
MAY list it under `[dependencies]` or `[build-dependencies]`. No crate MAY depend on `xtask`.
Dev-dependencies may use a crate's normal set plus `testkit`. The `dependency-graph` guardrail
enforces the table above.

- Fakes live in `crates/testkit/src/fakes/<port>.rs`; each implements one port trait in memory.
- A conformance suite lives in `crates/testkit/src/conformance/<port>.rs` as public functions
  that take a factory for the implementation under test and assert the port's documented
  contract. Each adapter's `tests/` directory calls the suite for the ports it implements.
- `crates/testkit/tests/` runs every suite against its fake, which also gives `testkit` its own
  coverage.

## Lints (AD-036)

The workspace manifest declares the lint table, and every crate inherits it with
`[lints] workspace = true`.

| Lint | Level | Rule |
| ---- | ----- | ---- |
| `unsafe_code` | `forbid` (`deny` in allowlisted crates only) | XIV.3 |
| `unsafe_op_in_unsafe_fn` | `deny` | XIV.3 |
| `missing_docs` | `deny` | XV.7 |
| `clippy::all`, `clippy::pedantic` | `deny` (priority −1) | XV.1 |
| `clippy::allow_attributes`, `clippy::allow_attributes_without_reason` | `deny` | XV.1: exceptions use `#[expect(lint, reason = "...")]`, never `#[allow]` |
| `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` | `deny` | XV.5 |
| `clippy::unreachable`, `clippy::todo`, `clippy::unimplemented` | `deny` | XV.5 |
| `clippy::indexing_slicing` | `deny` | XV.5 |
| `clippy::undocumented_unsafe_blocks`, `clippy::missing_safety_doc` | `deny` | XIV.4 |
| `warnings` | `deny` | a warning-free build (feature 01, US1) |

`clippy.toml` also lists `WhisperCMS` in `doc-valid-idents`, so the project's name needs no
backticks in documentation.

Test code: `clippy.toml` sets `allow-unwrap-in-tests`, `allow-expect-in-tests`,
`allow-panic-in-tests`, and `allow-indexing-slicing-in-tests` to `true`, because a failed
assertion is how a test reports failure. These cover `#[test]` functions. Helper functions in
`tests/` and the conformance suites in `testkit` are not `#[test]` functions, so they use
`assert!`-family macros or return `Result` instead of `unwrap`. Every other lint applies to test
code unchanged.

## Allowlists (AD-037)

`allowlist.toml` in the repository root lists every reviewed `dyn` and `unsafe` use:

```toml
[[dyn]]
path = "crates/adapter-http/src/router.rs"   # file containing the use, `/` separators
trait_object = "dyn Handler + Send"           # the trait-object type; whitespace is ignored
reason = "Handlers are chosen per route at runtime"
plan = "specs/018-server-runtime/plan.md"     # plan that approved it

[[unsafe]]
crate = "adapter-example"
module = "ffi"
reason = "Platform API reachable only through FFI"
plan = "specs/0NN-short-name/plan.md"
```

The `allowlist` guardrail of `cargo xtask check` fails on any `dyn` or `unsafe` not listed, on any
entry that no longer matches the code, and on an entry with a missing field or a `plan` that does
not exist. Matching rules: `specs/001-workspace-guardrails/contracts/allowlist-format.md`. Only
crates with an `[[unsafe]]` entry may lower `unsafe_code` from `forbid` to `deny`.

## Dependency policy (AD-038)

`cargo-deny` (`deny.toml`) and `cargo-audit` run on every pull request.

- **Advisories:** any known vulnerability or unmaintained crate fails the check, unless it is
  ignored with a reason and an expiry date.
- **Licences:** allowed are MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause,
  BSD-3-Clause, ISC, Zlib, Unicode-3.0, and MPL-2.0. MPL-2.0 crates are used unmodified; a change
  to an MPL-2.0 file must be published under MPL-2.0. Adding a licence needs a pull request that
  changes this list.
- **Bans:** wildcard versions and git dependencies from unreviewed sources are denied. Duplicate
  versions are denied except for reviewed `skip` entries with a reason.
- **Crate placement:** the `dependency-graph` guardrail fails if `domain` or `application`
  depends, directly or transitively, through normal or build dependencies, on an I/O,
  async-runtime, framework, storage-engine, Git, or WebAssembly-runtime crate, and names the path.
  The list is `crates/xtask/banned-core-crates.toml`.
- **Advisory ignores:** each `ignore` entry in `deny.toml` gives a reason that ends with its expiry
  date; reviewers reject an entry without one.

## Tests and coverage

| Check | Tool | Rule |
| ----- | ---- | ---- |
| Dependency graph | `cargo xtask check` (`dependency-graph`), reading `cargo metadata` | I |
| Property-based tests | `proptest` | XVI.6 |
| No `#[cfg(test)]` in `src/` | `cargo xtask check` (`source-rules`), parsing `crates/*/src/` | XVI.5 |
| Coverage | `cargo-llvm-cov`: lines, regions, and functions at 100 %, merged across the platform matrix | XVII |
| No coverage exclusions | `cargo xtask check` (`source-rules`): exclusion attributes and `ignore-filename-regex` | XVII.3 |
| Mutation testing | `cargo-mutants`, weekly on `main`; surviving mutants are filed as defects | XVII |
| Undefined behavior | Miri on allowlisted `unsafe` crates; `cargo xtask check` (`miri`) fails while an `[[unsafe]]` entry exists without a Miri run | XIV.5 |
| No target-specific `cfg` in the core | `cargo xtask check` (`source-rules`), parsing `domain` and `application` | XVIII.3 |

## Continuous integration (AD-039)

CI runs on GitHub Actions. Every merge gate in the constitution is a required status check on
`main`, which accepts changes only through pull requests.

| Platform | Runner | What runs |
| -------- | ------ | --------- |
| Linux | `ubuntu-latest` | Build, test, coverage; formatting, lints, dependency policy, allowlists, Miri |
| macOS | `macos-latest` | Build, test, coverage |
| Windows | `windows-latest` | Build, test, coverage |
| Android | `ubuntu-latest` | Build crates used by admin clients; tests on an emulator from feature 41 |
| iOS, iPadOS | `macos-latest` | Build crates used by admin clients; tests on simulators from feature 41 |

Coverage reports from every platform are merged before the 100 % threshold is checked. Scheduled
jobs run mutation testing and a dependency audit against `main`.
