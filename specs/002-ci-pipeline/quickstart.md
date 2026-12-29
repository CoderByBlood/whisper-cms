# Quickstart: validating the CI pipeline

Prerequisites: the tools from feature 01 (`docs/contributing/engineering-standards.md`), `gh` authenticated
with administrator rights on the repository for §6, and `cargo-mutants` 27.1.0 for §5.

## 1. Local check with the new guardrails

```sh
cargo xtask check
```

Expect every guardrail to pass and `miri` to be N/A, including `mobile-android` and `mobile-ios` (five targets built). Then:

```sh
cargo xtask coverage export --output target/coverage-local.json
cargo xtask coverage merge target/coverage-local.json    # lines/regions/functions all 100.00 %
```

## 2. Failure cases, locally

| Change | Expected |
| ------ | -------- |
| Add `#[cfg(target_os = "ios")] compile_error!("ios only");` to `crates/domain/src/lib.rs` | `mobile` fails naming each iOS target and the error (and `source-rules` reports the target-specific `cfg`) |
| Set `admin-client-crates = ["nope"]` | `mobile` fails naming `nope` |
| A workflow step `uses: actions/checkout@v7` | `source-rules` fails with `pinned-action` and the file and line |
| An `[[unsafe]]` entry with no `miri-toolchain` | `miri` fails naming the missing key |
| Edit one export's `format` to 2 | `coverage merge` exits 1 naming the file |

Revert each change; the check passes again.

## 3. Pull request on every desktop platform (SC-001)

Push the branch and open the pull request. Expect `check (linux)`, `check (macos)`,
`check (windows)` and `coverage` to pass, each `check` log showing the same report as §1, all
within 30 minutes (SC-003). Push a second commit quickly: the first run is cancelled.

## 4. Failing pull request (SC-002, SC-004)

On a throwaway branch, add an untested public function to `xtask`; open a draft pull request.
Expect every `check` to fail on `coverage` and `coverage` to fail too, naming the function's
location. Close the pull request and delete the branch.

## 5. Scheduled jobs (SC-006)

```sh
cargo xtask scheduled audit --dry-run      # "nothing to do" with no advisories
cargo xtask mutants --quarter 1 --part 1/500   # a sample of a quarter; some minutes
```

After merge, start each job from the Actions tab (`Scheduled` → Run workflow) and confirm the
result; a finding opens one issue labelled `scheduled-audit` or `scheduled-mutants-<quarter>`, and a second
run updates it.

## 6. Required checks (FR-008)

After the pull request is merged:

```sh
cargo xtask required-checks apply --dry-run   # review the ruleset to be written
cargo xtask required-checks apply
cargo xtask required-checks show             # no difference; no unreported checks
```

Then open a pull request with a failing check and confirm that merging is blocked for
non-administrators.
