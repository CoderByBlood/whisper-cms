# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

The public surface this feature adds. Types and fields are defined in
[data-model.md](../data-model.md); this file states the behaviour each test must hold.

## `domain::repository`

| Item | Contract |
| ---- | -------- |
| `CommitId::parse` | Accepts exactly 40 lowercase hex characters; anything else is `InvalidValue::CommitId`. `short()` is the first 12. |
| `RepositoryPath::new` | Accepts the paths in data-model.md and refuses every other with `InvalidValue::RepositoryPath { reason }` naming the rule. Round-trips through `as_str`. Property test: any accepted path has no `..`, `.`, empty, `\`, NUL, or `:` component and is not absolute. |
| `TreeEntry`, `EntryKind`, `EnvironmentHead`, `BranchUpdate`, `UpdateStatus`, `PullOutcome`, `WorkingCopyUpdate`, `IntegrityProblem`, `IntegrityReport` | Plain values; `IntegrityReport::is_sound` iff no problem; `PullOutcome::is_clean` iff no `Refused` or `Missing`. |

## `application::repository`

| Item | Contract |
| ---- | -------- |
| `SiteRepositories::open` | `Ok(None)` when the path holds no repository; never contacts a remote; never writes. |
| `SiteRepositories::clone_from` | Clones into a missing or empty directory; fetches the default branch and checks it out at the commit `start` (since 2026-12-17, feature 08); the first pull fetches the environment branches; on any failure removes everything it created. `DestinationNotEmpty`, `UnsupportedRemote`, `Unreachable`, `CredentialsRefused`. |
| `SiteRepository::fetch` | Updates only remote-tracking refs; returns each requested branch's remote commit or `None`. Calls `RemoteCredentials::token` only when the remote asks for credentials. |
| `SiteRepository::contains` | True iff `ancestor` is `descendant` or in its history. |
| `SiteRepository::move_branches` | All moves or none; a move whose current commit is not the expected `before` fails the whole transaction. Like `fetch`, it first removes the lock files of references that a killed process left, known by its record in `.git/whisper/references` (one reference name on each line; locked by the operating system while the process lives), and removes none while another process is changing references. |
| `SiteRepository::update_working_copy` | Finishes a recorded interrupted update; otherwise refuses with `WorkingCopyChanged` when tracked files differ, and writes the checked-out commit's tree without running filters, hooks, or attributes. Links become files holding their target. |
| `SiteRepository::verify` | Never writes. Reports every problem in data-model.md, not just the first. |
| `SiteRepository::list`, `read` | From the commit's tree only; `read` refuses links, directories, submodules, and blobs larger than `limit` before reading them. |
| `RemoteCredentials::token` | `Ok(None)` when no token is stored. |
| `open_or_clone`, `pull`, `check_integrity`, `environment_head`, `list_environment`, `read_environment` | As data-model.md "Use cases". Each records span `whisper.git.operation` and counter `whisper.git.operations`; `clone`, `pull`, and `verify` also record `whisper.git.duration`. No path contents, token, or credential in any span, event, or error. |
| `decide` | Pure: `(before, remote, contains)` → `UpdateStatus` per the state table. Exhaustively tested. |
| `SiteEnvironments` | `Defined` behaves exactly as feature 06's environment slice; `Unknown` accepts any valid name and offers no default. Feature 06's secrets tests keep passing with `Defined`. |
| `load_settings` | The instance settings without `site.toml`: every settings rule and error of `load`, with the same span and metrics. |
| `SecretCredentials` | Reads `git.remote.token` for its environment as `TrustedReader::GitRemote`; a missing secret or store is `Ok(None)`. |

Conformance suites in `testkit::conformance::repository` run every rule above against
`testkit::fakes::FakeRepositories` and against `adapter_git::GixRepositories` with fixture
repositories.

## `adapter-git`

| Item | Contract |
| ---- | -------- |
| `GixRepositories` | Implements both ports; opens every repository isolated from user and system Git configuration. |
| `GixRepositories::interrupted` | Each working-copy update stops after writing its record and the given number of files, with `GitError::Io`; the next `update_working_copy` finishes it. Crash tests only. |
| `GixRepositories::with_trusted_certificate` | Adds one PEM root certificate to those the platform trusts, for HTTPS remotes. Takes PEM text; text holding no PEM certificate, or one the TLS stack cannot use, is refused at construction with `GitError::InvalidCertificate`. |

## `testkit`

- `fakes::FakeRepositories` / `FakeRepository`: in-memory branches, commits as ids with parent
  links and trees, scripted fetch results and failures.
- `git::Fixture`: builds repositories with the `git` program (research R11).
- `git::HttpsServer`: a loopback smart-HTTP server with Basic authentication and a throwaway CA.
- `conformance::repository::{check_repositories, check_repository}`.
