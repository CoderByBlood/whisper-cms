# Progress: 04. Site configuration and local instance settings

Branch: `004-site-configuration`

- [x] specify — 2026-12-16: spec.md written; quality checklist passes except two clarifications (first commit in `whisper init`, file format)
- [x] clarify — 2026-12-16: 2 questions answered: `whisper init` makes no commit (prints how to make the first signed one); both layers use TOML
- [x] spec approved by the user — 2026-12-16
- [x] plan — 2026-12-16: plan.md, research.md (R1–R14), data-model.md, contracts/ (library-api, whisper-cli), quickstart.md; Constitution Check all Yes or N/A; two spec amendments proposed (links, FR-014)
- [x] plan approved by the user — 2026-12-16, with the two spec amendments (links, FR-014), applied to spec.md
- [x] tasks — 2026-12-16: 43 tasks (T001–T043) by story US1–US4; contract tests before each implementation; both new ports have testkit fakes and conformance suites; no CI-watching task
- [x] analyze — 2026-12-16: fixed 3 HIGH (`whisper init` must refuse a missing parent directory, now in the
  port contract, T027, and T025; implementing tasks T005 and T018 now cite each data-model.md type and setting;
  T022's hostile-Git-config test needed `std::env::set_var`, which is `unsafe`, so it moved to the `whisper init`
  process test) and 1 MEDIUM (`NewSite` fields in data-model.md); rerun: no CRITICAL or HIGH
- [x] implement — 2026-12-16: T001–T043 done. New crates `adapter-config` and `adapter-git`; `whisper validate`
  and `whisper init`. Changes made during implementation: the conformance suites take one implementation and return
  `Result<(), String>` (contracts/library-api.md updated); quickstart §3 now gives the second `init` its own
  `--settings`, because `init` checks the default settings file before the directory, and §6 spells out
  `--settings` so it runs in zsh; `deny.toml` gained reviewed skips for duplicates under `gix` and
  `opentelemetry_sdk`
- [x] gates verified — 2026-12-16: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS: toolchain, fmt,
  clippy, tests, doctests, coverage (100 % lines, regions, functions), mobile (now with `adapter-config`),
  dependency-graph, allowlist, source-rules, deny, audit all pass; Miri not applicable (no `unsafe`)

## Notes

- Quickstart §2–7 run on macOS 2026-12-16: every expected result seen. `init` then `validate` exit 0 with
  `HEAD` on `main` and no commits; both refusals exit 73 and change nothing; the four problems of §4 appear in
  position order with the suggestions, exit 78, and neither bad value is echoed; reordering keys and adding
  comments keeps the fingerprint, and a one-character title change alters it; precedence and the empty variable
  behave as documented, and `hunter2` is never printed; `--site` JSON gives step 5's fingerprint.
