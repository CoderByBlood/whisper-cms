---

description: "Tasks for feature 004: site configuration and local instance settings"
---

# Tasks: Site Configuration and Local Instance Settings

**Input**: Design documents from `/specs/004-site-configuration/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US4 in spec.md). The domain types, the
document and problem types, both ports, and their fakes and conformance suites are foundational,
because every story uses them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- Tests live in each crate's `tests/` directory or in doctests; no `#[cfg(test)]` in `src/`. Test
  helpers that are not `#[test]` functions must not use `unwrap`, `expect`, `panic!`, or indexing.
- `whisper` is tested through its process; tests read the binary path from
  `env!("CARGO_BIN_EXE_whisper")`, run in a `tempfile` directory, and set or clear `HOME`,
  `APPDATA`, `XDG_CONFIG_HOME`, and every `WHISPER_*` variable, so no test touches real settings.
- Generic functions stay branch-free; decisions live in non-generic functions, and library errors
  that cannot be provoked are not given their own arms (feature 01 coverage lesson).
- Every public item has rustdoc stating behavior, errors, and effects (Principle XV.7).
- Rules are cited as `data-model.md` `Type` (for example `data-model.md SiteTitle`); the rule
  lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies and the two new crates

- [x] T001 Add to `[workspace.dependencies]` in `Cargo.toml`: `url = "2.5"`, `jiff` (default features off; `std`, `tzdb-bundle-always`), `sha2 = "0.11"`, `strsim = "0.11"`, `gix` (default features off; `sha1`), `proptest = "1"`, `tempfile = "3"`; give the existing `toml` entry the features `adapter-config` needs (`parse`); add `adapter-config` to `admin-client-crates` in `[workspace.metadata.xtask]` (plan Dependency Register, research R1, R4, R8)
- [x] T002 [P] Create `crates/adapter-config/` (`Cargo.toml` with workspace lints and dependencies `application`, `domain`, `toml`; dev-dependencies `testkit`, `proptest`, `tempfile`; `src/lib.rs` with crate docs) and `crates/adapter-git/` (`Cargo.toml` with `application`, `domain`, `gix`; dev-dependencies `testkit`, `tempfile`; `src/lib.rs` with crate docs)
- [x] T003 [P] Add `url`, `jiff`, `sha2` to `crates/domain/Cargo.toml`; `strsim` to `crates/application/Cargo.toml`; `tempfile` (dev) and `application`/`domain` use in `crates/testkit/Cargo.toml` as needed; `adapter-config`, `adapter-git` to `crates/whisper/Cargo.toml` (dev: `tempfile`). Run `cargo xtask check` for `deny` and `dependency-graph`; add any `deny.toml` duplicate skips `gix` needs, each with a reason

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Types and ports every story uses

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [x] T004 [P] Write contract tests in `crates/domain/tests/configuration.rs` for every constructor at, inside, and outside each bound: `data-model.md SchemaVersion`, `SiteTitle`, `SiteDescription`, `BaseAddress` (including normalization: `https://Example.com` equals `https://example.com/`), `TimeZoneName` (canonical name; suggestion for `Europe/Lodon`), `EnvironmentName`, `BranchName`, `Environments` (count bounds, `DuplicateBranch`), `SiteDirectory`, `RemoteAddress`, `RepositorySource`, `InstanceSettings`; that every `InvalidValue` message contains no rejected value; equal configurations give equal `Fingerprint`s, any changed value a different one; and a golden test pinning the fingerprint of one fixed configuration to a literal `sha256:` string (`data-model.md` Fingerprint encoding, research R6, SC-004)
- [x] T005 Implement `domain::configuration` in `crates/domain/src/configuration.rs` and `crates/domain/src/configuration/{invalid,site,settings,fingerprint}.rs`: `InvalidValue` and the value types with their constructors, each enforcing its row in `data-model.md` Domain types: `SchemaVersion`, `SiteTitle`, `SiteDescription`, `BaseAddress`, `TimeZoneName`, `EnvironmentName`, `BranchName`, `Environments`, `SiteConfiguration`, `Fingerprint`, `SiteDirectory`, `RemoteAddress`, `RepositorySource`, `InstanceSettings`; the `SITE_SCHEMA`/`SETTINGS_SCHEMA` versions, `SITE_CONFIGURATION_FILE`, `REPOSITORY_DIRECTORY`, and `SiteConfiguration::fingerprint` with the documented encoding; re-export from `crates/domain/src/lib.rs` (contracts/library-api.md `domain::configuration`)
- [x] T006 [P] Write contract tests in `crates/application/tests/configuration.rs` for the document and problem types: `Position` ordering, `Problems` keeps at most `MAX_PROBLEMS_PER_FILE` in position order and counts the rest, `ProblemCode::as_str` gives each kebab name in `data-model.md ProblemCode`, `Invalid`'s `Display` counts problems and files
- [x] T007 Implement `crates/application/src/configuration.rs` with `document.rs`, `problem.rs`, and `ports.rs` (`ConfigurationFiles`, `Links`, `ReadError`, `Prepared`, `WriteError`, `WriteErrorKind`, `RepositoryInitializer`, `InitializeError`), re-exported from `crates/application/src/lib.rs` (contracts/library-api.md `application::configuration`, ports)
- [x] T008 [P] Implement the conformance suites `crates/testkit/src/conformance/configuration_files.rs` and `crates/testkit/src/conformance/repository_initializer.rs`, exactly the behaviors listed under each port in contracts/library-api.md; register them in `crates/testkit/src/conformance/mod.rs`
- [x] T009 [P] Implement `FakeConfigurationFiles` (in-memory documents and written values; `fail_on(Step)` makes one named operation fail once; `Mutex` with a reason on the item) and `FakeRepositoryInitializer` (records paths; can fail) in `crates/testkit/src/fakes/{configuration_files,repository_initializer}.rs`; register in `crates/testkit/src/fakes/mod.rs`
- [x] T010 Run both conformance suites against both fakes in `crates/testkit/tests/configuration_conformance.rs`, plus tests for `fail_on`

**Checkpoint**: Domain types, ports, fakes, and suites exist; `cargo xtask check` passes

---

## Phase 3: User Story 1 - Validate a site's configuration before it is served (Priority: P1) 🎯 MVP

**Goal**: `whisper validate` checks the settings and site configuration and reports every problem
with file, position, setting, expectation, and fix; `--site` checks a repository alone.

**Independent Test**: A valid site exits 0 with a fingerprint; copies with one defect each exit 78
naming the defect and its position; three defects in one file are all reported.

### Tests for User Story 1 ⚠️

- [x] T011 [P] [US1] Write tests in `crates/adapter-config/tests/parse.rs` for `parse`: positions of keys and values (1-based, columns in characters, including after multi-byte text), every value kind mapping to `Value`, and several syntax errors in one file all returned with positions, including a duplicate key (research R1)
- [x] T012 [P] [US1] Write tests in `crates/adapter-config/tests/files.rs` for `TomlFiles::read`: `NotFound`; `TooLarge` at `MAX_FILE_SIZE + 1` bytes and acceptance at exactly `MAX_FILE_SIZE`; `NotUtf8` with its position; `ByteOrderMark`; `IsLink` with `Links::Refused` and success with `Links::Allowed` (Unix; on Windows where links cannot be created, the test is skipped by detecting creation failure, not by `cfg`); `Syntax`; `Unreadable` for a directory path (research R10)
- [x] T013 [P] [US1] Write tests in `crates/application/tests/validate.rs` for `validate_site` and `validate_settings` with hand-built `SourceFile`s: each `data-model.md` Site configuration and Local instance settings row (required, kind, default, rule); `unknown-setting` with a suggestion when Jaro–Winkler ≥ 0.8 and none otherwise; `missing-setting`; `wrong-type`; `invalid-value` from each `InvalidValue`; `unsupported-schema` newer and older; `duplicate-branch`; several independent problems reported together in position order; no problem text contains any string value from the input (research R2, R3, FR-006–FR-010)
- [x] T014 [P] [US1] Write tests in `crates/application/tests/load.rs` for `load` and `load_site` with `FakeConfigurationFiles` and `testkit::FakeMetrics`: all-or-nothing results, each `ReadError` mapped to its `ProblemCode` with the file path, `site.toml` read with `Links::Refused` and settings with `Links::Allowed`, problems from the settings file stop before `site.toml` is read, and `LoadedConfiguration.files` lists both files
- [x] T015 [P] [US1] Write process tests in `crates/whisper/tests/validate.rs`: valid site (exit 0, `checked` lines, `configuration is valid`, fingerprint); each defect in a catalogue covering every `ProblemCode` reachable from files (exit 78, `error[code]`, `-->` path:line:column, `= expected`, `= help` where given); more than 50 problems (`… and N more problems`); `--format json` matching contracts/whisper-cli.md in both outcomes; `--site <repo>` checks only `site.toml` and refuses instance options with exit 2 (SC-002, FR-017–FR-019)
- [x] T016 [P] [US1] Write `crates/application/tests/configuration_docs.rs`: reads `docs/guide/configuration.md` and checks that every `Field` in `SITE_SCHEMA` and `SETTINGS_SCHEMA` has a table row with the same name, type, and required flag (research R12)

### Implementation for User Story 1

- [x] T017 [US1] Implement `parse` (TOML via `toml::de::DeTable::parse_recoverable` to `Node`, spans to `Position`) in `crates/adapter-config/src/parse.rs` and `TomlFiles::read` with the size, UTF-8, byte-order-mark, and link rules in `crates/adapter-config/src/files.rs` (research R1, R10)
- [x] T018 [US1] Implement `SITE_SCHEMA`, `SETTINGS_SCHEMA`, and `Field` in `crates/application/src/configuration/schema.rs`, and `validate_site`/`validate_settings` (one schema walker, domain constructors, cross-field rules, suggestions with `strsim`) in `crates/application/src/configuration/validate.rs` (one `Field` per row of the `data-model.md` Site configuration table: `schema`, `site.title`, `site.description`, `site.base_address`, `site.time_zone` with default `"UTC"`, `environments`; and of the Local instance settings table: `schema`, `site_directory`, `repository`)
- [x] T019 [US1] Implement `load` and `load_site` in `crates/application/src/configuration/load.rs` (`data-model.md` Load states), resolving relative settings-file paths against the file's directory
- [x] T020 [US1] Add the `validate` subcommand, instance options, and `--format`/`--site` to `crates/whisper/src/cli.rs`; implement `crates/whisper/src/validate.rs` (build `SettingsLocation` and `Overrides`, call `load`/`load_site` with `TomlFiles` and the telemetry metrics, render the human report on standard output or problems on standard error, or the JSON report with `serde_json`); map `Invalid` to exit 78 in `crates/whisper/src/report.rs`
- [x] T021 [US1] Write `docs/guide/configuration.md`: both schemas as tables (name, type, required, default, allowed values), where each file lives, the problem codes, and the starter file; link it from `docs/contributing/engineering-standards.md` or `CONTRIBUTING.md` where configuration is mentioned

**Checkpoint**: US1 is usable on a hand-written site: `whisper validate` and `--site` work end to end

---

## Phase 4: User Story 2 - Create a new site (Priority: P1)

**Goal**: `whisper init <dir>` creates the site directory, an empty repository on `main`, a
commented starter `site.toml`, and the settings file, or nothing at all.

**Independent Test**: `init` then `validate` passes; `init` again refuses with exit 73 and changes
nothing; a failure at any step leaves nothing behind.

### Tests for User Story 2 ⚠️

- [x] T022 [P] [US2] Write tests in `crates/adapter-git/tests/initialize.rs`: the repository's `HEAD` is `refs/heads/main` and it has no commits, read back with `gix`; then run the `RepositoryInitializer` conformance suite against `GixRepositories` in `crates/adapter-git/tests/conformance.rs` (research R8)
- [x] T023 [P] [US2] Write tests in `crates/adapter-config/tests/render.rs`: `render_site_configuration` output parses and validates back to the same `SiteConfiguration` and fingerprint, explains every setting in a comment, and includes commented-out `description` and environment examples; same round trip for `render_settings`; then run the `ConfigurationFiles` conformance suite against `TomlFiles` in `crates/adapter-config/tests/conformance.rs`, plus write failures in a read-only directory (Unix) and under a missing parent
- [x] T024 [P] [US2] Write tests in `crates/application/tests/init.rs` with both fakes: the six steps in research R9 in order; refusal for a non-empty directory and for an existing settings file before anything is created; for each step, a failure at that step removes everything created before it and returns the first error; `starter_title` for ordinary names, names with control characters and surrounding whitespace, names longer than 200 characters, and empty results (`My site`) (contracts/whisper-cli.md `--title`)
- [x] T025 [P] [US2] Write process tests in `crates/whisper/tests/init.rs`: `init` on a missing and on an empty directory (output lines, next steps, files present, `validate` then passes); default settings location and `--settings`/`WHISPER_SETTINGS`; `--title`, `--base-address`, `--time-zone`, `--repository`, and invalid values for each (exit 2); with `HOME` and `GIT_CONFIG_GLOBAL` pointing at a Git configuration that sets `init.defaultBranch = trunk`, the repository's `HEAD` is still `refs/heads/main` (set on the child process, because `std::env::set_var` is `unsafe` in edition 2024 and the workspace forbids `unsafe`); a non-empty directory, an existing settings file, and a directory whose parent does not exist (exit 73, nothing created or changed); a settings path under a read-only directory on Unix (exit 73, site directory removed); no network use (SC-001, FR-020–FR-024)

### Implementation for User Story 2

- [x] T026 [US2] Implement `GixRepositories` in `crates/adapter-git/src/lib.rs` with `ThreadSafeRepository::init_opts`, a work tree, and `open::Options::isolated()`; map every `gix` error to one `InitializeError` with its message (research R8)
- [x] T027 [US2] Implement `render_site_configuration` and `render_settings` in `crates/adapter-config/src/render.rs`, and the write, prepare, and remove methods of `TomlFiles` in `crates/adapter-config/src/files.rs` (create-new writes; a failed write removes its file; `prepare_directory` creates only the last path component, so a missing parent is refused; settings parents created as needed)
- [x] T028 [US2] Implement `NewSite`, `CreatedSite`, `InitError`, `init`, and `starter_title` in `crates/application/src/configuration/init.rs` (research R9)
- [x] T029 [US2] Add the `init` subcommand to `crates/whisper/src/cli.rs` and implement `crates/whisper/src/init.rs` (build `NewSite` from options, call `init` with `TomlFiles` and `GixRepositories`, print the output from contracts/whisper-cli.md); add `ExitStatus::CannotCreate` (73) and map `InitError` to it in `crates/whisper/src/report.rs`

**Checkpoint**: A new user goes from nothing to a valid site with two commands

---

## Phase 5: User Story 3 - Configuration is loaded once, the same way every time (Priority: P2)

**Goal**: Fixed precedence, deterministic loading, and a formatting-independent fingerprint that
matches on every platform; invalid configuration stops commands before work.

**Independent Test**: Equivalent files give equal fingerprints on all three platforms; a setting
from several sources resolves by the documented precedence.

### Tests for User Story 3 ⚠️

- [x] T030 [P] [US3] Write `crates/adapter-config/tests/location.rs`: `default_settings_path` for `MacOs`, `Windows`, and `Other` (with and without `XDG_CONFIG_HOME`, and `None` when the needed variable is missing or empty), on every runner through the `Platform` argument (research R7)
- [x] T031 [P] [US3] Write `crates/adapter-config/tests/fingerprint_properties.rs` with `proptest`: generated valid configurations rendered with random key order, whitespace, comments, and equivalent spellings parse, validate, and give equal fingerprints; changing any one value changes it; a 1,000-line `site.toml` (comments and blank lines around valid settings) loads and validates in under 50 ms (research R13, SC-003, SC-004)
- [x] T032 [P] [US3] Write process tests in `crates/whisper/tests/validate.rs` (precedence section): option beats variable beats file; an empty variable counts as unset; relative option paths resolve against the current directory and relative file paths against the file's directory, so running from two directories gives the same result; a named missing settings file fails while the default may be absent when `--site-dir` is given; with no settings anywhere, the message names every place looked and suggests `whisper init`; the fingerprint printed equals the golden value from T004 for the same file (FR-011–FR-016, SC-006)
- [x] T033 [P] [US3] Write tests in `crates/application/tests/load.rs` (telemetry section) with `testkit::telemetry::capture`: `load` opens span `whisper.configuration.load` with `layer` and `outcome`, records `whisper.configuration.load.duration` with `outcome = valid` or `invalid`, and no captured field or message contains a setting value (research R14, FR-025)

### Implementation for User Story 3

- [x] T034 [US3] Implement `Platform`, `Platform::current`, and `default_settings_path` in `crates/adapter-config/src/location.rs`
- [x] T035 [US3] In `crates/whisper/src/validate.rs` and `crates/whisper/src/cli.rs`, resolve the settings location (option, variable, default), drop empty variables, make option and variable paths absolute against the current directory, and load once before any other work
- [x] T036 [US3] Add `CONFIGURATION_LOAD_DURATION` to `crates/application/src/telemetry/catalogue.rs` and the catalogue table in `docs/contributing/observability.md`; record it and open the span in `crates/application/src/configuration/load.rs`

**Checkpoint**: Loading is deterministic and observable; the golden fingerprint matches in CI on every platform

---

## Phase 6: User Story 4 - Keep machine-specific settings out of the site repository (Priority: P3)

**Goal**: Local settings cannot hold site settings or credentials, and two instances of one site
report the same fingerprint.

**Independent Test**: Different local settings for one repository give the same fingerprint; a site
setting in local settings and a credential in an address are refused without echoing them.

### Tests for User Story 4 ⚠️

- [x] T037 [P] [US4] Extend `crates/application/tests/validate.rs`: each site setting name in local settings gives `site-setting-in-local-settings`; an `https` address with a user name or password gives `credential-in-address`; `http://` and `git://` give `insecure-address`; SSH forms with a user name are accepted (`data-model.md RemoteAddress`, research R11)
- [x] T038 [P] [US4] Write process tests in `crates/whisper/tests/validate.rs` (instances section): two settings files with different site directories pointing at copies of one repository report the same fingerprint; a credential planted in every text setting of both files and in `--repository`/`WHISPER_REPOSITORY` never appears in standard output, standard error, or JSON output of `validate` and `init` (SC-005)

### Implementation for User Story 4

- [x] T039 [US4] Add the `site-setting-in-local-settings`, `credential-in-address`, and `insecure-address` mappings to `crates/application/src/configuration/validate.rs` (from `InvalidValue::Credentials` and `InvalidValue::Insecure`)

**Checkpoint**: All four stories work independently

---

## Phase 7: Polish & Cross-Cutting Concerns

- [x] T040 [P] Update `docs/contributing/observability.md` (exit status 73), `docs/contributing/engineering-standards.md` (`adapter-config` in `admin-client-crates`; dependency notes for `gix`, `jiff`, and any `deny.toml` skips), and `CONTRIBUTING.md` (where configuration lives) 
- [x] T041 [P] Update arc42 per plan row 22: `docs/arc42/05_building_block_view.md` (adapter row: `adapter-config`, `adapter-git`; Local Persistence), `docs/arc42/06_runtime_view.md` (startup steps 1 and 3), `docs/arc42/08_crosscutting_concepts.md` (8.4 rewritten), `docs/arc42/09_architecture_decisions.md` (index rows and sections for AD-044 and AD-045), `docs/arc42/12_glossary.md` (configuration fingerprint, site directory, local instance settings)
- [x] T042 Run `quickstart.md` sections 2–7 on macOS and record the results in `progress.md` Notes
- [x] T043 Run `cargo llvm-cov clean --workspace && cargo xtask check`; fix anything it finds until every guardrail passes with 100 % coverage

---

## Dependencies & Execution Order

- **Setup (T001–T003)** → **Foundational (T004–T010)** → user stories.
- **US1 (T011–T021)** first: it builds parsing, reading, validation, loading, and `whisper validate`.
- **US2 (T022–T029)** needs Foundational; its process tests (T025) also need US1's `validate`.
- **US3 (T030–T036)** needs US1 (`load`, `validate.rs`).
- **US4 (T037–T039)** needs US1 (`validate.rs`); T038's `init` part needs US2.
- **Polish (T040–T043)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on
the pull request is not a task: the required checks are a condition for merging.

## Parallel Example: User Story 1

```text
T011 parse tests   ┐
T012 files tests   │
T013 validate tests├─ in parallel (different files)
T014 load tests    │
T015 whisper tests │
T016 docs test     ┘
then T017 → T018 → T019 → T020 → T021
```

## Implementation Strategy

1. **MVP:** Setup, Foundational, US1: sites written by hand can be validated locally and in CI.
2. Add US2 (`init`), then US3 (precedence, determinism, telemetry), then US4 (instance safety).
3. Each checkpoint runs `cargo xtask check`; coverage stays at 100 % after every story.
