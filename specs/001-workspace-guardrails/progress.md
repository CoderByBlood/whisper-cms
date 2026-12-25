# Progress: 001. Workspace skeleton and local guardrails

Branch: `001-workspace-guardrails`

- [x] specify — 2026-12-16: spec.md written, quality checklist passed
- [x] clarify — 2026-12-16: nothing to clarify (no markers; licences, toolchain, test lints, testkit, and mobile scope were decided before the spec)
- [x] spec approved by the user — 2026-12-16; SC-001 changed during analysis by the user's decision (other platforms verified by feature 02's CI)
- [x] plan — 2026-12-16: plan, research, data model, contracts, quickstart; constitution check passes with one justified deviation (xtask crate, I.1)
- [x] plan approved by the user — 2026-12-16: also approved spec changes to FR-001 (adds `xtask`) and FR-013 (`testkit` tests arrive with its first fake)
- [x] tasks — 2026-12-16: 49 tasks; contract tests precede implementation in every phase
- [x] analyze — 2026-12-16: fixed 3 HIGH (field citations in T016 and T031; SC-001 scoped to the development platform with feature 02 verifying the others, by the user's decision) and 5 MEDIUM/LOW (deny before deny.toml, fixture toolchain pin, US1 test wording, banned-list and Miri tests, xtask and adapter fixtures); re-run found no CRITICAL or HIGH
- [x] implement — 2026-12-16: all 49 tasks done. Spec-document changes made during implementation,
  all within the approved scope: contracts/xtask-lib.md updated to the built API (non-empty
  `Findings`, `check_with` with progress callback and banned-list text, `parse_allowlist` takes the
  root to check `plan` files); contracts/whisper-cli.md updated to clap's actual output (no-argument
  run is an `error:` with usage; the empty command list is omitted from help). Two fixtures added
  beyond T025 (`crate-outside-layout`, `domain-dev-depends-on-application`) so every layout rule is
  tested.
- [x] gates verified — 2026-12-16: `cargo xtask check` on a clean copy of the branch (only files
  a commit would contain, empty build cache): 11 PASS (toolchain, fmt, clippy, tests, doctests,
  coverage 100 % lines/regions/functions, dependency-graph, allowlist, source-rules, deny, audit),
  `miri` N/A (no `[[unsafe]]` entries), exit 0, 23 s (SC-005: under 5 min). Not yet applicable:
  tests and merged coverage on every platform (feature 02, per SC-001), Miri (first `[[unsafe]]`
  entry), benchmarks (17). arc42 05, 08.14, and 09 (AD-041) updated.

## Quickstart results (T048)

- §1: `cargo build --workspace` builds with 1.100.1 and no warnings; `whisper --help` and
  `--version` exit 0; `whisper frobnicate` prints `error: unexpected argument 'frobnicate' found`
  and exits 2; `cargo xtask check` passes as above.
- §2 cases 1–10: covered by xtask contract tests against fixture workspaces (all pass).
- §2 cases 11–17, by hand on a scratch copy: `unsafe` in `whisper` fails clippy and allowlist;
  `.unwrap()` in `src/` fails clippy; in a `#[test]` function passes; in a `tests/` helper fails
  clippy; an undocumented public function fails clippy (`missing_docs`); `#[allow]` and a
  reasonless `#[expect]` fail clippy; a misformatted file fails fmt. No lint-table change needed.
- §2 cases 18–22, by hand: a GPL-3.0 path dependency fails deny (licences); `smallvec = "=1.6.0"`
  fails deny (advisories) and audit (RUSTSEC-2021-0003); a `"*"` dependency fails deny (bans); an
  untested public function in `domain` fails coverage, naming `domain/src/lib.rs: 9-11`; with
  `cargo-deny` hidden, deny fails with `cargo install --locked cargo-deny`.
- §3: coverage is 100 % for every crate.
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); one mention of the engine in `research.md` updated.
