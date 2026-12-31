# WhisperCMS — agent instructions

This repository uses spec-driven development with GitHub Spec Kit.

- Read `.specify/memory/constitution.md` before any spec, plan, or implementation work. It is
  binding; `docs/arc42/` holds the supporting rationale.
- Features are implemented in the order listed in `docs/features.md`. The next feature is the
  first one whose status line is not `Implemented`. Use `/next-feature` to start or resume it.
- Work flows through the `/speckit-*` skills: specify → (clarify) → plan → (checklist) → tasks →
  (analyze) → implement; the steps in parentheses are optional. Do not write implementation code
  without a spec, plan, and tasks under `specs/<feature>/`.
- A feature's branch and spec folder use its three-digit number from `docs/features.md`: feature 14
  → branch `014-short-name` and `specs/014-short-name/`. `/speckit-specify` does not create
  branches here, so create the branch from an up-to-date `main` first, and pass
  `SPECIFY_FEATURE_DIRECTORY=specs/0NN-short-name` so Spec Kit doesn't pick its own number.
- Keep the feature's status line in `docs/features.md` current: set it to
  `In progress — specs/0NN-short-name/` when the spec is created, and to
  `Implemented — specs/0NN-short-name/` only when every task is done and the fast local checks
  pass, in the feature's own pull request, before it is pushed. Never mark a feature Implemented
  otherwise. The fast local checks are `cargo xtask check --except performance benchmarks` on your
  own machine, plus by name the feature's new or changed functional and performance tests that need a
  release build, and its reference tests with `cargo xtask reference`
  (`docs/contributing/engineering-standards.md`, *Local check*). The required CI checks run every merge gate on
  every platform: never merge a pull request, even with an administrator bypass, until they pass
  on its latest commit.
- Each feature's `specs/0NN-short-name/progress.md` records the SDD steps finished and the user's
  approvals; check a step only when it is complete, and an approval only when the user gave it.
- Do not create specs unless asked.
- Tests are never optional, whatever a Spec Kit skill says: every task list includes contract
  tests (constitution XVI, XVII). Tests live in each crate's `tests/` directory or in doctests;
  never write `#[cfg(test)]` modules in `src/`. Shared port fakes and conformance suites live in
  the `testkit` crate, which other crates use only as a dev-dependency.
- `docs/contributing/engineering-standards.md` names the toolchain, lints, dependency policy, allowlists, and
  CI that enforce the constitution; follow it, and never change it in a way that stops a MUST rule
  from being enforced.
- After amending the constitution with `/speckit-constitution`, review its Sync Impact Report and
  then delete it from the file before committing.
- Architecture-affecting changes must update the matching `docs/arc42/` section in the same change.
