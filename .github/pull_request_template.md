## Description

What does this change do, and why?

## Specification

Spec: `specs/NNN-feature-name/` (spec.md, plan.md, tasks.md) — or "none" for documentation-only
changes and chores.

## Merge gates

See *Merge gates* in `.specify/memory/constitution.md`. Gates for components that don't exist yet
are marked not applicable in the plan's constitution check. Tick each gate that the fast local
checks covered (`cargo xtask check --except performance benchmarks`, and the changed performance and reference tests; see
*Local check* in `docs/contributing/engineering-standards.md`). The required CI checks run every merge gate on
every platform, and the pull request merges only when they pass, even with an administrator bypass.

- [ ] Complies with the constitution: no Safety trade-offs, and the plan's constitution check passes
- [ ] All tasks in `tasks.md` are complete
- [ ] The feature's status line in `docs/features.md` is updated
- [ ] `cargo fmt --check` and `cargo clippy` are clean under the workspace lint table
- [ ] All tests pass on every supported platform
- [ ] Merged coverage is 100 %, with no exclusions and no `#[cfg(test)]` modules in `src/`
- [ ] `dyn` and `unsafe` allowlist checks pass; Miri passes on allowlisted `unsafe` crates
- [ ] `cargo-deny` and `cargo-audit` pass
- [ ] No unexplained regression in the benchmark suite
- [ ] Defect fixes include a test that reproduces the defect
- [ ] `docs/arc42/` updated if architecture changed; diagrams regenerated (`cargo make check-diagrams`)

## Related issues

Closes #
