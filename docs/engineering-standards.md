# WhisperCMS Engineering Standards

The constitution (`.specify/memory/constitution.md`) states the rules. This document names the
tools, lints, and configuration that enforce them. When the two disagree, the constitution wins.

Changing this document needs no constitutional amendment, only a reviewed pull request. A change
MUST NOT stop enforcing any MUST rule of the constitution: replacing a tool with one that checks the
same rule is fine, dropping the check is not. Decisions recorded here are explained in
[arc42 section 09](arc42/09_architecture_decisions.md).

## Toolchain (AD-034)

- `rust-toolchain.toml` pins one specific stable Rust release, with the `rustfmt`, `clippy`, and
  `llvm-tools` components and every supported target installed.
- Edition 2024. The minimum supported Rust version (`rust-version` in the workspace manifest)
  equals the pinned release.
- The pin changes only in its own pull request, which passes every merge gate on the new release.
- A pinned nightly is used only for tools that need it (Miri, and coverage features that require
  nightly). The product is never built with nightly.

## Workspace layout (AD-035)

| Crate | Role | May depend on |
| ----- | ---- | ------------- |
| `domain` | Entities, value objects, domain rules | No workspace crate |
| `application` | Use cases and port traits | `domain` |
| `adapter-*` | One external concern each | `domain`, `application` |
| Binaries | Composition roots | Any of the above |
| `testkit` | Port fakes and conformance suites | `domain`, `application` |

`testkit` is a dev-dependency only: any crate MAY list it under `[dev-dependencies]`, and no crate
MAY list it under `[dependencies]`. The dependency-graph test enforces the table above.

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
| `clippy::allow_attributes_without_reason` | `deny` | XV.1 |
| `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` | `deny` | XV.5 |
| `clippy::unreachable`, `clippy::todo`, `clippy::unimplemented` | `deny` | XV.5 |
| `clippy::indexing_slicing` | `deny` | XV.5 |
| `clippy::undocumented_unsafe_blocks`, `clippy::missing_safety_doc` | `deny` | XIV.4 |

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
path = "crates/adapter-http/src/router.rs"   # file containing the use
item = "Box<dyn Handler>"                     # the trait object
reason = "Handlers are chosen per route at runtime"
plan = "specs/014-server-runtime/plan.md"     # plan that approved it

[[unsafe]]
crate = "adapter-example"
module = "ffi"
reason = "Platform API reachable only through FFI"
plan = "specs/0NN-short-name/plan.md"
```

A CI check fails on any `dyn` or `unsafe` not listed, and on any entry that no longer matches the
code. Only crates with an `[[unsafe]]` entry may lower `unsafe_code` from `forbid` to `deny`.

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
- **Crate placement:** the dependency-graph test fails if `domain` or `application` depends,
  directly or transitively, on an I/O, async-runtime, framework, or storage-engine crate. The list
  of such crates is kept next to that test.

## Tests and coverage

| Check | Tool | Rule |
| ----- | ---- | ---- |
| Dependency graph | A workspace test reading `cargo metadata` | I |
| Property-based tests | `proptest` | XVI.6 |
| No `#[cfg(test)]` in `src/` | A CI script searching `crates/*/src/` | XVI.5 |
| Coverage | `cargo-llvm-cov`: lines, regions, and functions at 100 %, merged across the platform matrix | XVII |
| No coverage exclusions | A CI script rejecting exclusion attributes and ignore patterns | XVII.3 |
| Mutation testing | `cargo-mutants`, weekly on `main`; surviving mutants are filed as defects | XVII |
| Undefined behavior | Miri on allowlisted `unsafe` crates | XIV.5 |
| No target-specific `cfg` in the core | A CI script searching `domain` and `application` | XVIII.3 |

## Continuous integration (AD-039)

CI runs on GitHub Actions. Every merge gate in the constitution is a required status check on
`main`, which accepts changes only through pull requests.

| Platform | Runner | What runs |
| -------- | ------ | --------- |
| Linux | `ubuntu-latest` | Build, test, coverage; formatting, lints, dependency policy, allowlists, Miri |
| macOS | `macos-latest` | Build, test, coverage |
| Windows | `windows-latest` | Build, test, coverage |
| Android | `ubuntu-latest` | Build crates used by admin clients; tests on an emulator from feature 33 |
| iOS, iPadOS | `macos-latest` | Build crates used by admin clients; tests on simulators from feature 33 |

Coverage reports from every platform are merged before the 100 % threshold is checked. Scheduled
jobs run mutation testing and a dependency audit against `main`.
