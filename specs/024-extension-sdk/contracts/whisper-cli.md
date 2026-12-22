# Contract: `whisper extension new`, `build`, and `test`

Three new subcommands of `whisper extension`. All work offline once the project's dependencies are present, except that `new`
writes a dependency that Cargo or npm fetches later. None reads a site, a server, or a key.

## `whisper extension new FOLDER --id PUBLISHER/NAME --language rust|assemblyscript [--sdk SOURCE] [--format human|json]`

Writes a new plugin project in `FOLDER`.

**Arguments**:

- `--sdk` is `PATH` (a checkout of WhisperCMS) or `git:<tag-or-commit>`. The default is `git:v<version of whisper>`.

**Exit status** (the statuses of `docs/contributing/observability.md`, *Exit statuses*):

| Status | When |
|--------|------|
| 0 | the project was written. It prints the files written and the next commands: build, test, seal, sign, validate, install |
| 2 | the identity is invalid (with its problem code), or the language is unknown. Nothing is written |
| 73 | `FOLDER` exists and is not empty, as for `whisper init`, and nothing is written; or a file could not be written, and the files written so far are removed |

## `whisper extension build [PROJECT] [--out FOLDER] [--format human|json]`

Builds the project in `PROJECT` (default `.`) into the package folder `FOLDER` (default `PROJECT/package`). See research R11.

**Exit status**:

| Status | When |
|--------|------|
| 0 | built. It prints the folder, the events, the capabilities with their need, the module's size, and the commands to seal and validate it, saying to sign the list of files as sealing shows |
| 65 | the project or the module was refused: the compiler failed (its output is shown as it came), settings, both or neither of `Cargo.toml` and `package.json`, an export that is not an event, a module the host would refuse, or an `optional` capability the module does not use. Each with the manifest's problem code where one applies |
| 66 | `PROJECT` does not exist |
| 69 | a compiler is missing: which one, and how to install it |
| 73 | the package folder holds other files, or cannot be written |

**JSON**: `{ "package": path, "manifest": { … }, "module_bytes": n }` on success, and the report of
`extension-report.schema.json` on a refusal.

## `whisper extension test [PROJECT] [--package FOLDER] [FILE...] [--format human|json]`

Runs test files (contracts/test-file.md) against the built package. `FILE` defaults to `PROJECT/tests/*.toml` in name order, and
`-` reads standard input.

**Exit status**:

| Status | When |
|--------|------|
| 0 | every expectation of every test held |
| 1 | a test failed. Every difference is shown |
| 65 | nothing ran: a package that the check refuses, or a test file that is refused or cannot be read |
| 66 | nothing ran: no built package ("build it first: whisper extension build"), or no test files |

**Rules**:

- Tests run one after another. Each test starts from a fresh state: new grants, a new quarantine record, and a new start.
- The results do not depend on the platform when outcomes use `over-budget` for runaway handlers.
