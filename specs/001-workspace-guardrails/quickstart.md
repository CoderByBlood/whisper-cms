# Quickstart: Validate the Workspace Skeleton and Local Guardrails

How to prove feature 001 works end to end. Contracts: [whisper CLI](contracts/whisper-cli.md),
[xtask CLI](contracts/xtask-cli.md), [allowlist](contracts/allowlist-format.md).

## Prerequisites

- `rustup` (the pinned toolchain in `rust-toolchain.toml` is installed automatically on first use)
- Guardrail tools, at the versions in `docs/contributing/engineering-standards.md`:

  ```sh
  cargo install --locked cargo-deny cargo-audit cargo-llvm-cov
  ```

## 1. Skeleton and passing check (User Story 1, SC-001, SC-005, SC-006)

```sh
cargo build --workspace            # uses 1.100.1 automatically; no warnings
cargo run -p whisper -- --help     # usage, exit 0
cargo run -p whisper -- --version  # "whisper 0.1.0", exit 0
cargo run -p whisper -- frobnicate # error naming the command, exit 2
cargo xtask check                  # every guardrail PASS or N/A (miri), exit 0, < 5 min
```

Expected: 11 guardrails `PASS`, `miri` `N/A` with its reason, summary line, exit status 0.

## 2. Violations are caught (User Stories 2–5, SC-002, SC-003)

Make each change in a scratch branch, run `cargo xtask check`, confirm the named guardrail fails
with the rule and location, then revert and confirm the check passes again.

| # | Change | Guardrail that fails |
| - | ------ | -------------------- |
| 1 | `application` depends on `testkit` under `[dependencies]` | dependency-graph |
| 2 | `domain` depends on `application` | dependency-graph |
| 3 | `whisper` depends on `testkit` under `[dependencies]` | dependency-graph |
| 4 | `domain` depends on `tokio` | dependency-graph (banned core crate, with path) |
| 5 | `application` depends on a crate that depends on `hyper` | dependency-graph (transitive path) |
| 6 | `#[cfg(test)] mod tests {}` in `crates/domain/src/lib.rs` | source-rules |
| 7 | `#[cfg(target_os = "linux")]` item in `application` | source-rules |
| 8 | `#[coverage(off)]` attribute, or `ignore-filename-regex` in `.cargo/config.toml` | source-rules |
| 9 | `fn f(x: &dyn std::fmt::Debug)` in any crate | allowlist (unlisted `dyn`) |
| 10 | an `[[dyn]]` entry for a file with no such type | allowlist (stale entry) |
| 11 | an `unsafe {}` block in `whisper` | clippy (`unsafe_code` forbidden) and allowlist |
| 12 | `.unwrap()` in non-test code | clippy |
| 13 | `.unwrap()` in a `#[test]` function | none: check passes |
| 14 | `.unwrap()` in a helper function under `tests/` | clippy |
| 15 | a public function without documentation | clippy (`missing_docs`) |
| 16 | `#[allow(clippy::pedantic)]`, or `#[expect(...)]` without `reason` | clippy |
| 17 | misformatted file | fmt |
| 18 | dependency with a GPL-3.0 licence | deny (licences) |
| 19 | dependency with a known advisory | deny (advisories) and audit |
| 20 | dependency with version `"*"` | deny (bans) |
| 21 | public function with no test | coverage (reports the uncovered function) |
| 22 | uninstall `cargo-deny` | deny (missing tool, with install command) |

Cases 1–10 are also covered by automated contract tests of `xtask` against fixture workspaces;
cases 11–22 exercise the configured tools and are verified by hand once, here.

## 3. Coverage of the skeleton itself (SC-004)

`cargo xtask check --only coverage` reports 100 % lines, regions, and functions for every crate.
