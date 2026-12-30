# WhisperCMS

A Rust-based content engine with whispers of WordPress.

**Nobody can change your site over the internet.** Every change is a signed commit, and your server
checks who made it and whether they may. Plugins run locked in, with only the rights you gave them.

This holds as long as the keys of those who may sign, and the server's own machine, are in safe hands.
Whoever can write to your Git repository, but has no such key, cannot change what the server shows.

A site is a Git repository of Markdown files, settings, and signed extensions. One program, `whisper`,
checks it and serves it. WhisperCMS is being built, feature by feature, and is not ready for production.

## What it can do today

- **Serve a site** with posts, pages, content types of its own, taxonomies, archives, scheduled posts, permanent
  addresses, redirects, and media, over HTTPS with a certificate that it obtains itself, and HTTP/2.
- **Take only signed changes**: it verifies who signed each commit, and that the site's policy lets them change what they changed.
- **Run themes and plugins** in a sandbox, where each can do only what the site grants it. Each has settings, which the site
  gives it. Plugins handle events, propose changes to pages, tell each other what happens, answer at addresses of their own,
  such as for webhooks, and call the services that the site permits.
- **Show it with a theme** that comes with WhisperCMS, or with one of your own, with search and feeds.
- **Build and test extensions** in Rust or AssemblyScript.

An app to write and administer with, and comments, are among what is still to come: the
[roadmap](docs/features.md) has every feature, in order, with its status. For now, content is
written in files and committed with Git.

## Try it

It runs on macOS, Windows, and Linux. There are no packages yet, so build it with [Rust](https://rustup.rs/):

```sh
cargo build --release
```

[Using WhisperCMS](docs/guide/usage.md) goes from there to a site that is served, and the [documentation](docs/README.md) has a guide for each part.

## Repository layout

The project is developed with **spec-driven development** using [GitHub Spec Kit](https://github.com/github/spec-kit): every feature starts as
a specification, becomes a plan, then tasks, then code.

| Path | Purpose |
| ---- | ------- |
| `.specify/memory/constitution.md` | Non-negotiable project principles. Every spec and plan is checked against it. |
| `.specify/templates/` | Templates for specs, plans, tasks, and checklists. |
| `.specify/scripts/` | Helper scripts used by the Spec Kit commands. |
| `.claude/skills/` | Skills for Claude Code: `/next-feature`, and the Spec Kit commands (`/speckit-*`). |
| `specs/` | Feature specifications, one directory per feature. |
| `docs/README.md` | The index of the documentation, for users and for contributors. |
| `docs/features.md` | The ordered feature roadmap, with each feature's status. |
| `docs/changelog.md` | What changed, for users. |
| `docs/guide/usage.md` | Using the `whisper` commands, from creating a site to serving it. |
| `docs/guide/configuration.md` | The site configuration and local instance settings: schemas, custom taxonomies, content types, and fields, permalinks, locations, and problem codes. |
| `docs/guide/content.md` | Posts, pages, and custom content types: folders, both front matter formats, fields and custom fields, dates, the page hierarchy, taxonomies and their terms, limits, and problem codes. |
| `docs/guide/components.md` | Components and patterns in the text of posts: using them, offering them in a plugin, and showing them in a theme. |
| `docs/guide/live-content.md` | What a running server takes up without a restart, what it does with a change that fails, and how the host of your repository tells it of new commits. |
| `docs/guide/https.md` | Certificates that the server obtains, those of your own, and servers behind a proxy. |
| `docs/guide/secrets.md` | The secrets store, where its protection key comes from, the `whisper secret` commands, backup, and exit statuses. |
| `docs/guide/policy.md` | Identities, roles, the action catalogue, Cedar policies, grants of extensions, and the policy files' problem codes. |
| `docs/guide/extensions.md` | Installing, writing, testing, and publishing plugins, with the manifest, the sandbox, and the host interface. |
| `docs/guide/default-theme.md` | The theme that comes with WhisperCMS: a new site, a page at its front, and whom the site trusts. |
| `docs/guide/menus.md` | Making menus for a site, and showing them in a theme. |
| `docs/guide/media.md` | Pictures, galleries, and files to download, from the site or a service. |
| `docs/guide/discovery.md` | The sitemap, `robots.txt`, keeping a site out of search results, and the icon. |
| `docs/guide/widgets.md` | Placing widgets beside the content, showing them in a theme, and offering them in a plugin. |
| `docs/guide/child-themes.md` | Changing some parts of another theme, without code. |
| `docs/guide/themes.md` | Choosing, writing, and testing a theme. |
| `docs/guide/templates.md` | The language of a theme's templates. |
| `docs/schemas/` | JSON Schemas of what commands print with `--format json`: serving, addresses, redirects, rendered content, content types, and reports and tests of extensions and themes. |
| `docs/contributing/engineering-standards.md` | Tools, lints, and CI configuration that enforce the constitution. |
| `docs/contributing/observability.md` | Errors, logs, metrics, and exit statuses. |
| `docs/arc42/` | Architecture documentation (arc42) — the rationale behind the constitution. |
| `docs/arc42/workspace.dsl` | Structurizr C4 model (context, container, component, and deployment views). |
| `docs/flows/` | PlantUML activity diagrams for the runtime flows in arc42 section 06. |
| `docs/diagrams/` | Rendered SVGs — generated, never edited by hand. |
| `crates/` | The Cargo workspace, listed below. |
| `sdk/assemblyscript/` | The extension SDK for AssemblyScript. |
| `package.json`, `index.ts`, `endpoint.ts`, `entry.ts`, `service.ts`, `sitemap.ts` | What makes this repository installable as the npm package `@whispercms/sdk`. |
| `allowlist.toml`, `deny.toml` | Reviewed `dyn` and `unsafe` uses, and the dependency policy. |
| `benchmark-explanations.toml` | Why a benchmark costs more than it did. |
| `scripts/` | Documentation and project tooling. |

| Crate | Purpose |
| ----- | ------- |
| `domain` | The rules, without input or output. |
| `application` | The use cases, and the ports that they reach the outside through. |
| `adapter-acme` | Obtains certificates from an authority. |
| `adapter-cache` | Keeps rendered content in memory. |
| `adapter-config` | Reads settings, manifests, and test files. |
| `adapter-git` | The site repository. |
| `adapter-http` | The web server. |
| `adapter-index` | The content index. |
| `adapter-markup` | Turns Markdown into safe HTML. |
| `adapter-ops` | Remembers what a server served and told its plugins last. |
| `adapter-outbound` | Calls services for plugins, through a proxy if there is one. |
| `adapter-policy` | Evaluates policy with Cedar. |
| `adapter-sandbox` | Runs extensions in WebAssembly sandboxes. |
| `adapter-secrets` | The encrypted secrets store. |
| `adapter-signing` | Verifies signatures. |
| `adapter-telemetry` | Diagnostics and metrics. |
| `adapter-templates` | Compiles and renders templates. |
| `adapter-toolchain` | Builds extensions with `cargo` or the AssemblyScript compiler. |
| `adapter-wasm` | Checks modules without running them. |
| `sdk`, `sdk-test` | The extension SDK for Rust, `whispercms`, and `whispercms-test` for its tests. |
| `testkit` | Fakes and conformance suites for tests. |
| `whisper` | The program. |
| `xtask` | The local guardrails, `cargo xtask check`. |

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
   the same pull request, once every task is done and the
   [fast local checks](docs/contributing/engineering-standards.md#local-check) pass. It merges once the required CI checks pass.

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

The whole program is free under this license and stays so. No safety function will ever cost extra.
