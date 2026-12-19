# Contract: GitHub Actions workflows

The workflows are thin: every step that decides anything is a `cargo xtask` command
(`xtask-cli.md`). Every `uses:` is pinned to a commit (research R3), enforced by `pinned-action`.

## `.github/workflows/ci.yml` — name `CI`

Triggers: `pull_request` (branches `main`), `push` (branches `main`), `workflow_dispatch`.
`permissions: contents: read`. `concurrency: { group: ci-${{ github.ref }},
cancel-in-progress: ${{ github.event_name == 'pull_request' }} }`.

| Job (check name) | Runs on | Steps |
| ---------------- | ------- | ----- |
| `check (linux)`, `check (macos)`, `check (windows)` — matrix, `fail-fast: false`, timeout 45 min | `ubuntu-latest`, `macos-latest`, `windows-latest` | checkout (`persist-credentials: false`); rust-cache (saves only on `main`); install-action: `cargo-nextest@0.9.111,cargo-llvm-cov@0.9.4,cargo-deny@0.22.3,cargo-audit@0.23.0`; install the Miri toolchain only if `allowlist.toml` has `[[unsafe]]`; `cargo xtask check --except timing`; `cargo xtask coverage export --output coverage-<platform>.json`; upload artifact `coverage-<platform>` |
| `timing (linux)`, timeout 45 min; on macOS and Windows the timing tests are run on demand, outside CI | `ubuntu-latest` | checkout; rust-cache; install-action: `cargo-nextest@0.9.111`; `cargo xtask check --only timing` |
| `coverage`, `needs: check`, `if: always()` | `ubuntu-latest` | fail unless `needs.check.result == 'success'`; checkout; download every `coverage-*` artifact; `cargo xtask coverage merge coverage-*/coverage-*.json` |

Guarantees: each platform reports its own result (US1 #4); a check failure anywhere makes
`coverage` fail, never skip (US2 #4); no secrets used.

## `.github/workflows/scheduled.yml` — name `Scheduled`

Triggers: `schedule` (`0 6 * * *` audit; `0 7 * * 1` mutants), `workflow_dispatch` with input
`job` (`audit` | `mutants` | `both`). Every job: `if: github.repository == 'CoderByBlood/whisper-cms'`,
`permissions: { contents: read, issues: write }`, `GH_TOKEN: ${{ github.token }}`.

| Job | Runs on | Command |
| --- | ------- | ------- |
| `audit` | `ubuntu-latest` | `cargo xtask scheduled audit --run-url <run URL>` |
| `mutants`, timeout 360 min | `ubuntu-latest` | install `cargo-mutants@27.1.0`; `cargo xtask scheduled mutants --run-url <run URL>`; upload `mutants.out` |
