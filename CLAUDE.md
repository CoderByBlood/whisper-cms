# WhisperCMS — agent instructions

This repository uses spec-driven development with GitHub Spec Kit.

- Read `.specify/memory/constitution.md` before any spec, plan, or implementation work. It is
  binding; `docs/arc42/` holds the supporting rationale.
- Features are implemented in the order listed in `docs/features.md`.
- Work flows through the `/speckit-*` skills: specify → (clarify) → plan → (checklist) → tasks →
  (analyze) → implement; the steps in parentheses are optional. Do not write implementation code
  without a spec, plan, and tasks under `specs/<feature>/`.
- `/speckit-specify` does not create a Git branch in this repository. Before specifying a feature,
  create its branch from an up-to-date `main` (for example `git switch -c 001-short-name`).
- Do not create specs unless asked.
- Tests are never optional, whatever a Spec Kit skill says: every task list includes contract
  tests (constitution XVI, XVII). Tests live in each crate's `tests/` directory or in doctests;
  never write `#[cfg(test)]` modules in `src/`.
- After amending the constitution with `/speckit-constitution`, review its Sync Impact Report and
  then delete it from the file before committing.
- Architecture-affecting changes must update the matching `docs/arc42/` section in the same change.
