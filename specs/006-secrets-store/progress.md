# Progress: 06. Secrets store

Branch: `006-secrets-store`

- [x] specify — 2026-12-17: spec.md written; quality checklist passes except three clarifications (key source, environments, access)
- [x] clarify — 2026-12-17: 3 questions answered: platform credential store on desktops and admin clients, operator-supplied key file or variable on servers; secrets scoped by the site's environments; managing secrets is a local operator action, reading limited to reviewed trusted components
- [x] spec approved by the user — 2026-12-17, as written; FR-006 amended during analysis (Android keystore from feature 41, key file until then) and the amendment approved by the user the same day. Plan and tasks already matched it, so neither needed redoing
- [x] plan — 2026-12-17: plan.md, research.md (R1–R12), data-model.md, contracts/ (library-api, whisper-cli), quickstart.md; Constitution Check answered, IV.8 (per-instance store) and XVIII (Android platform key until feature 41, TD-16) justified in Complexity Tracking; no spec amendments
- [x] plan approved by the user — 2026-12-17, as written: per-instance store under IV.8; Android platform key deferred to feature 41 (TD-16)
- [x] tasks — 2026-12-17: 41 tasks (T001–T041) by story US1, US4, US2, US3, US5; contract tests before each implementation; the two new ports (`SecretsStore`, `KeySource`) have testkit fakes and conformance suites; no CI-watching task
- [x] analyze — 2026-12-17: first run 4 HIGH, 6 MEDIUM, 2 LOW, no CRITICAL. Fixed: FR-006 amended for Android (user-approved); key file owner-only check (`KeyFileExposed`, 78); explicit data-model citations in T005/T008; prompt branch tested under `script`; FR-002, FR-011, FR-017 and FR-019 tests; `FileSecretsStore::interrupted` in the contract; T014 Android claim removed; unprovokable-error rule. Second run: no CRITICAL or HIGH; open MEDIUM M7 (IV.8 wording, optional constitution clarification)
- [x] implement — 2026-12-17: T001–T041 done. Design changes recorded in data-model.md and contracts/: `stage_new` (the source generates the staged key), `exists` and `check_key` on `SecretsStore`, `NewSecret`, `Full` and `KeyNotReplaceable` errors, exit statuses mapped in `crates/whisper/src/secret.rs` rather than `main.rs`; the settings file now renders the `[secrets]` table
- [x] gates verified — 2026-12-17: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit pass; miri not applicable (no `unsafe`). Clippy also clean for the Linux and Windows targets of `adapter-secrets`. The required CI checks enforce the gates on every platform before merge, including the Linux Secret Service and Windows Credential Manager tests that cannot run here (the platform-store tests, an unreachable Secret Service on Linux, and an account Credential Manager refuses on Windows); they were checked with clippy for those targets only

## Notes

- 2026-12-17, T040: quickstart sections 2–5 run on macOS (Keychain platform key) and every
  expected result held: two `set`s and a two-row `list` with no values; 0 matches of the values in
  the store; `-rw-------` store in a `drwx------` directory; exits 2 for an unknown and for a
  missing `--environment`; rotate, remove, and 65 for a second remove; 65 for an altered byte, 77
  for a wrong key, 69 for an unset variable; platform `rekey` still opens; `new-key` 73 on an
  existing file; `rekey --new-key-file` then 77 until the settings name the file, then 0; `rekey`
  without a file then 2. The quickstart's prerequisites were corrected to keep the real `HOME`
  (macOS needs it for the login keychain), and its `grep` to read the binary store (`-a`). The
  Keychain entry was removed afterwards.
- 2026-12-17, after the first CI run of PR #59:
  - Linux: CI's GNOME Keyring was started with an empty password, which creates no login keyring
    and so no default collection; every Secret Service call failed. The CI command (and
    CONTRIBUTING, engineering standards) now uses a throwaway non-empty password. Reproduced and
    confirmed fixed with the full gate in a local Ubuntu 24.04 container (Podman).
  - Windows: tests passed, but the per-platform coverage check found five places only Unix tests
    reached. Fixed with cross-platform tests (a store path that is a directory, a key file in the
    CLI, unreadable standard input), a key-file privacy check with no Windows-only branch, and, with
    the user's approval, the `portable-pty` dev-dependency so the prompt test runs in a ConPTY on
    Windows (and a pty on Unix, replacing the `script` test). No `allowlist.toml` entry was needed:
    no trait-object type is written in workspace code.
  - A test helper now ignores a broken pipe when `whisper` exits before reading its input (a race
    seen once in the Linux container).
