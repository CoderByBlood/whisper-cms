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
| `docs/README.md` | The index of the documentation, for users and for contributors. |
| `docs/features.md` | The ordered feature roadmap, with each feature's status. |
| `docs/contributing/engineering-standards.md` | Tools, lints, and CI configuration that enforce the constitution. |
| `docs/guide/configuration.md` | The site configuration and local instance settings: schemas, custom taxonomies, content types, and fields, permalinks, locations, and problem codes. |
| `docs/guide/policy.md` | Identities, roles, the action catalogue, Cedar policies, and the policy files' problem codes. |
| `docs/guide/content.md` | Posts, pages, and custom content types: folders, both front matter formats, fields and custom fields, dates, the page hierarchy, taxonomies and their terms, limits, and problem codes. |
| `docs/guide/secrets.md` | The secrets store, where its protection key comes from, the `whisper secret` commands, backup, and exit statuses. |
| `docs/guide/usage.md` | Using the `whisper` commands, including `whisper serve` for running a site, `whisper pull` and `whisper integrity` for the site repository and `whisper rebuild-index`, `whisper content list`, `whisper content render`, `whisper taxonomy list`, `whisper type list`, `whisper address resolve`, and `whisper redirect list` for the content index. |
| `docs/schemas/` | JSON Schemas of command output, such as `whisper type list --format json`, `whisper content render --format json`, `whisper address resolve --format json`, `whisper redirect list --format json`, and `whisper serve --format json`. |
| `docs/contributing/observability.md` | Errors, logs, metrics, and exit statuses. |
| `docs/arc42/` | Architecture documentation (arc42) — the rationale behind the constitution. |
| `docs/arc42/workspace.dsl` | Structurizr C4 model (context, container, component, and deployment views). |
| `docs/flows/` | PlantUML activity diagrams for the runtime flows in arc42 section 06. |
| `docs/diagrams/` | Rendered SVGs — generated, never edited by hand. |
| `crates/` | The Cargo workspace: `domain`, `application`, the adapters (`adapter-config`, `adapter-git`, `adapter-index`, `adapter-markup`, `adapter-policy`, `adapter-secrets`, `adapter-signing`, `adapter-telemetry`), `testkit`, the `whisper` binary, and `xtask` (the local guardrails). |
| `allowlist.toml`, `deny.toml` | Reviewed `dyn` and `unsafe` uses, and the dependency policy. |
| `scripts/` | Documentation and project tooling. |

## Workflow

Features are built in the order listed in [`docs/features.md`](docs/features.md), where each
feature's status line records its progress. Run `/next-feature` to start or resume the next one:
it runs the steps below and pauses for your review after the spec and after the plan. To run the
steps by hand:

0. Create the feature branch from an up-to-date `main`, named after the feature's number
   (`git switch -c 014-short-name` for feature 14), and set the feature's status to
   `In progress`. `/speckit-specify` does not create branches in this repository; pass it
   `SPECIFY_FEATURE_DIRECTORY=specs/014-short-name` so the spec folder uses the same number.
1. `/speckit-specify <feature description>` — write the specification (what and why).
2. `/speckit-clarify` *(optional)* — resolve ambiguities in the spec.
3. `/speckit-plan` — produce the technical plan, including the constitution check.
4. `/speckit-checklist` *(optional)* — generate requirement-quality checklists.
5. `/speckit-tasks` — break the plan into ordered, testable tasks.
6. `/speckit-analyze` *(optional)* — cross-check spec, plan, and tasks for consistency.
7. `/speckit-implement` — execute the tasks, then set the feature's status to `Implemented` in
   the same pull request once every applicable merge gate passes.

`cargo xtask check` runs every guardrail locally, the same way CI does; see
[CONTRIBUTING](CONTRIBUTING.md#running-the-local-check) for the tools it needs.

Amend project principles with `/speckit-constitution`, and update the matching `docs/arc42/`
section in the same change.

The plan, spec, and tasks templates are customized in `.specify/templates/overrides/`. Overrides
replace the core templates completely, so after upgrading Spec Kit, compare them with the new core
templates in `.specify/templates/` and carry over any upstream improvements.

### Spec Kit CLI

The `/speckit-*` skills need no CLI, but upgrading Spec Kit or adding its extensions does. Install
the CLI with [uv](https://docs.astral.sh/uv/), pinned to the version recorded in
`.specify/init-options.json`:

```sh
uv tool install specify-cli --from "git+https://github.com/github/spec-kit.git@v1.5.0"
specify check
```

To upgrade, reinstall with `--force` at the new version tag, run
`specify init --here --integration claude` to refresh the scripts, templates, and skills, review
the diff (keep `.specify/memory/constitution.md` and the overrides), and update
`speckit_version` in `.specify/init-options.json`.

## Generating architecture diagrams

Diagram generation uses [cargo-make](https://github.com/sagiegurari/cargo-make) tasks defined in
`Makefile.toml`:

```sh
cp .env.example .env        # then set PLANTUML_JAR and STRUCTURIZR_CLI
cargo make validate-diagrams
cargo make generate-diagrams   # cleans, then renders docs/arc42/workspace.dsl and docs/flows/*.puml
cargo make check-diagrams      # fails if committed SVGs are out of date with their sources
```

Requires [PlantUML](https://plantuml.com/download), the
[Structurizr CLI](https://docs.structurizr.com/cli), [Graphviz](https://graphviz.org/), Java,
and Python 3.

## License

Apache-2.0 — see [LICENSE](LICENSE).
