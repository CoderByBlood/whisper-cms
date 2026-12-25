# Research: Workspace Skeleton and Local Guardrails

Decisions made while planning feature 001. Versions were checked against crates.io and rustup on
2026-12-16.

## R1. The single local command

- **Decision:** A workspace crate `xtask` (development tooling, never shipped) provides
  `cargo xtask check`, through a Cargo alias in `.cargo/config.toml`. It runs every guardrail,
  continues after failures, prints one result line per guardrail, and exits non-zero if any fails.
  CI (feature 02) calls the same command.
- **Rationale:** The guardrails need real logic (dependency-graph analysis, Rust source scanning,
  allowlist matching, aggregated reporting) that must work identically on macOS, Windows, and
  Linux. Rust code does that portably and can itself be tested to the project's standards. The
  `xtask` pattern is the established Rust convention for project automation.
- **Alternatives considered:**
  - *cargo-make tasks* (already used for diagrams): good for chaining commands, but cannot
    aggregate results or continue past failures without shell scripting, and its scripts are not
    testable.
  - *Shell or Python scripts*: not portable to Windows without extra runtimes, and untested.
  - *A `just` file*: same limits as cargo-make, plus another tool to install.
- **Consequence:** `xtask` is a fifth crate, outside the circles of Principle I. It depends on no
  workspace crate and nothing depends on it (see Complexity Tracking in the plan). Spec FR-001
  must name it.

## R2. Toolchain pin

- **Decision:** `rust-toolchain.toml` pins `1.100.1` (current stable, released 2026-11-25) with the
  `rustfmt`, `clippy`, and `llvm-tools-preview` components. Edition 2024; `rust-version = "1.100"`.
  Mobile targets are added to the toolchain file by feature 02, which first builds for them.
- **Rationale:** AD-034. Installing iOS and Android targets for every contributor before anything
  builds for them adds download time with no benefit.
- **Alternatives considered:** a `stable` channel (rejected by AD-034); listing all targets now
  (deferred, as above).

## R3. Coverage measurement

- **Decision:** `cargo-llvm-cov` 0.9 runs the workspace's tests with instrumentation
  (`cargo llvm-cov --workspace --all-targets --no-report`), then reports with
  `--fail-under-lines 100 --fail-under-regions 100 --fail-under-functions 100`. Binaries started
  by tests (the `whisper` and `xtask` CLIs) are instrumented too, so CLI contract tests count.
  Doctests run as a separate guardrail and are not counted, because doctest coverage needs a
  nightly compiler.
- **Rationale:** The tool measures all three metrics Principle XVII requires, on stable Rust.
- **Alternatives considered:** `cargo-tarpaulin` (no region coverage, weaker on macOS and
  Windows); `grcov` (more assembly needed for the same result).
- **Note:** The tool's default handling of test-target files is not a coverage exclusion: Principle
  XVII measures implementation code, and the check forbids any exclusion we configure.

## R4. Source scanning

- **Decision:** `syn` 3 (features `full`, `visit`, `parsing`) parses every `.rs` file under
  `crates/`; `proc-macro2` with `span-locations` gives file and line for every finding.
- **Rationale:** Parsing the syntax tree finds `dyn` types, `unsafe` items, and `cfg` predicates
  exactly, without false hits in comments or strings that a text search would produce.
- **Alternatives considered:** regular expressions (false positives and negatives on multi-line
  attributes and nested `cfg` predicates).

## R5. Scope of each source rule

| Rule | Files scanned | What fails |
| ---- | ------------- | ---------- |
| `dyn` allowlist (II) | all `.rs` under `crates/` | any trait-object type not covered by an `[[dyn]]` entry; any entry matching nothing |
| `unsafe` allowlist (XIV) | all `.rs` under `crates/` | any `unsafe` block, fn, impl, trait, or extern block outside an `[[unsafe]]` entry's module; any entry matching nothing |
| No test modules in `src/` (XVI.5) | `crates/*/src/**` | any `cfg(test)` predicate, including inside `any`/`all`/`not` and `cfg_attr` |
| No target-specific code in the core (XVIII.3) | `crates/domain/**`, `crates/application/**` | `cfg`, `cfg_attr`, or `cfg!` using `target_*`, `unix`, or `windows` |
| No coverage exclusions (XVII.3) | all `.rs` under `crates/`; `Cargo.toml` files, `.cargo/config.toml`, `Makefile.toml` | `coverage` or `no_coverage` attributes (directly or via `cfg_attr`); any `ignore-filename-regex` setting |

Scanning tests too keeps "workspace code" literal: tests return concrete error types or use
`unwrap` inside `#[test]` functions instead of `Box<dyn Error>`.

## R6. Dependency graph

- **Decision:** `cargo_metadata` 0.23 reads the resolved graph. The allowed edges come from the
  layout table in `docs/contributing/engineering-standards.md`, encoded in `xtask`. The banned core list lives
  in `crates/xtask/banned-core-crates.toml`; for `domain` and `application` the check walks
  normal and build dependencies transitively and reports the full path to any banned crate.
- **Initial banned list:** async runtimes (`tokio`, `async-std`, `smol`, `mio`), HTTP and web
  frameworks (`hyper`, `axum`, `actix-web`, `rocket`, `warp`, `tower`, `reqwest`), storage engines
  (`sqlx`, `diesel`, `rusqlite`, `sled`, `redb`, `tantivy`; the content index has used the last since 2026-12-24, AD-118), Git (`git2`, `gix`), and WebAssembly
  runtimes (`wasmtime`, `wasmer`, `wasmi`).
- **Rationale:** A data file can grow without code changes and is reviewed in pull requests.

## R7. Dependency policy

- **Decision:** `deny.toml` for `cargo-deny` 0.22: advisories (vulnerable, unmaintained, unsound,
  and yanked all denied; ignores need a reason and expiry), the licence allowlist from AD-038,
  `multiple-versions = "deny"`, `wildcards = "deny"`, only crates.io as a source. `cargo-audit`
  0.23 runs as well, as the engineering standards require.
- **Finding:** the planned dependencies have no duplicate versions and only MIT, Apache-2.0,
  Unicode-3.0, and Unlicense-or-MIT licences (satisfied by MIT).

## R8. Command-line parsing

- **Decision:** `clap` 4.6 with `derive`, for both `whisper` and `xtask`. Help and version exit with
  status 0; usage errors exit with status 2 and print what was wrong and how to get help.
  `whisper` has a subcommand enum, empty for now, so each later feature adds one variant.
- **Rationale:** The de-facto standard CLI parser (Principle III); one version serves both crates.

## R9. Lint table refinements

- **Decision:** Add `clippy::allow_attributes` (deny) to the table in the engineering standards:
  Principle XV.1 requires exceptions as `#[expect(lint, reason = "...")]`, and
  `allow_attributes_without_reason` alone still accepts a reasoned `#[allow]`. Add
  `warnings = "deny"` for a warning-free build (spec acceptance scenario US1.1).

## R10. Testing `xtask` itself

- **Decision:** `xtask` has a functional core: pure functions from inputs (metadata, source text,
  allowlist, tool outputs) to findings and a report. Running external tools goes through a
  `ToolRunner` trait consumed generically (Principle II). Contract tests use fixture workspaces
  under `crates/xtask/tests/fixtures/` and a fake runner; a CLI test runs the real binary against
  a fixture so `main` and the real runner are covered.
- **Rationale:** Meets Principles XVI and XVII for the tool without starting nested Cargo builds
  inside the test suite.

## R11. Miri

- **Decision:** The guardrail reports "not applicable" while `allowlist.toml` has no `[[unsafe]]`
  entry. If an entry appears before a Miri run is implemented, the guardrail fails, so the first
  feature that needs `unsafe` must implement the run (with a pinned nightly, AD-034).
- **Rationale:** Builds only what is needed now, without letting `unsafe` slip through unchecked.

## R12. Missing tools and offline use

- **Decision:** Before running a tool, `xtask` checks that it is installed and at least the version
  in the engineering standards; otherwise the guardrail fails with the install command. Advisory
  checks that cannot fetch the database fail with a message saying so.
