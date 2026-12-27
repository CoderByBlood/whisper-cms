# Feature Specification: Site Configuration and Local Instance Settings

**Feature Branch**: `004-site-configuration`

**Created**: 2026-12-16

**Status**: Draft

**Input**: User description: "Feature 04. Site configuration and local instance settings — Define
and load the two configuration layers: local instance settings (which repository and site directory
this instance uses) and versioned site configuration (human-readable, stored in Git). Both are
schema-validated and loaded once at startup with deterministic overrides. Invalid configuration
stops startup with an actionable error. Adds `whisper init` (create a new site repository) and
`whisper validate`. (X, XI)"

## Clarifications

### Session 2026-12-16

- Q: Does `whisper init` make the repository's first commit? → A: No. It creates the repository
  and starter files without committing and prints how to make the first signed commit with the
  user's own Git tools; writing commits stays with feature 45.
- Q: Which format do the site configuration and local instance settings use? → A: TOML, for both.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Validate a site's configuration before it is served (Priority: P1)

A site operator, or a site's own CI, runs `whisper validate` against a site. It reads the local
instance settings and the site configuration, checks both against their schemas, and either
confirms they are valid or lists every problem it found. Each problem names the file, the location
in it, the setting, what was expected, and how to fix it.

**Why this priority**: Every later feature reads configuration. A site that cannot be checked
before it is deployed fails at startup instead, where the operator learns less and later.

**Independent Test**: Point `whisper validate` at a valid site, then at copies with one defect
each (a wrong type, a missing required setting, an unknown setting, a malformed file). The valid
site passes with exit status 0; each defective copy fails with the configuration exit status and a
message that names the defect and its location.

**Acceptance Scenarios**:

1. **Given** a site whose settings and configuration are valid, **When** the operator runs
   `whisper validate`, **Then** it exits 0 and reports which files it checked and the
   configuration's fingerprint.
2. **Given** a site configuration with a misspelled setting name, **When** the operator runs
   `whisper validate`, **Then** it fails, names the file, line, and column, and suggests the
   closest valid setting name.
3. **Given** a site configuration with three independent defects, **When** the operator runs
   `whisper validate`, **Then** all three are reported in one run, in file order, not just the
   first.
4. **Given** a site repository checked out in CI with no local instance settings, **When** CI
   runs `whisper validate` with the path to the site repository, **Then** only the site
   repository is checked, and the result is the same as on an operator's machine.

---

### User Story 2 - Create a new site (Priority: P1)

A new user runs `whisper init` with a directory. WhisperCMS creates the site directory, a new site
repository in it holding a valid starter site configuration with explanatory comments, and local
instance settings that point to it. Running `whisper validate` right afterwards succeeds.

**Why this priority**: Without `init`, the only way to get a valid site is to write configuration
by hand from documentation, which every new user would have to do before anything else works.

**Independent Test**: Run `whisper init` on an empty or missing directory, then `whisper validate`
on the result; it passes. Run `whisper init` again on the same directory; it refuses and changes
nothing.

**Acceptance Scenarios**:

1. **Given** a directory that does not exist, **When** the user runs `whisper init` with it,
   **Then** the site directory, the site repository, its starter site configuration, and local
   instance settings are created, and the command prints what it created and the next steps.
2. **Given** a directory that already holds a site or any other files, **When** the user runs
   `whisper init` with it, **Then** it refuses with an actionable message and changes nothing.
3. **Given** `whisper init` fails part-way (for example, the disk is full), **When** it exits,
   **Then** it leaves nothing half-created that a later `whisper init` or `whisper validate` would
   trip over.
4. **Given** a site created by `whisper init`, **When** the user opens its site configuration,
   **Then** every setting is explained by a comment, and the user can change the site title
   without reading other documentation.
5. **Given** a site created by `whisper init`, **Then** its repository holds the starter files
   with no commit, and the command's output says how to make the first signed commit with the
   user's own Git tools.

---

### User Story 3 - Configuration is loaded once, the same way every time (Priority: P2)

Every `whisper` command that needs a site loads its configuration exactly once, at start, from
fixed sources in a fixed order of precedence. The same settings and site configuration always
produce the same loaded configuration and the same fingerprint, on every supported platform. A
command that finds invalid configuration stops before doing any work.

**Why this priority**: Deterministic startup (Principle XI) is what later features rely on to
prove that identical configuration gives identical runtime state, and to apply configuration
changes only by blue-green swap.

**Independent Test**: Load the same site twice, on each platform, with the settings supplied in
different but equivalent ways (key order, whitespace, comments); the loaded configuration and
fingerprint are identical. Supply one setting from two sources; the documented higher-precedence
source wins every time.

**Acceptance Scenarios**:

1. **Given** the same local instance settings and site configuration, **When** they are loaded on
   macOS, Windows, and Linux, **Then** the fingerprint is identical.
2. **Given** two site configurations that differ only in comments, whitespace, or key order,
   **When** each is loaded, **Then** their fingerprints are identical; **Given** two that differ
   in any value, **Then** the fingerprints differ.
3. **Given** a local setting supplied by the settings file, an environment variable, and a
   command-line option, **When** a command loads it, **Then** the command-line option wins, then
   the environment variable, then the file, then the built-in default.
4. **Given** invalid configuration, **When** any command that needs the site starts, **Then** it
   exits with the configuration exit status and the same messages `whisper validate` would give,
   before doing any other work.

---

### User Story 4 - Keep machine-specific settings out of the site repository (Priority: P3)

An operator runs the same site on a laptop and on a server. Each machine has its own local
instance settings saying where the site directory is and where its repository comes from; the
site configuration in Git is shared. Local settings cannot change how the site is delivered, so
every instance of a site serves it the same way.

**Why this priority**: It keeps the site repository portable and keeps delivery reproducible from
Git alone (Principle XI.3), but a single-machine site works without it.

**Independent Test**: Give two instances different local settings for the same site repository;
both load the same site configuration and report the same fingerprint. Try to set a site
configuration value through local settings; it is rejected as an unknown local setting.

**Acceptance Scenarios**:

1. **Given** two instances with different site directories for the same repository, **When** each
   validates, **Then** both report the same site configuration fingerprint.
2. **Given** local instance settings that name a site configuration setting, **When** they are
   loaded, **Then** they are rejected with a message saying that site configuration is changed
   only in the site repository.
3. **Given** local instance settings whose repository address embeds a password or token, **When**
   they are loaded, **Then** they are rejected with a message saying credentials never go in
   settings files, without printing the credential.

### Edge Cases

- **No local instance settings found**: commands that need a site fail with a message naming every
  place they looked and suggesting `whisper init` or the option that names a settings file.
- **Site configuration missing from the repository**: fails with the configuration exit status,
  naming the expected file and suggesting `whisper init` for a new site.
- **Malformed file** (not parseable, not UTF-8, a byte-order mark, duplicate keys): reported with
  the file and position; never partially loaded.
- **Very large file**: settings larger than 1 MiB and a site configuration larger than 4 MiB are
  refused before parsing, so a damaged or hostile file cannot exhaust memory (`site.toml` changed
  from 1 MiB on 2026-12-19 by feature 15, so that 10,000 redirects fit).
- **Site configuration that is a link**: refused, so the repository fully determines the
  configuration. The local settings file may be a link, as container platforms mount it that way.
- **Schema version newer than this release supports**: refused with a message saying which
  release is needed; **older than current**: refused with a message saying how to migrate. No
  migration exists yet because this is the first version.
- **Value at the edge of its range** (empty site title, a title of exactly the maximum length):
  accepted or rejected exactly as the schema states.
- **Paths in local settings**: relative paths are resolved against the settings file's own
  directory, not the current directory, so the result does not depend on where `whisper` is run.
- **Environment variable set to an empty string**: treated as not set.
- **`whisper init` on a path whose parent does not exist or is not writable**: refused with a
  message naming the path; nothing is created.

## Requirements *(mandatory)*

### Functional Requirements

**Two layers**

- **FR-001**: The system MUST keep two configuration layers: **local instance settings**, which
  belong to one instance on one machine and are never committed to the site repository, and the
  **site configuration**, which lives in the site repository and is versioned with it.
- **FR-002**: Local instance settings MUST say where the instance's site directory is and where its
  site repository comes from (a local path or a remote address). They MUST NOT hold site
  configuration values, secrets, or credentials.
- **FR-003**: The site configuration MUST hold, at minimum: a schema version, the site's title,
  optional description, public base address, and time zone, and the mapping from environment names
  to the repository branches that hold them. Later features add their own sections to it.
- **FR-004**: Both layers MUST be stored as TOML: human-readable UTF-8 text with explicit types,
  comments, and clean line-by-line diffs.

**Schemas and validation**

- **FR-005**: Each layer MUST have a published schema that states every setting's name, type,
  whether it is required, its default, and its allowed values or range.
- **FR-006**: Loading MUST reject unknown settings, duplicate settings, wrong types, missing
  required settings, and values outside their allowed range. Nothing invalid is ever partially
  applied.
- **FR-007**: Every validation failure MUST be reported with the file, line and column where
  available, the setting's full name, what was found, what was expected, and a suggested fix. An
  unknown setting MUST include the closest valid name when one is close.
- **FR-008**: Validation MUST report every independent problem in a file in one run, in file
  order, with a bound of 50 problems per file after which it says how many more were found.
- **FR-009**: Messages MUST NOT print a value that looks like a credential; they name the setting
  instead (Principle IX, feature 03 redaction).
- **FR-010**: Each file MUST carry a schema version. A file whose version this release does not
  support MUST be refused with a message saying which release or migration is needed.

**Loading and precedence**

- **FR-011**: Local instance settings MUST be resolved from these sources, highest precedence first:
  command-line options, `WHISPER_`-prefixed environment variables, the settings file, built-in
  defaults. The settings file is found at an option-given path, then an environment-given path,
  then a documented per-user default location for the platform.
- **FR-012**: The site configuration MUST come only from the site repository. Nothing on the local
  machine may override it.
- **FR-013**: Each `whisper` command that needs a site MUST load both layers once, before any other
  work, and MUST NOT reload or change them while it runs.
- **FR-014**: Loading MUST be deterministic: the same inputs give the same loaded configuration on
  every supported platform, independent of the current directory, locale, and key order, except
  that relative paths given as command-line options or environment variables are resolved against
  the current directory, as command-line users expect.
- **FR-015**: The system MUST compute a **configuration fingerprint** of the loaded site
  configuration that changes when, and only when, a value changes. It ignores comments,
  whitespace, and key order, and is the same on every platform.
- **FR-016**: Any command that finds invalid configuration MUST stop with the configuration exit
  status (78) and the messages from FR-007, before doing any other work.

**`whisper validate`**

- **FR-017**: `whisper validate` MUST check the local instance settings and the site configuration
  they point to, and exit 0 when both are valid, reporting the files checked and the fingerprint.
- **FR-018**: `whisper validate` MUST accept the path of a site repository and then check only what
  is in it, needing no local settings, so a site's CI can run it: its site configuration, and also
  its policy (since 2026-12-17, feature 05), its content (since 2026-12-17, feature 09), and its
  extensions (since 2026-12-20, feature 20).
- **FR-019**: `whisper validate` MUST offer machine-readable output for CI, carrying the same
  problems and fingerprint.

**`whisper init`**

- **FR-020**: `whisper init` MUST create, for a given directory: the site directory, a new site
  repository in it, a starter site configuration that passes validation, and local instance
  settings that point to them. It MUST NOT make a commit; it prints how to make the first signed
  commit.
- **FR-021**: The starter site configuration MUST explain every setting in a comment, with the
  site title derived from the directory name unless given as an option.
- **FR-022**: `whisper init` MUST refuse a directory that already exists and is not empty, and MUST
  NOT overwrite existing local instance settings unless the user names a different settings file.
- **FR-023**: `whisper init` MUST either complete or leave no partial site behind.
- **FR-024**: `whisper init` MUST work without a network connection.

**Observability** (feature 03 conventions)

- **FR-025**: Loading MUST emit a span with the sources used and the outcome, and record its
  duration in a metric declared in the metrics catalogue. No configuration values are logged at
  INFO or above.

### Key Entities

- **Local instance settings**: one instance's machine-specific choices: the site directory and the
  site repository's source. Never committed; resolved from options, environment, file, and
  defaults.
- **Site configuration**: the site's shared, versioned choices: schema version, title,
  description, base address, time zone, and environment-to-branch mapping. Lives in the site
  repository; later features add sections.
- **Configuration schema**: the published definition of every setting in a layer and its
  version, from which validation and documentation are derived.
- **Validation problem**: one defect: file, position, setting name, found, expected, suggestion.
- **Configuration fingerprint**: a value identifying the loaded site configuration's content,
  independent of formatting, used to prove identical configuration gives identical state.
- **Site directory**: the local directory that holds the instance's copy of the site repository
  and, in later features, its data stores.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new user goes from nothing to a site that passes `whisper validate` with two
  commands, `whisper init` and `whisper validate`, in under one minute, without reading other
  documentation.
- **SC-002**: For each defect in the defect catalogue (at least one per rule in FR-006, FR-010, and
  the edge cases), `whisper validate` names the file, the setting, and a fix; 100 % of the catalogue
  is covered by tests.
- **SC-003**: Loading and validating a site configuration of 1,000 lines takes under 50 ms, so it
  uses at most 5 % of the 1 s startup target.
- **SC-004**: The same site gives the same fingerprint on macOS, Windows, and Linux in CI, and
  changes in formatting alone never change it, verified by property-based tests.
- **SC-005**: 0 credentials appear in any output of `whisper validate` or `whisper init`, verified by
  tests that plant credentials in every setting that accepts text.
- **SC-006**: No command that needs a site does any work before configuration is valid, verified by
  a test for each such command.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety (invalid configuration never runs; credentials stay out of files and
  output) and UX (actionable errors, a two-command start). Performance is bounded by SC-003.
- **Platforms**: Both. `whisper init` and `whisper validate` run on macOS, Windows, and Linux. The
  schemas, validation, and fingerprint are platform-independent and build for Android, iOS, and
  iPadOS, for the admin client to use later.
- **Core or extension**: Core primitive: Principles X and XI require schema-checked, versioned
  configuration loaded once at startup.
- **Offline behavior**: Everything in this feature works offline. A remote repository address in
  local settings is only checked for form; cloning it arrives with feature 07.
- **Extensions, agents, and models**: N/A. Extension configuration sections arrive with feature 29
  (Extension configuration); changes to site configuration by extensions will be change proposals
  (Principle V).
- **Quality targets affected**: Startup (SC-003), determinism (SC-004), error transparency (SC-002).

## Assumptions

- No server exists yet (feature 18), so "startup" here means the start of each `whisper` command
  that needs a site; the server will use the same loading when it arrives.
- Git access arrives with feature 07. Until then the site repository is read as a directory on
  disk, and a remote repository address is accepted only for form.
- The per-user default location for local instance settings follows each platform's convention for
  application configuration. Several instances on one machine, as in a blue-green swap, each use an
  explicitly named settings file.
- Telemetry options from feature 03 (`--log`, `--otlp-endpoint`, and the rest) stay command-line
  options and environment variables; moving them into the settings file is not part of this
  feature.
- Secrets, such as remote credentials and signing keys, are handled by the secrets store
  (feature 06); this feature only keeps them out of configuration.
- Policies (feature 05), extension configuration (feature 29), and content types (feature
  13) add their own files or sections later, each with its own schema.
- Site configuration in each environment branch is complete on its own; there are no per-branch
  override files, because a branch already is the environment's configuration.
