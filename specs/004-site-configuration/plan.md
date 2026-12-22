# Implementation Plan: Site Configuration and Local Instance Settings

**Branch**: `004-site-configuration` | **Date**: 2026-12-16 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/004-site-configuration/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Give every instance two checked configuration layers and the two commands that create and check
them.

- **Domain types:** `domain::configuration` holds the site configuration and local instance
  settings as value types that cannot be built invalid, plus the configuration fingerprint
  (SHA-256 of a canonical encoding).
- **Validation:** `application::configuration` declares both schemas as data and validates a
  format-neutral parsed document against them, collecting every problem with its position, never
  echoing setting values. Use cases `load`, `load_site`, and `init` work through two new ports,
  `ConfigurationFiles` and `RepositoryInitializer`.
- **Adapters:** a new `adapter-config` parses TOML (`toml` 1.2, with positions and every syntax
  error), reads files safely, writes the commented starter files, and computes the per-platform
  default settings location. A new `adapter-git` creates repositories with `gix`, always on branch
  `main` and with no commit.
- **Commands:** `whisper validate` (human or JSON report, exit 0 or 78; `--site` for CI) and
  `whisper init` (exit 0 or a new status, 73, with full rollback on failure).
- **Test support:** fakes and conformance suites for both ports in `testkit`; property tests for
  the fingerprint; a golden fingerprint checked on all three CI platforms.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `url` 2.5, `jiff` 1.1 (bundled time-zone database), `sha2` 0.11 in `domain`; `strsim` 0.11 in `application`; `toml` 1.2 in `adapter-config`; `gix` 0.91 (`sha1` only) in `adapter-git`; dev-only `proptest` 1 and `tempfile` 3 (Dependency Register)

**Storage**: Files only: `site.toml` in the site repository and the local settings file. No data store (Principle IV): the site directory reserves room beside `repository/` for the stores of later features.

**Testing**: Contract tests in each crate's `tests/` directory and doctests (Principle XVI); 100 % line/region/function coverage merged across platforms (Principle XVII); conformance suites for both new ports, run against fakes and real adapters; property tests and a golden value for the fingerprint; process tests for both commands with an isolated environment

**Target Platform**: `whisper`, `adapter-config`, `adapter-git`: macOS, Windows, Linux. `domain`, `application`, and `adapter-config` also build for Android, iOS, iPadOS (`adapter-config` joins `admin-client-crates`).

**Project Type**: domain (configuration types), application (schemas, validation, use cases, ports), two new adapters, testkit, binary (`whisper`)

**Performance Goals**: Loading and validating a 1,000-line `site.toml` in under 50 ms (SC-003), measured by a test

**Constraints**: Offline only (no network in this feature); problems never contain setting values; file reads bounded to 1 MiB; `whisper init` never overwrites and never commits; configuration loaded once per command

**Scale/Scope**: Two files, two schemas of 6 and 3 settings; later features add sections

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety (invalid configuration never runs, credentials refused and never echoed, bounded reads, no overwrites) and UX (actionable problems, two-command start). Performance is bounded by SC-003. No other effect. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Both ports are generic (static dispatch). The value types are newtypes. Validation runs once per command; SC-003 is measured by a test. Benchmarks start with feature 10. |
| 3 | Crates added or changed, circle of each, edges inward | I | `domain` (domain), `application` (application → domain), new `adapter-config` (adapter → application, domain), new `adapter-git` (adapter → application, domain), `testkit` (→ application, domain), `whisper` (binary → adapter-config, adapter-git, adapter-telemetry, application, domain). All edges point inward; `gix` is in the banned `git` category and is reachable only from `adapter-git`, which the `dependency-graph` guardrail checks. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | Dependency Register. All MIT, Apache-2.0, or Unlicense/MIT, with no advisories at planning time. `gix` brings about 130 crates into `adapter-git` only; any duplicate versions it adds get `deny.toml` skips with reasons. |
| 6 | Data stores | IV | N/A: files in Git and one local settings file. The site directory layout reserves room for later stores. |
| 7 | Extension write paths | V | N/A. |
| 8 | No model on the request path | VI | Yes: no request path or model code. |
| 9 | Trust boundaries and capabilities | IX | Configuration files are untrusted input: reads are bounded to 1 MiB, UTF-8 is checked, `site.toml` must not be a link, and every value passes a domain constructor. Repository addresses with passwords or `https` user names are refused, as are unencrypted `http://` and `git://` (research R11). Problems and logs never contain setting values (research R2, R14). No network access. Secrets stay out of configuration until the secrets store (06). |
| 10 | Content/configuration only through Git | X | Yes. The site configuration is read only from the site repository; local settings cannot override it (FR-012) and are never committed. Both are TOML, schema-checked before use, and versioned by `schema`. `whisper init` makes no commit, so the signed-commit rule (X.2) is met by the operator's first signed commit; writing commits arrives with feature 45. |
| 11 | Deterministic, no global mutable state | XI | Yes. Configuration is loaded once per command, before other work. The fingerprint depends only on validated values; time zones use the bundled database and repositories are created with isolated Git settings, so results do not depend on the machine. No globals: environment variables are read once by `whisper` and passed in. |
| 12 | Administration local-first | XII | Yes: everything works offline, and every recoverable error is an actionable problem (XII.4). The validation code builds for every admin-client platform. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.configuration.load` and metric `whisper.configuration.load.duration` (research R14); every error is a `thiserror` enum; `init` rolls back on failure. No external calls, so circuit breaking does not apply yet. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes. Value types, schemas, validation, suggestions, title derivation, fingerprinting, TOML-to-document conversion, rendering, and default-location rules are pure functions. File and Git I/O are confined to the two adapters and `whisper`. The fakes use a `Mutex` (interior mutability in `testkit`, reason stated on the item). |
| 16 | Contracts and their tests | XVI | `contracts/library-api.md`, `contracts/whisper-cli.md`. Ports `ConfigurationFiles` and `RepositoryInitializer` each have a `testkit` fake and conformance suite, run against the fake and the real adapter. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. Rollback paths are reached through fakes that fail at each step; adapter I/O failures through read-only directories on Unix and missing parents on every platform; each platform's default-location rule through the pure function. Errors from `gix` that cannot be provoked are passed through as one `InitializeError` with its message, not matched per kind. |
| 18 | Platforms and how each is built and tested | XVIII | Everything builds and tests on macOS, Windows, and Linux in CI; the golden fingerprint must match on all three. `domain`, `application`, and `adapter-config` build for every mobile target through `mobile`. |
| 19 | Within core scope | Scope | Yes: Principles X and XI require schema-checked, versioned configuration loaded at startup. |
| 20 | Quality targets affected | Targets | Startup (SC-003, timed test), determinism (SC-004, property and golden tests), error transparency (SC-002, defect catalogue tests), coverage (100 %). |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds (now including `adapter-config`), dependency graph, allowlists, source rules, deny, audit, and arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (10), index-rebuild equivalence (17), request-path invariants (18), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-config` and `adapter-git` in the crate structure; Local Persistence), 06 (startup steps 1 and 3 name the files and the fingerprint), 08.4 (rewritten: layers, precedence, schema versions, fingerprint, file safety), 09 (new AD-044 "Configuration in TOML, validated in the application circle" and AD-045 "Use gitoxide for Git"), 12 (glossary: configuration fingerprint, site directory, local instance settings). No diagram changes. |

## Spec amendments

Found during research, approved with the plan on 2026-12-16, and applied to spec.md.

- **Edge case (links):** "Site configuration that is a link pointing outside the repository:
  refused" becomes "Site configuration that is a link: refused". Refusing every link is simpler,
  gives the same result on every platform, and still lets the repository alone determine the
  configuration. The settings file may still be a link, as container platforms mount it that way
  (research R10).
- **FR-014:** "independent of the current directory" gains "except that relative paths given as
  command-line options or environment variables are resolved against it, as command-line users
  expect". Relative paths inside the settings file are still resolved against the file's own
  directory (research R7).

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `SiteTitle`, `SiteDescription`, `BaseAddress`, `TimeZoneName`, `EnvironmentName`, `BranchName`, `Environments`, `SiteConfiguration`, `Fingerprint`, `SchemaVersion`, `SiteDirectory`, `RemoteAddress`, `RepositorySource`, `InstanceSettings`, `InvalidValue` | domain | public types | data-model.md rules; errors name the rule, never the value |
| `Document` types, `Field`, `SITE_SCHEMA`, `SETTINGS_SCHEMA`, `Problem`, `ProblemCode`, `Problems`, `Invalid` | application | public types | data-model.md |
| `validate_site`, `validate_settings`, `starter_title` | application | public fn | Every problem, in position order, at most 50 per file |
| `load`, `load_site`, `init`, `Overrides`, `SettingsLocation`, `LoadedConfiguration`, `NewSite`, `CreatedSite`, `InitError` | application | use cases | All-or-nothing load; `init` rollback |
| `ConfigurationFiles` | application | port trait | Conformance suite in `testkit` |
| `RepositoryInitializer` | application | port trait | Conformance suite in `testkit` |
| `CONFIGURATION_LOAD_DURATION` | application | catalogue entry | `whisper.configuration.load.duration` |
| `TomlFiles`, `parse`, `render_site_configuration`, `render_settings`, `Platform`, `default_settings_path`, `MAX_FILE_SIZE` | adapter-config | public items | research R1, R7, R10 |
| `GixRepositories` | adapter-git | adapter | `HEAD` is `refs/heads/main`, no commit, isolated from Git configuration |
| `FakeConfigurationFiles`, `FakeRepositoryInitializer`, `conformance::configuration_files`, `conformance::repository_initializer` | testkit | fakes / conformance | Port behavior |
| `whisper validate`, `whisper init`, instance options, exit status 73 | whisper | CLI | `contracts/whisper-cli.md` |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `url` 2.5 | domain | Parse and normalize base addresses and remote repository addresses | servo; MIT/Apache-2.0; no advisories; WHATWG-conformant; pure Rust, builds on every mobile target |
| `jiff` 1.1 (`std`, `tzdb-bundle-always`) | domain | Validate and canonicalize IANA time-zone names with a bundled database | BurntSushi; Unlicense/MIT; no advisories; deterministic across hosts (research R4); feature 11 uses it for scheduling |
| `sha2` 0.11 | domain | Configuration fingerprint | RustCrypto; MIT/Apache-2.0; no advisories; pure Rust |
| `strsim` 0.11 | application | "Did you mean" suggestions | MIT; already in the lock file through `clap`; pure Rust, no `unsafe` |
| `toml` 1.2 (`parse`) | adapter-config | Parse TOML with spans and recoverable errors | toml-rs; MIT/Apache-2.0; no advisories; already a workspace dependency (xtask) |
| `gix` 0.91 (default features off, `sha1`) | adapter-git | Create repositories; feature 07 extends it to reading | Byron/gitoxide; MIT/Apache-2.0; no advisories; pure Rust; used by Cargo (research R8) |
| `proptest` 1 | adapter-config (dev) | Property tests for the fingerprint | proptest-rs; MIT/Apache-2.0; dev-only |
| `tempfile` 3 | adapter-config, adapter-git, testkit, whisper (dev) | Temporary directories for file and process tests | Stebalien; MIT/Apache-2.0; dev-only |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| — | — | — | — |

No `dyn` and no `unsafe`.

## Project Structure

### Documentation (this feature)

```text
specs/004-site-configuration/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── library-api.md
│   └── whisper-cli.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/
│   ├── src/configuration.rs, src/configuration/{site,settings,fingerprint,invalid}.rs
│   └── tests/configuration.rs
├── application/
│   ├── src/configuration.rs, src/configuration/{document,schema,problem,validate,load,init,ports}.rs
│   ├── src/telemetry/catalogue.rs           # + CONFIGURATION_LOAD_DURATION
│   └── tests/configuration.rs, configuration_docs.rs (R12), load.rs, init.rs
├── adapter-config/                          # new adapter crate
│   ├── Cargo.toml
│   ├── src/lib.rs, parse.rs, files.rs, render.rs, location.rs
│   └── tests/parse.rs, files.rs, render.rs, location.rs, fingerprint_properties.rs, conformance.rs
├── adapter-git/                             # new adapter crate
│   ├── Cargo.toml
│   ├── src/lib.rs
│   └── tests/initialize.rs, conformance.rs
├── testkit/
│   ├── src/fakes/{configuration_files,repository_initializer}.rs
│   ├── src/conformance/{configuration_files,repository_initializer}.rs
│   └── tests/configuration_conformance.rs
└── whisper/
    ├── src/cli.rs (instance options, validate, init), src/validate.rs, src/init.rs, src/report.rs (+73)
    └── tests/validate.rs, init.rs
docs/
├── configuration.md                         # new: published schemas and starter file (FR-005)
├── observability.md                         # exit status 73; catalogue row
├── engineering-standards.md                 # admin-client-crates; dependency notes
└── arc42/05, 06, 08, 09, 12
Cargo.toml                                   # workspace dependencies; admin-client-crates
deny.toml                                    # any skips gix needs, with reasons
```

**Structure Decision**: Adds two crates in the adapter circle, each implementing one application
port: `adapter-config` (files and TOML) and `adapter-git` (repositories), with edges
`adapter-config → application, domain`, `adapter-git → application, domain`, and
`whisper → adapter-config, adapter-git`. The `init` use case orchestrates both ports, so neither
adapter depends on the other.

## Complexity Tracking

No deviations.
