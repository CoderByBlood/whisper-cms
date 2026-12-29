# Contract: GitHub Actions workflows

The workflows are thin: every step that decides anything is a `cargo xtask` command
(`xtask-cli.md`). Every `uses:` is pinned to a commit (research R3), enforced by `pinned-action`.

## `.github/workflows/ci.yml` — name `CI`

Triggers: `pull_request` (branches `main`), `push` (branches `main`), `workflow_dispatch`.
`permissions: contents: read`. `concurrency: { group: ci-${{ github.ref }},
cancel-in-progress: ${{ github.event_name == 'pull_request' }} }`.

| Job (check name) | Runs on | Steps |
| ---------------- | ------- | ----- |
| `linux`, `macos`, `windows`: calls of `platform.yml` | see below | the local check on one platform, its tests in 2, 3, and 5 parts |
| `check (linux)`, `check (macos)`, `check (windows)`, each `needs` its platform, `if: always()` | `ubuntu-latest` | fail unless the platform's result is `success` |
| `timing 1` to `timing 5` — matrix, `fail-fast: false`, timeout 45 min; on macOS and Windows the timing tests are run on demand, outside CI | `ubuntu-latest` | checkout; rust-cache; install-action: `cargo-nextest@0.9.111`; Node.js; `cargo xtask check --only timing --part <part>/<parts>` |
| `timing (linux)`, `needs: timing`, `if: always()` | `ubuntu-latest` | fail unless every part's result is `success` |
| `benchmarks (linux)` | `ubuntu-latest` | `cargo xtask check --only benchmarks` (specs/017-performance-benchmarks) |
| `coverage`, `needs` the three platforms, `if: always()` | `ubuntu-latest` | fail unless all three succeeded; checkout; download every `coverage-*` artifact; `cargo xtask coverage merge` of them all |

### `.github/workflows/platform.yml` — name `Platform`, only called by `ci.yml`

Inputs: `platform`, `runner`, and `parts`, the numbers of the parts as a JSON list from 1.

| Job | Runs on | Steps |
| --- | ------- | ----- |
| `tests <part>` — matrix, `fail-fast: false`, timeout 45 min | the platform's runner | `cargo xtask check --only tests --part <part>/<parts>`; `cargo xtask coverage export`; upload artifact `coverage-<platform>-<part>` |
| `guardrails`, timeout 45 min | the platform's runner | install the Miri toolchain only if `allowlist.toml` has an `[[unsafe]]` entry without `no_miri`; `cargo xtask check --except tests coverage timing benchmarks`, on Linux also without `mobile-ios`, on Windows without `mobile-android` and `mobile-ios`, and on macOS without `mobile-android` and `accessibility`, whose Chromium Linux keeps in a build cache (specs/032-default-theme research R14) |
| `coverage`, `needs: tests` | `ubuntu-latest` | `cargo xtask coverage merge` of the export of each part, named one by one so that a missing one fails: 100 % on this platform alone |

`.github/actions/check` sets a runner up for the first two and runs the command: the pinned toolchain; rust-cache
(saves only on `main`; the tests and the guardrails each have a cache of their own); install-action: `cargo-nextest@0.9.111,cargo-llvm-cov@0.9.4,cargo-deny@0.22.3,cargo-audit@0.23.0`;
Node.js; and on Linux a Secret Service in a D-Bus session.
On Windows the command runs from PowerShell: from Git Bash, the servers that tests start in a terminal do not hear Ctrl+C.

The number of parts is the number of jobs of the matrix, so a part that is added or removed changes what the
others run, and no test is left out. The parts are there so that a run takes about 15 minutes. When a job
takes longer, make its tests faster or add a part; do not raise its timeout. All jobs together stay within
the twenty that GitHub runs at a time, five of them on macOS.

A build cache starts from the one before it, and keeps what no job builds any more. When jobs come to build
less, give their cache a new name. GitHub keeps 10 GB of caches and deletes the rest, those unused for longest first.

Guarantees: each platform reports its own result (US1 #4); a check failure anywhere makes
`coverage` fail, never skip (US2 #4); no secrets used.

## `.github/workflows/scheduled.yml` — name `Scheduled`

Triggers: `schedule` (`0 6 * * *` audit; `0 7 * * 1` mutants), `workflow_dispatch` with input
`job` (`audit` | `mutants` | `both`) and input `quarter` (this week's, or `1` to `4`). Every job: `if: github.repository == 'CoderByBlood/whisper-cms'`,
`permissions: { contents: read }`; those that keep an issue also `issues: write` and `GH_TOKEN: ${{ github.token }}`.

| Job | Runs on | Command |
| --- | ------- | ------- |
| `audit` | `ubuntu-latest` | `cargo xtask scheduled audit --run-url <run URL>` |
| `mutants-quarter` | `ubuntu-latest` | choose the quarter: the input, or the week's number, from 1 to 4 in turn |
| `mutants <n>`, ten of them, timeout 360 min each | `ubuntu-latest` | install `cargo-mutants@27.1.0` and what the tests need; `cargo xtask mutants --quarter <q> --part <n>/10`; upload `mutants.out.parts` |
| `mutants`, after all ten succeeded | `ubuntu-latest` | download what they found; `cargo xtask scheduled mutants --quarter <q> --parts 10 --run-url <run URL>`, with `--dry-run` on other branches than `main` |
