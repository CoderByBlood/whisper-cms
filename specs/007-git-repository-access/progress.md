# Progress: 007. Git repository access

Branch: `007-git-repository-access`

- [x] specify — 2026-12-17: spec.md written; 2 clarifications open
- [x] clarify — 2026-12-17: 2 questions answered: add `whisper pull`; HTTPS token only (SSH refused until later)
- [x] spec approved by the user — 2026-12-17, as written; FR-016b amended during analysis (any environment for `whisper secret` until the repository exists, so a private remote's token can be stored before the first clone) and the amendment approved by the user the same day
- [x] plan — 2026-12-17: plan.md, research.md (R1–R13), data-model.md, contracts/, quickstart.md; Constitution Check all rows answered, no violations
- [x] plan approved by the user — 2026-12-17: as written, including the three deny.toml changes (webpki-root-certs licence exception; hashbrown@0.14 and windows-link@0.100 skips)
- [x] tasks — 2026-12-17: 41 tasks (T001–T041) after analysis; contract tests before implementation in every story; fakes and conformance suite for the three ports in testkit
- [x] analyze — 2026-12-17: first run 1 CRITICAL, 3 HIGH, 3 MEDIUM, 1 LOW. Fixed: no token could be stored before the first clone (FR-016b amended, user-approved; `SiteEnvironments`); `whisper pull` loaded `site.toml` before cloning (`load_settings`, CLI contract); FR-015 refused path had no error (`GitError::RefusedPath`, reads take `&str`); missing `EnvironmentRequired`; tests for an empty remote, a clone that is not a site, and a process-level token sweep (SC-006). Second run: no CRITICAL or HIGH; open LOW: `DamagedObject` and `ChangedFile` name no environment (a pack spans environments; changed files belong to the checked-out branch)
- Amended during implementation, 2026-12-17, approved by the user: FR-016a and research R3 gain an
  optional local setting `repository_certificate` (a PEM certificate authority for HTTPS remotes),
  so the binary can reach a self-hosted Git server with a private authority and the process tests
  can reach a token-protected remote.
- [x] implement — 2026-12-17: all 41 tasks done. Changes from the plan, recorded in research.md, data-model.md, and the contracts: the `repository_certificate` setting (approved amendment above); a clone fetches only the default branch; an unfinished update is finished by the pull's own update; integrity walks each environment's history itself instead of `verify_integrity` and `gix-fsck` (the `fsck` feature is dropped); a remote `HEAD` that names no branch is refused; reads decode each tree on the path so damage is not reported as not found; a directory with untracked files in the way of a file stops the update instead of being deleted; `--environment` is checked before cloning
- [x] gates verified — 2026-12-17: `cargo llvm-cov clean --workspace && cargo xtask check` passes on macOS and in the Linux container (Ubuntu 24.04, pinned toolchain, unlocked GNOME Keyring): toolchain, fmt, clippy, tests, doctests, coverage (100 % of lines, regions, and functions), mobile, dependency-graph, allowlist, source-rules, deny, audit; miri not applicable (no `unsafe`). Clippy for Windows (`x86_64-pc-windows-gnu` with MinGW in the container, whole workspace) is clean after one fix. The required CI checks enforce the gates on every platform before merge, including the Windows tests, which cannot run here

## Notes

- 2026-12-17, T041: the Windows lint uses the GNU target, because the MSVC target needs Microsoft's
  SDK headers for the C dependencies (`aws-lc-sys`, new here, and `psm`/`stacker`). It found
  `clippy::unnecessary_wraps` on the Windows-only `permissions`, now an `expect` with a reason.
  The Linux gate needs the keyring unlocked with a non-empty password
  (`printf whisper | gnome-keyring-daemon --unlock`); with an empty one the Secret Service test
  fails with "result not returned from SS API".

- 2026-12-17, T040: quickstart sections 2–5 run on macOS with a debug build. Every expectation
  held after three corrections to the quickstart itself: `whisper init` does not commit, so the
  source needs a first commit; after a clone `production` is `current` and only `staging` is
  `created` (clone fetches the default branch); and the working-copy edit must keep `site.toml`
  valid, since an invalid one stops `whisper integrity` with 78 as the CLI contract says.
  `whisper integrity` left every file under the instance byte-for-byte unchanged (SC-005).

- 2026-12-17, T003: `cargo build -p adapter-git -p testkit` in the Linux container (Ubuntu 24.04,
  pinned toolchain) succeeded: `aws-lc-sys` builds there. `rcgen` is built on `aws-lc-rs` rather
  than its default `ring`, which would have duplicated `getrandom` and `windows-sys`.
