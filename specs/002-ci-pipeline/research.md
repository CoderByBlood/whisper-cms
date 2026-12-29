# Research: Continuous Integration Pipeline

Decisions for feature 02. Versions were checked on 2026-12-16.

## R1. One command everywhere

- **Decision:** Every desktop job runs the unmodified `cargo xtask check` (all guardrails). Work
  that only CI needs — exporting and merging coverage, applying required checks, filing tracking
  issues — is added as further `xtask` subcommands, so the workflows contain no logic beyond
  calling them.
- **Rationale:** FR-002 and SC-001: the same command on fresh checkouts of macOS, Windows, and
  Linux proves the local check portable. Logic in `xtask` is Rust, contract-tested, and covered;
  logic in workflow shell steps would be neither.
- **Alternatives considered:** separate workflow steps per tool (duplicates the guardrails and
  drifts from the local command); a single Linux job for the platform-independent guardrails (saves
  minutes but no longer proves the local check passes on every platform).

## R2. Workflow layout

- **Decision:** `.github/workflows/ci.yml` runs on `pull_request` to `main`, `push` to `main`, and
  `workflow_dispatch`:
  - job `check`, a matrix over `linux` (`ubuntu-latest`), `macos` (`macos-latest`), and `windows`
    (`windows-latest`), named `check (<platform>)`, `fail-fast: false`, running `cargo xtask check`
    and then exporting coverage as an artifact;
  - job `coverage`, `needs: check` with `if: always()`, which fails unless every `check` job
    succeeded, then merges the three exports.

  `concurrency` groups runs by workflow and ref and cancels in-progress runs for pull requests only
  (FR-009). Top-level `permissions: contents: read`; checkout with `persist-credentials: false`.
- **Rationale:** A required check that is *skipped* counts as passing on GitHub, so `coverage`
  must run even when a `check` job failed and fail explicitly (spec US2 scenario 4).
  `fail-fast: false` lets every platform report its own result (US1 scenario 4).
- **Alternatives considered:** reusable workflows per platform (check names become
  `caller / callee`, harder to require); `fail-fast: true` (hides other platforms' failures).

## R3. Third-party actions and tool installation

| Action | Version | Commit |
| ------ | ------- | ------ |
| `actions/checkout` | v7.0.1 | `3d3c42e5aac5ba805825da76410c181273ba90b1` |
| `actions/upload-artifact` | v7.0.2 | `cf430e030ddbb5b0abf93d22962f4752f3646cd9` |
| `actions/download-artifact` | v8.0.2 | `9000827ccba6bdab643e8b6fd33ac0654aef8333` |
| `Swatinem/rust-cache` | v2.9.3 | `d1527c8f67ef9af357290475d4af4b0fab8f12e0` |
| `taiki-e/install-action` | v2.91.3 | `501bf3595e5fdb7b77ce4ef5d2296dfecfe6602c` |

- **Decision:** Every `uses:` names a full 40-character commit, with the version in a comment.
  `taiki-e/install-action` installs prebuilt `cargo-llvm-cov` 0.9.4, `cargo-deny` 0.22.3,
  `cargo-audit` 0.23.0, and `cargo-mutants` 27.1.0 at exact versions. The Rust toolchain comes
  from `rust-toolchain.toml` through the runners' preinstalled `rustup`; no toolchain action.
- **Enforcement:** the `source-rules` guardrail gains a rule: in `.github/workflows/*.yml` and
  `.github/actions/**/action.yml`, every `uses:` that is not a local path (`./…`) must end in
  `@<40 hex characters>` (FR-010).
- **Rationale:** A tag can be moved; a commit cannot. Prebuilt binaries save several minutes per
  job against `cargo install`.
- **Alternatives considered:** `dtolnay/rust-toolchain` (redundant with `rust-toolchain.toml`);
  Dependabot for action updates (can be added later; pins are reviewed in pull requests either way).

## R4. Merging coverage across platforms

- **Decision:** After its check, each platform runs `cargo xtask coverage export --output
  coverage-<platform>.json`. It reads `cargo llvm-cov report --json` from the run the check just
  made and writes a normalized export: every code region of files under `crates/*/src/`, with its
  workspace-relative path (`/` separators), span, execution count, and whether it is a function's
  entry region. The `coverage` job runs `cargo xtask coverage merge <exports…>`:
  - a **region** (path + span) is covered if any instantiation on any platform executed it;
  - a **function** (identified by its entry region) is covered if its entry region is;
  - a **line** is covered if a region starting on it, or else the innermost region containing it,
    is covered; lines outside every code region are not counted.

  The merge fails below 100 % on any metric and lists each uncovered region as `path:line:column`.
- **Rationale:** Binaries differ per platform, so LLVM profile data cannot be merged directly;
  source spans are identical everywhere. Rewriting paths to workspace-relative form removes drive
  letters and separator differences (spec edge case). Counting a region as covered when *any*
  generic instantiation executed it is the literal meaning of Principle XVII.1. LLVM's own file
  summary instead takes each generic function's single best instantiation, which is stricter; the
  local `coverage` guardrail keeps that stricter check, so a change that passes locally also passes
  the merge.
- **Alternatives considered:** merging LCOV files (LCOV has no region data, so the regions metric
  would be lost); merging `.profraw` files (rejected: they only merge for identical binaries).

## R5. Mobile builds

- **Decision:** A new guardrail, `mobile`, runs after `coverage`. It builds the library targets of
  the admin-client crates (`cargo build --lib --locked --target <t> -p <crate>…`) for each extra
  target listed in `rust-toolchain.toml`: `aarch64-linux-android`, `x86_64-linux-android`,
  `aarch64-apple-ios`, `aarch64-apple-ios-sim`, and `x86_64-apple-ios`. The admin-client crates are
  declared once, in the root `Cargo.toml` under `[workspace.metadata.xtask] admin-client-crates`,
  starting with `domain` and `application` (FR-005).
- **Rationale:** Building a library produces an `rlib` and never links, so no Android NDK or Xcode
  is needed and the guardrail works on every desktop host, locally and in CI. Listing the targets
  in the toolchain pin installs them automatically and keeps one list. The iOS targets cover
  iPadOS, which uses the same targets.
- **Consequence:** contributors download five additional standard libraries (about 30 MB each) on
  their first build. A future admin-client crate with C code needs the platform SDKs; the feature
  that adds it moves that crate's build to the right runner.
- **Changed on 2026-12-28:** the guardrail is two, `mobile-android` and `mobile-ios`, and CI builds the Android targets on
  Linux and the iOS targets on macOS only. Built on every runner, they took 17 of the 43 minutes of the Windows guardrails
  without a cache. A failure that only a Windows host has is no longer found in CI.
- **Alternatives considered:** `cargo check` (no code generation, so misses some target errors);
  building on platform-specific runners only (needs SDK setup today for no benefit).

## R6. Miri

- **Decision:** The `miri` guardrail reads `allowlist.toml`. With no `[[unsafe]]` entries it stays
  not applicable. Otherwise, for each distinct crate with an entry, it checks that the pinned
  verification toolchain has Miri (`cargo +<toolchain> miri --version`), then runs
  `cargo +<toolchain> miri test --locked -p <crate>`. The toolchain is pinned in the root
  `Cargo.toml` under `[workspace.metadata.xtask] miri-toolchain`, a dated nightly. A missing
  toolchain fails with `rustup toolchain install <toolchain> --component miri`. In CI, a workflow
  step installs that toolchain only when `allowlist.toml` contains an `[[unsafe]]` entry.
- **Rationale:** Implements Principle XIV.5 and research R11 of feature 01 now, as the feature
  description asks, so the first `unsafe` crate only needs its allowlist entry. Contract tests use
  a fake runner for every outcome, since no real `unsafe` crate exists.
- **Pinned:** `nightly-2026-12-14` (rustc 1.102.0-nightly a27f10be2). Checked on 2026-12-16 in
  `https://static.rust-lang.org/dist/2026-12-14/channel-rust-nightly.toml`: `miri-preview` is
  available for `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, and `x86_64-pc-windows-msvc`.

## R7. Scheduled jobs and tracking issues

- **Decision:** `.github/workflows/scheduled.yml` runs on `schedule` and `workflow_dispatch`, only
  when `github.repository == 'CoderByBlood/whisper-cms'` (so forks never open issues). Each job is
  one command, `cargo xtask scheduled <job>`:
  - **audit**, daily at 06:00 UTC: runs the `deny` and `audit` guardrails; their findings are the
    job's findings;
  - **mutants**, weekly on Monday at 07:00 UTC: runs `cargo mutants` (see "Changed on 2026-12-28");
    each line of `mutants.out/missed.txt` and `mutants.out/timeout.txt` is a finding. Exit status
    0, 2 (missed), and 3 (timeouts) are results; any other status is a tool failure.

  The job then synchronizes its tracking issue through the GitHub CLI (`gh`, preinstalled on
  runners, authenticated by the workflow's automatic `GITHUB_TOKEN`, not a stored secret), called
  through `ToolRunner`. The issue is identified by its label (`scheduled-audit` or
  `scheduled-mutants`): with findings, the single open issue with that label is updated (body
  replaced, comment added), or one is opened; with no findings, an open issue is closed with a
  comment. The command exits 1 when there are findings, so the run shows red. Only these jobs get
  `issues: write`.
- **Rationale:** FR-007 and SC-006: one issue per kind of finding, updated rather than duplicated,
  closed when the finding is gone. The label is the identity, so editing a title cannot create
  duplicates. Putting the job in `xtask` makes the issue logic Rust, contract-tested with a fake
  runner, and runnable by a maintainer locally.
- **Alternatives considered:** shell steps calling `gh` directly (untested, platform-specific);
  third-party "create issue" actions (another dependency to pin and trust).
- **Changed on 2026-12-28:** the workspace had come to 26,616 mutants, far more than one job's six
  hours, and the run never got past the tests of the unchanged code: plain `cargo test` also runs the
  timing tests, all at once. Mutation testing now works like this:
  - **A quarter each week.** The hash of a file's path decides its quarter, so files stay in theirs as
    others come and go, and new ones need no list. Testing only what changed in the week would not
    help: a week can change more than a quarter of the code.
  - **On ten machines**, each `cargo xtask mutants --quarter <q> --part <n>/10`. A quarter is about 5,000
    mutants, and one took 13 seconds on average on a developer's Mac; GitHub's machines are slower. The job `mutants` then
    reads what they all found, and changes no issue unless every part finished.
  - **An issue for each quarter**, so that a week replaces only the findings of the files it tested. One
    issue for all could not hold them: GitHub takes 65,536 characters.
  - **With `cargo nextest`**, as the guardrail `tests`, which leaves the timing tests out. It runs no
    doctests, so a mutant that only a doctest would catch is listed.
  - **With the lints as warnings.** They refused many mutants, such as those that no longer use a
    parameter, and no test was asked about them.
  - **With at most 3 GB of memory for each program.** Some mutants make a loop endless that collects something. The
    first trials lost most of their machines to one in `adapter-markup`, which took 10 GB within a minute. Now
    such a test fails, and has caught its mutant. The log says each minute how much memory and disk there is.
  - **With at most ten minutes for a build** (added on 2026-12-29). The compiler works out constants, and a mutant in
    the SDK's `section.rs` made that endless, so that one machine of the first whole trial did not finish. Any
    other mutant was built within 83 seconds, and the unchanged code within 220.
  - **Without line tables**, which take a fifth of the disk: 8 instead of 10 GB for a build.
  - **Without** `testkit` (no part of the product), `whisper` (a mutant takes minutes, as its tests start
    servers and compile plugins), and the SDK's `wasm` module (compiled for WebAssembly alone). The few
    functions that are compiled for Windows or macOS alone are tested, and always listed.

## R8. Required checks

- **Decision:** `.github/required-checks.toml` lists the ruleset to update and the required check
  names: `check (linux)`, `check (macos)`, `check (windows)`, and `coverage`.
  `cargo xtask required-checks apply` reads the named ruleset with `gh api`, replaces or adds its
  `required_status_checks` rule (each check bound to the GitHub Actions app, integration 15368, so
  another app cannot satisfy it), and writes the ruleset back, keeping every other rule. It then
  lists the check runs on the latest commit of `main` and reports any required name that has never
  reported (FR-008, US6 scenario 2).
- **Finding:** `main` is protected today by the repository ruleset "protect main" (pull request
  required, squash or rebase, linear history, no deletion or force push; administrators may
  bypass). It has no required-status-checks rule; this feature adds one.
- **Rationale:** Rulesets are how this repository already protects `main`; updating the existing
  ruleset keeps its other rules and the administrator bypass the maintainer uses. The ruleset is
  changed only when a maintainer runs the command; CI never holds administrator rights.
- **Alternatives considered:** classic branch protection (not used by this repository); a workflow
  that applies the setting (would need an administrator token stored as a secret).

## R9. Workflow validation

- **Decision:** No workflow linter in this feature. GitHub rejects an invalid workflow on push, and
  the feature's own pull request runs every workflow; the pin rule (R3) is checked by `xtask`.
- **Alternatives considered:** `actionlint` and `zizmor` as extra CI jobs (useful, but another
  pair of tools to pin and install for a small number of workflow files; can be added later).
