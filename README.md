# WhisperCMS

A Rust-based content engine with whispers of WordPress — built to be **the safest and fastest
CMS, full stop.**

This repository is developed with **spec-driven development** using
[GitHub Spec Kit](https://github.com/github/spec-kit). There is currently no implementation code:
every feature starts as a specification, becomes a plan, then tasks, then code.

## Repository layout

| Path | Purpose |
| ---- | ------- |
| `.specify/memory/constitution.md` | Non-negotiable project principles. Every spec and plan is checked against it. |
| `.specify/templates/` | Templates for specs, plans, tasks, and checklists. |
| `.specify/scripts/` | Helper scripts used by the Spec Kit commands. |
| `.claude/skills/` | Spec Kit commands for Claude Code (`/speckit-*`). |
| `specs/` | Feature specifications, one directory per feature (created by `/speckit-specify`). |
| `docs/arc42/` | Architecture documentation (arc42) — the rationale behind the constitution. |
| `docs/workspace.dsl` | Structurizr C4 model (context, container, component, and deployment views). |
| `docs/flows/` | PlantUML activity diagrams for the runtime flows in arc42 section 06. |
| `docs/diagrams/` | Rendered SVGs — generated, never edited by hand. |
| `scripts/` | Documentation and project tooling. |

## Workflow

Features are built in the order listed in [`docs/features.md`](docs/features.md). For each one:

0. Create the feature branch from an up-to-date `main` (`git switch -c NNN-short-name`).
   `/speckit-specify` does not create branches in this repository.
1. `/speckit-specify <feature description>` — write the specification (what and why).
2. `/speckit-clarify` *(optional)* — resolve ambiguities in the spec.
3. `/speckit-plan` — produce the technical plan, including the constitution check.
4. `/speckit-checklist` *(optional)* — generate requirement-quality checklists.
5. `/speckit-tasks` — break the plan into ordered, testable tasks.
6. `/speckit-analyze` *(optional)* — cross-check spec, plan, and tasks for consistency.
7. `/speckit-implement` — execute the tasks.

Amend project principles with `/speckit-constitution`, and update the matching `docs/arc42/`
section in the same change.

The plan, spec, and tasks templates are customized in `.specify/templates/overrides/`. Overrides
replace the core templates completely, so after upgrading Spec Kit, compare them with the new core
templates in `.specify/templates/` and carry over any upstream improvements.

## Generating architecture diagrams

Diagram generation uses [cargo-make](https://github.com/sagiegurari/cargo-make) tasks defined in
`Makefile.toml`:

```sh
cp .env.example .env        # then set PLANTUML_JAR and STRUCTURIZR_CLI
cargo make validate-diagrams
cargo make generate-diagrams   # cleans, then renders docs/workspace.dsl and docs/flows/*.puml
cargo make check-diagrams      # fails if committed SVGs are out of date with their sources
```

Requires [PlantUML](https://plantuml.com/download), the
[Structurizr CLI](https://docs.structurizr.com/cli), [Graphviz](https://graphviz.org/), Java,
and Python 3.

## License

Apache-2.0 — see [LICENSE](LICENSE).
