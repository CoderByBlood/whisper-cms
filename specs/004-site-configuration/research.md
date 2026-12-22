# Research: Site Configuration and Local Instance Settings

Decisions taken while planning feature 04. Each one lists what was chosen, why, and what else was
considered. Probes were run with the pinned toolchain in a scratch crate, not in the repository.

## R1. Parse TOML with positions, then validate a format-neutral document

- **Decision:** `adapter-config` parses each file with `toml` 1.2's `DeTable::parse_recoverable`,
  which keeps a byte span for every key and value and returns every syntax error, not just the
  first. It converts the result into `application::configuration::Document`: a tree of tables,
  strings, integers, floats, booleans, arrays, and date-times, each with a 1-based line and column.
  Columns count Unicode scalar values, not bytes, so they match what an editor shows. Validation
  runs in `application` over this tree.
- **Rationale:** The schema and its rules are application policy, and the admin client will need
  them on every platform; the file format is an adapter detail. A format-neutral tree keeps the
  `toml` crate out of the inner circles, lets the test fakes hand documents to the use cases
  without writing TOML, and gives every problem a position. Deserializing straight into structs
  with `serde` stops at the first error, which would break FR-008.
- **When a file has syntax errors,** they are all reported, and schema validation is skipped for
  that file, because a partly parsed tree would produce misleading follow-on problems. Duplicate
  keys are syntax errors in TOML, so they are reported this way too.
- **Alternatives:** `serde` into structs (first error only); `toml_edit` (keeps formatting, which
  only matters for rewriting files, and is larger); parsing in `application` with `toml`
  (puts the format in the inner circle).

## R2. The schema is data; domain types hold the invariants

- **Decision:** `application` declares each layer's schema as a constant list of field
  descriptors: dotted name, kind, required or optional, default, and a one-line summary. One
  walker checks a `Document` against a schema and collects problems: unknown settings, missing
  required settings, and wrong kinds. Each value is then passed to its `domain` constructor
  (`SiteTitle::new`, `BaseAddress::parse`, and so on), whose typed error becomes a problem at that
  value's position. Cross-field rules, such as two environments naming the same branch, run last.
- **Rationale:** One walker serves both layers and every later section. The rules about what a
  valid title or address is live in `domain` with the types, so no caller can build an invalid
  value. The descriptor list is also what the reference documentation is checked against
  (FR-005, R12).
- **Problems never contain setting values,** only setting names, kinds, lengths, and suggestions
  drawn from known-valid values. This meets FR-009 and SC-005 by construction instead of guessing
  which text looks like a credential.
- **Alternatives:** JSON Schema with a validator crate (a second schema language, generic
  messages, and positions lost); hand-written validation per layer (duplicated walking logic).

## R3. Suggestions for misspelled names

- **Decision:** `strsim` 0.11, already in the lock file through `clap`. An unknown setting gets
  the closest known name in the same table when its Jaro–Winkler similarity is at least 0.8. An
  unknown time zone gets the closest IANA name by the same rule.
- **Alternatives:** Writing an edit-distance function (Principle III prefers the proven crate,
  and this one is already compiled in).

## R4. Time zones

- **Decision:** `jiff` 1.1 with default features off and `std` plus `tzdb-bundle-always`. A time
  zone is valid when the bundled database knows its IANA name, and the canonical name it returns
  is what the configuration stores and fingerprints.
- **Rationale:** The bundled database gives the same answer on every platform and machine. The
  system database differs between hosts and does not exist on Windows, which would make
  validation, and the fingerprint, depend on the machine (FR-014). Feature 11 needs `jiff` for
  scheduling anyway. A probe confirmed that `Europe/London` is accepted and `Europe/Lodon`
  rejected with the bundled database.
- **Alternatives:** `chrono-tz` (compiled-in database, but ties later features to `chrono`); the
  system database (not deterministic).

## R5. Base address

- **Decision:** `url` 2.5 (WHATWG parsing). A base address must be absolute with scheme `http` or
  `https`, a host, no user name or password, no query, and no fragment. The stored form is the
  `url` crate's serialization with a trailing `/` added to the path when missing, so
  `https://Example.com` and `https://example.com/` are the same value.
- **Alternatives:** Accepting any string (moves errors to request time); a hand-written parser.

## R6. Configuration fingerprint

- **Decision:** `sha2` 0.11. The fingerprint is `sha256:` followed by the lowercase hex SHA-256 of
  a canonical encoding of the validated `SiteConfiguration` (data-model.md). The encoding writes
  each value with its length, in a fixed field order, with maps in sorted key order, so no
  escaping rules are needed. It is defined on the validated values, so comments, whitespace, key
  order, and equivalent spellings (R4, R5) never change it.
- **Stability:** The fingerprint is stable for a given release and schema version; a release that
  adds settings may change it. A golden test pins the fingerprint of a fixed configuration, so all
  three CI platforms must produce the same value (SC-004).
- **Alternatives:** Hashing the file bytes (changes with formatting); BLAKE3 (fine, but SHA-256 is
  the more widely recognized identifier and is what Git's newer object format uses).

## R7. Local settings: sources, precedence, and location

- **Decision:** `whisper` resolves the local instance settings in this order, highest first:
  1. command-line options `--site-dir` and `--repository`;
  2. environment variables `WHISPER_SITE_DIR` and `WHISPER_REPOSITORY`;
  3. the settings file;
  4. built-in defaults (only `repository` has one: none).

  The settings file is the one named by `--settings`, else `WHISPER_SETTINGS`, else the per-user
  default for the platform:

  | Platform | Default settings file |
  | -------- | --------------------- |
  | macOS | `$HOME/Library/Application Support/WhisperCMS/instance.toml` |
  | Windows | `%APPDATA%\WhisperCMS\instance.toml` |
  | Linux and others | `$XDG_CONFIG_HOME/whispercms/instance.toml`, else `$HOME/.config/whispercms/instance.toml` |

- **A named settings file that does not exist is an error.** The default file may be absent when
  `--site-dir` or `WHISPER_SITE_DIR` supplies the site directory.
- **Relative paths** in the settings file are resolved against the file's own directory. Relative
  paths given as options or environment variables are resolved against the current directory, as
  command-line users expect. Either way the resolved path is absolute before it is used.
- **Empty environment variables:** a probe showed that `clap` passes `WHISPER_X=` through as an
  empty value. `whisper` treats an empty value as not set, as the spec requires, before
  resolution.
- **The default location** is computed from environment variables by a pure function that takes
  the platform as an argument, so every platform's rule is tested on every runner. The `dirs` and
  `directories` crates call operating-system APIs on Windows and macOS that a test cannot redirect,
  so a test could only write to the real user's configuration.
- **Alternatives:** Looking in the current directory (breaks FR-014); `figment` or `config`
  layering crates (generic merging with positions lost, and they would need adapting to the
  schema walker anyway).

## R8. Creating the site repository

- **Decision:** A new adapter crate, `adapter-git`, implements a `RepositoryInitializer` port with
  `gix` 0.91, default features off and `sha1` on. It calls `ThreadSafeRepository::init_opts` with a
  work tree and `open::Options::isolated()`. A probe confirmed that this creates a repository whose
  `HEAD` is `refs/heads/main` whatever the user's or system Git configuration says, and builds with
  137 crates. The starter site configuration maps `production` to `main`, so the two always agree.
- **Rationale:** arc42 already assigns Git to `adapter-git`, and feature 07 grows the same crate
  for reading. `gix` is pure Rust, so it cross-compiles to every target, and it is the Git library
  Cargo itself uses. Isolation keeps `whisper init` deterministic.
- **Alternatives:** `git2` (binds libgit2 in C: FFI, a C toolchain on every target, and harder
  mobile builds); running the `git` program (needs Git installed and reads the user's
  configuration, so the branch name would vary).

## R9. `whisper init` leaves nothing half-made

- **Decision:** The `init` use case in `application` does the steps in order and records what it
  created:
  1. Check the target directory: it may be missing or empty, nothing else.
  2. Check that the settings file does not exist.
  3. Create the site directory (if missing) and `repository/` in it.
  4. Initialize the repository.
  5. Write `site.toml`.
  6. Write the settings file.

  If any step fails, it removes what it created, in reverse order, and returns the first error.
  Files are opened with "create new", so an existing file is never replaced, and a file whose
  write fails is removed. The rollback is application logic, tested with fakes that fail at each
  step; the adapters' own failure paths are tested with read-only directories where the platform
  supports them.
- **Exit status:** a refusal or failure to create is a new status, 73 (`EX_CANTCREAT`), added to
  the table in `docs/contributing/observability.md`. The existing statuses do not fit: 65 means bad input data,
  and 1 means an unclassified internal error.
- **Alternatives:** Building in a temporary sibling directory and renaming (a rename onto an
  existing empty directory fails on Windows, and the settings file lives elsewhere, so it is not
  atomic anyway).

## R10. Reading files safely

- **Decision:** Before parsing, each file is read with a limit of 1 MiB plus one byte; a longer
  file is refused without reading the rest. Then it must be UTF-8 and must not start with a
  byte-order mark. `site.toml` must be a regular file, so any link is refused. The settings file may
  be a link, because Kubernetes and other container platforms mount configuration files as links.
- **Spec amendment proposed:** the spec refuses a site configuration that is "a link pointing
  outside the repository". Refusing every link is simpler, gives the same result on every platform
  (creating links needs extra rights on Windows), and still ensures the repository fully
  determines the configuration.
- **Alternatives:** Resolving links and checking that the target is inside the repository (more
  code, platform-dependent, and an extra time-of-check-to-time-of-use window).

## R11. Repository addresses and credentials

- **Decision:** `repository` in local settings is either a path or a remote address:
  - `https://host/path` with no user name or password;
  - `ssh://[user@]host[:port]/path`;
  - `user@host:path` (the short SSH form).

  `http://` and `git://` are refused because they are unencrypted and unauthenticated. An `https`
  address with a user name or password is refused with a message pointing to the secrets store
  (feature 06), because tokens are commonly passed as the user name. An SSH user name is allowed
  because it is not a secret. Feature 04 checks only the form; cloning arrives with feature 07.

## R12. Published schema

- **Decision:** `docs/guide/configuration.md` is the reference for both files: one table per layer with
  each setting's name, type, required or optional, default, and allowed values, plus the starter
  file. A test in `application` reads it and checks that every field in each schema constant has a
  row with the same name, type, and required flag, so the documentation cannot drift (FR-005).
- **Alternatives:** Generating JSON Schema for editors (useful later; not needed to meet FR-005).

## R13. Property-based tests

- **Decision:** `proptest` 1 as a dev-dependency of `adapter-config`. Strategies generate valid
  configurations and render each one with random key order, whitespace, comments, and equivalent
  spellings; the fingerprints must be equal. Changing any single value must change the
  fingerprint (SC-004).

## R14. Observability

- **Decision:** Loading the configuration opens span `whisper.configuration.load` with fields
  `layer` and `outcome`, and records the histogram `whisper.configuration.load.duration` (seconds,
  label `outcome`, `valid` or `invalid`), declared in the catalogue. File paths are logged only at
  DEBUG; setting values are never logged (FR-025).
