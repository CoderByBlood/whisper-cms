# Contract: `cargo xtask` command line (additions)

Extends `specs/001-workspace-guardrails/contracts/xtask-cli.md`, which still holds. Every
subcommand exits 0 on success, 1 when it ran and found a failure, and 2 on a usage error.

## `cargo xtask check` — guardrail order

`toolchain`, `fmt`, `clippy`, `tests`, `doctests`, `coverage`,
`timing`, `benchmarks`, `mobile-android`, `mobile-ios`, `dependency-graph`, `allowlist`, `source-rules`, `deny`, `audit`,
`miri`, `accessibility`.

### `--part <number>/<of>` (new)

Runs one part of the `tests` or `timing` guardrail, such as `--only tests --part 2/3`, so that several machines
can share it. Every test is in exactly one part: its name decides which
(`cargo nextest --partition hash:`), so it stays there when others are added.
A usage error without `--only`, with any other guardrail (one part does not reach 100 % coverage: export each
part's and merge them), and for a number that is not from 1 to `<of>`.

### `mobile-android` and `mobile-ios` (new; one guardrail, `mobile`, until 2026-12-28)

Each builds the library of every crate in `admin-client-crates` for every target of its platform in the
`targets` list of `rust-toolchain.toml` (other targets, such as the WebAssembly target of plugins, are
not built here since 2026-12-21, feature 24): `cargo build --lib --locked --target <target> -p <crate>…`, one run per
target.

- Fails, per target, with the compiler output, when a build fails.
- Fails when `admin-client-crates` is empty or malformed; a crate that is not a workspace member
  fails the build, with Cargo's message naming it.
- Not applicable when `rust-toolchain.toml` lists no target of its platform.

### `miri` (changed)

- No `[[unsafe]]` entries in `allowlist.toml`: N/A, as before.
- Otherwise reads `miri-toolchain`; runs `cargo +<toolchain> miri --version`, then, per distinct
  crate with an entry, `cargo +<toolchain> miri test --locked -p <crate>`.
- Fails when `miri-toolchain` is missing or not `nightly-YYYY-MM-DD`; when Miri is not installed
  (with `rustup toolchain install <toolchain> --component miri`); and per crate whose run fails
  (with Miri's output).

### `source-rules` (new rule `pinned-action`)

In `.github/workflows/*.yml` and `.github/actions/**/action.yml`, each `uses:` value that is not a
local path (`./…`) or a `docker://` reference must end in `@` followed by 40 hexadecimal
characters. A finding names the file, line, and value.

## `cargo xtask coverage export --output <file> [--workspace <path>]`

Runs `cargo llvm-cov report --json` (reusing the profile data of the last test run) and writes the
export described in `data-model.md`. Exit 1 if the report cannot be produced (no data: run
`cargo xtask check` first).

## `cargo xtask coverage merge <file>...`

Reads one or more exports, merges them (`data-model.md`), prints one line per metric
(`lines 1234/1234 100.00 %`) and each uncovered location, and exits 1 if any metric is below 100 %
or any file is unreadable or has an unknown `format`.

## `cargo xtask mutants --quarter <1-4> --part <n>/<of> [--workspace <path>]`

Builds `whisper`, which some tests run, and tests the mutants of one part of a quarter of the source files with
`cargo mutants` (research R7). The results go to `mutants.out.parts/quarter-<q>/part-<n>-of-<of>/mutants.out`,
and builds to `target/mutants`. Exit 0 also when mutants survive; 1 when a tool fails, such as when the
tests of the unchanged code do.

## `cargo xtask scheduled audit [--workspace <path>] [--run-url <url>] [--dry-run]`

## `cargo xtask scheduled mutants --quarter <1-4> --parts <of> [--workspace <path>] [--run-url <url>] [--dry-run]`

`mutants` reads what `cargo xtask mutants` left for each of the parts, and fails if any is missing.

`--dry-run` plans the issue action as if no issue were open, so it needs no `gh` access.

Runs the job (research R7), then synchronizes its tracking issue (`data-model.md`). `--run-url` is
the link written to the issue (CI passes the run's URL). `--dry-run` prints the issue actions
instead of calling `gh`. Exit 1 when there are findings or a tool fails.

## `cargo xtask required-checks apply|show [--file <path>] [--dry-run]`

`--file` is relative to the repository root.

Reads `.github/required-checks.toml` (or `--file`).

- `show` prints the required checks of the named ruleset as GitHub has them, and the difference
  from the file.
- `apply` replaces the ruleset's `required_status_checks` rule with the listed checks (each bound
  to `integration-id`, `strict_required_status_checks_policy: false`), keeps every other rule,
  bypass actor, and condition, and writes it back. It then lists the check runs on the latest
  commit of the default branch and prints a warning for each required check that has never
  reported. `--dry-run` prints the ruleset it would write.
- Exit 1 when `gh` fails (for example, without administrator rights), the ruleset is not found, or
  the file is invalid.
