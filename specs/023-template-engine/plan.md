# Implementation Plan: Template Engine

**Branch**: `023-template-engine` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/023-template-engine/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

A new runtime adapter, `adapter-templates`, renders `jinja` templates with `minijinja`, behind a guard of our own (research R1):

- **What the guard does.** It lexes each template's delimiters, structure, and expression tokens. It refuses what the language must
  not do (R2). It walks the HTML to give every output the escaper of its place, refusing places where none is safe (R3). It then
  hands minijinja the rewritten template, with its own escaping replaced by our formatter, no built-in filters, no macros, and a fuel budget (R6).
- **The manifest.** A theme names its language in `extension.toml` (`template_language`, R16).
- **When templates are compiled.** Within the one package check, so validate, install, and serve decide alike; a loaded theme keeps
  them (R8).
- **Contexts.** `domain::template::Value`, whose cleaned HTML comes only from the host's markup port (R4).
- **The port.** `TemplateEngine` in `application`, which does not mention minijinja (R9), so another language can be added behind it
  later.
- **For authors.** `whisper theme render` lets them try a template (R12).

Visitors still get today's answers, because theme routing is feature 25.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional
style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**:

- `minijinja` 3.1 (new; default features off, with `multi_template`, `fuel`, `std_collections`, and `debug` for the spans of errors), in
  `adapter-templates` only.
- Already in the workspace: `jiff` and `url` (`adapter-templates`), `html5ever` (its tests), `toml` (`adapter-config`), and
  `serde_json` (`whisper`).

**Storage**: none. Compiled templates live in memory for the life of a server.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: `TemplateLanguage`, `TemplateName`, `Value`, `CleanedHtml`, `FILTERS`, `RenderFailure`; the rules of
  `template_language`.
- `application`: template problems within `check_package`, with `FakeTemplates`; `LoadedExtension::templates`; `templates::render`
  and its telemetry.
- `adapter-templates`:
  - the conformance suite: every tag, filter, and test; each refused construct; each escaper and refused place; branches, layouts,
    partials, circles, depth; every limit and failure; mapped positions;
  - property tests: SC-001 (10,000 in the suite), and the guard on random input.
- `whisper`:
  - `theme render` end to end;
  - validate, install, and serve with good and broken themes;
  - the documentation's examples with checked-in bytes (SC-005);
  - the timing tests `templates_timing` (SC-001's million, SC-002 to SC-004), and the benchmark `templates/render`.

**Target Platform**: server on macOS, Windows, Linux. `minijinja` has no platform code; the mobile builds of the core crates continue.

**Project Type**: `domain`, `application`, the new adapter `adapter-templates`, `adapter-config`, `testkit`, `xtask` (banned crates,
request path), and the binary `whisper`.

**Performance Goals**:
- A typical post page renders in ≤ 1 ms at p95 (SC-002), and 100 templates compile in ≤ 100 ms (SC-003).
- A template that exhausts its work stops within 100 ms (SC-004).
- Rendering takes at most 4× the instructions of a hand-written function that builds the same page (SC-008): measured at
  3.0×, and checked by the benchmarks on Linux, which count instructions (R14).

**Constraints**: the limits of research R6. No context value is ever logged.

**Scale/Scope**: one active theme per site (25), of up to 1,000 templates; every installed theme is compiled at a check or start.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan
is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety, the highest. Every output is escaped for its place, and places that cannot be escaped safely are refused. Nothing can mark a value safe, and templates run no code and see only their context. Every rendering is bounded. Performance is next: templates are compiled once, rendering is measured (SC-002), and a site without a theme pays nothing (SC-007). |
| 2 | Evidence that new abstractions are zero-cost | VIII | `TemplateEngine` is used through generics with an associated `Templates`, so we write no box or `dyn`. The engine is a zero-sized value; environments exist only for loaded themes with templates. Evidence: the benchmark `templates/render` against a hand-written function, the timing tests `templates_timing`, and the `serving` benchmark unchanged (R14). |
| 3 | Crates added or changed, circle of each, edges inward | I | **Added:** `adapter-templates` (adapter circle), which depends on `application` and `domain`. **Changed:** `domain`, `application`, `adapter-config`, `testkit`, `xtask` (lists only), `whisper`. No edge between adapters. `minijinja` joins `banned-core-crates.toml` as the category `template-engine`. |
| 4 | New `dyn` uses | II | None in our code. minijinja keeps objects as trait objects internally, behind its `Object` trait, which we implement; that is the type erasure of an external crate's API, which II.2 allows, and it needs no line on the allowlist. |
| 5 | New dependencies | III | `minijinja`, the established Jinja engine for Rust (R1): Apache-2.0; no dependencies in this configuration; a work budget for untrusted templates. One principal maintainer, so an approved exception to III.3 (TD-50). The version is pinned to a minor release, and an update must pass the conformance suite and the checked-in example bytes. |
| 6 | Data stores | IV | None. |
| 7 | Extension write paths | V | None: templates only produce HTML for the host to send. |
| 8 | No model on the request path | VI | Yes: `adapter-templates` is added to `crates/xtask/request-path.toml` now, before feature 25 puts it on the path. It reaches no model crate. |
| 9 | Trust boundaries and capabilities | IX | IX.1: templates are untrusted; the host checks, bounds, and escapes them. IX.2: they run in the host, not the sandbox, so the host bounds them with counted fuel, output, and depth (R6); a failure ends only its rendering (IX.8). IX.5: no extension code is called; templates are data. IX.6: only themes have templates and `template_language`. IX.7: templates are compiled only at a check or start; there are no macros, no `eval`, and no evaluation of text as a template (minijinja's `macros` feature is off, and names of partials must be literal). IX.10: templates are files of the signed package, read as checked. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: templates come from installed packages in the site repository; `template_language` is validated. |
| 11 | Deterministic, no global mutable state | XI | Yes. Fields are sorted; numbers and dates are formatted by our filters with fixed rules; limits are counted. Templates are compiled at start, never per request (XI.1). An update of `minijinja` cannot change output unnoticed (R1, R13). |
| 12 | Administration local-first | XII | Yes: `whisper theme render` works offline on a folder. |
| 13 | Tracing, typed errors, containment | XIII | Yes: span, counter, and duration (R10); typed `TemplateProblem` and `RenderFailure`. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: the value types and filter table are in `domain`; the guard is pure functions. |
| 16 | Contracts and their tests | XVI | contracts/. `TemplateEngine` is new, with its fake and conformance suite in `testkit`; `CheckPorts` and `LoadedExtension` change. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. |
| 18 | Platforms and how each is built and tested | XVIII | Server crates are tested on macOS, Windows, and Linux in CI; the checked-in bytes of SC-005 are compared on each. |
| 19 | Within core scope | Scope | Yes: arc42 05 names the template engine as a runtime adapter of the core. |
| 20 | Quality targets affected | Targets | Extension isolation, request latency, startup, determinism, error transparency, extension API; scenarios S-01 and P-02, and a new scenario for escaping. |
| 21 | Merge gates switched on / not applicable | Gates | **Extended:** timing tests (`templates_timing`), benchmarks (`templates/render`), hostile values and templates. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, allowlists, source rules, deny, audit, mobile builds, dependency graph, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 04 (templates compiled at load); 05 (`adapter-templates`, `TemplateEngine`, `CheckPorts`); 06 (startup compiles themes' templates; the startup diagram); 08 (escaping, the template language, limits); 09 (AD-084 to AD-086); 10 (a scenario for escaping); 11 (R-28, TD-48 to TD-50); 12 (glossary: Template language, Context, Partial, Layout, Block, Escaper, Guard). |

New decisions:

- **AD-084**: Theme templates are written in a template language that the host owns and the manifest names. `jinja` is rendered by
  `minijinja` behind a guard of our own.
- **AD-085**: Escaping is chosen when compiling, by the place of each output. Places without a safe escaper are refused, and only
  host-cleaned HTML is ever output unescaped.
- **AD-086**: Templates are compiled as part of the package check, and a loaded theme keeps them for the life of the server.

New risk:

- **R-28**: a mistake in the guard's lexer or state machine could let a value escape its place, or a construct of minijinja that the
  guard does not know could slip through. Mitigated by the conformance suite, the million-value test parsed by a browser-grade
  parser, property tests of the guard, and minijinja built without the features we refuse.

New technical debt:

- **TD-48**: no values in `<script>` (including JSON-LD) or `<style>`.
- **TD-49**: dates show English month and day names.
- **TD-50**: `minijinja` has one principal maintainer.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `TemplateLanguage`, `TemplateName`, `Value`, `CleanedHtml`, `TemplateLimits`, `RenderFailure`, `FILTERS` | domain | types | data-model.md, contracts/library-api.md |
| `Manifest::template_language` | domain | type | research R16 |
| `TemplateEngine`, `TemplateSource`, `TemplateProblem`, `templates::render` | application | port, fn | contracts/library-api.md |
| `CheckPorts` (changed), `LoadedExtension` (changed), `ProblemCode` (changed) | application | types | contracts/library-api.md |
| The `jinja` template language | adapter-templates | language | contracts/template-languages.md |
| `template_context` | adapter-config | fn | contracts/library-api.md |
| `extension.toml` `template_language` | application | file format | research R16 |
| `whisper theme render`; `extension validate`, `install`, `validate`, `serve` (output extended) | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `minijinja` 3.1 (new) | adapter-templates | Parses and renders `jinja` templates under a fuel budget | The established Jinja engine in Rust; no dependencies with default features off; Apache-2.0; TD-50 for its single principal maintainer |
| `jiff` (workspace) | adapter-templates | Dates in a time zone, `strftime` | Already the workspace's time library |
| `url` (workspace) | adapter-templates | Percent-encoding | Already in the workspace |
| `html5ever` (workspace) | adapter-templates, tests only | Parses rendered pages in the escaping tests | Already used by `adapter-markup` |
| `serde_json` (workspace) | whisper | Reads JSON contexts | Already a dependency of `whisper` |
| `toml` (workspace) | adapter-config | Reads TOML contexts | Already `adapter-config`'s |

## Project Structure

### Documentation (this feature)

```text
specs/023-template-engine/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/{library-api,template-languages,whisper-cli}.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/template.rs, src/template/{language,name,value,filters,limits}.rs (new), src/extension/manifest.rs
├── application/
│   ├── src/templates.rs, src/templates/{port,render}.rs (new)
│   └── src/extensions/{check,contents,load,manifest}.rs, src/configuration/problem.rs, src/telemetry/catalogue.rs
├── adapter-templates/ (new)
│   ├── src/{lib,lex,html,rewrite,graph,environment,filters,escape,object,errors}.rs
│   └── tests/it/{conformance,escaping,refused,limits,problems}.rs
├── adapter-config/src/template_context.rs (new)
├── testkit/src/{fakes,conformance}/templates.rs, src/random_templates.rs (new)
├── xtask/banned-core-crates.toml, xtask/request-path.toml
└── whisper/
    ├── src/theme_render.rs (new), src/{cli,validate,serve}.rs, src/extension/{validate,install,report}.rs
    └── tests/it/{templates,templates_timing}.rs (new), tests/benchmarks/templates.rs (new)
docs/
├── templates.md (new), extensions.md, usage.md, changelog.md, engineering-standards.md
├── schemas/{theme-render (new),extension-report}.schema.json
├── flows/WhisperCMS-Flow-Server-Startup.puml, workspace.dsl
└── arc42/04–06, 08–12
```

**Structure Decision**: one new adapter crate, where arc42 05 places the template engine. Pure types are in `domain`, and the port and
the package check in `application`; only the adapter knows minijinja.

## Spec Changes (approved 2026-12-20, applied)

1. **FR-021**: `whisper theme render` gains `--time-zone ZONE` (default UTC), since without a site the `date` filter needs a zone.
2. **FR-012 and US2 scenario 3**: "all problems at once" holds for every problem the guard finds in every template. Only the first
   syntax error *inside an expression* in each template is reported, because minijinja stops there; later ones are found on the next
   check (R10).
3. **FR-016 and US3 scenario 2**: nesting of partials and layouts beyond 32 is refused when the theme is checked
   (`template-too-deep`), not when it renders. Names of partials must be literal, so the depth is known in advance, which is stronger
   than stopping a rendering.

## Complexity Tracking

No deviations. `minijinja`'s single principal maintainer is an approved exception to III.3, recorded as TD-50.
