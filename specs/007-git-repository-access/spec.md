# Feature Specification: Git Repository Access

**Feature Branch**: `007-git-repository-access`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "Feature 07. Git repository access — Implement the read side of
`adapter-git` behind application ports: open, clone, and pull a site repository, verify its
integrity, and read the branches that represent environments, as mapped in site configuration.
Adds `whisper integrity`. Writing commits arrives with the admin client (45). (I, X)"

## Clarifications

### Session 2026-12-17

- Q: How do operators trigger opening, cloning, and pulling in this feature? → A: A new command,
  `whisper pull`, opens the site repository (cloning it first when it is not there), pulls each
  environment branch, and reports what moved or was refused. The server (feature 18) reuses the
  same operations.
- Q: Which remote authentication methods does this feature support? → A: An HTTPS token, stored
  in the instance's secrets store as the site's Git remote credential. SSH remotes (`ssh://` and
  `user@host:path`), which the settings already accept, are refused at clone and pull with a clear
  message until a later feature adds them.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Bring an instance's working copy of the site into being and keep it current (Priority: P1)

An operator sets up a new instance of an existing site. The instance settings name the site
directory and the repository the site comes from (a local path or a remote address). WhisperCMS
opens the site repository in the site directory when it is already there, or clones it from the
configured repository when it is not. Later, it pulls: it fetches what is new on the remote and moves
each environment's branch forward to match, so the instance sees the latest content and
configuration. A pull never discards local history and never accepts a remote branch whose history
was rewritten underneath it. The operator does this with `whisper pull`; the server reuses the same
operations from feature 18.

**Why this priority**: Every later feature reads the site from Git (Principle X). Nothing can be
served, indexed, or verified until an instance has its working copy and can keep it current.

**Independent Test**: Create a site repository with two environment branches, point a new
instance's settings at it, and open-or-clone it: the instance's repository matches the source. Add
commits to the source and pull: both branches move forward to the new commits. Rewrite one branch's
history in the source and pull again: that branch is refused and reported, and keeps its last
commit, while the other branch still moves forward.

**Acceptance Scenarios**:

1. **Given** settings whose site directory has no repository yet and whose `repository` names a
   reachable repository, **When** the instance opens its site repository, **Then** it clones the
   repository into the site directory, with every environment branch present, and reports the head
   commit of each environment.
2. **Given** a site directory that already holds the repository, **When** the instance opens it,
   **Then** it uses that repository without contacting the remote.
3. **Given** new commits on the remote's environment branches, **When** the instance pulls, **Then**
   each environment branch moves forward to the remote's commit, and the result names each branch
   with its old and new commit.
4. **Given** a remote branch whose history no longer contains the instance's commit for that branch,
   **When** the instance pulls, **Then** that branch is left unchanged and the pull reports it as
   refused, naming the environment and both commits; other branches are still updated.
5. **Given** a remote that cannot be reached, or credentials it refuses, **When** the instance
   clones or pulls, **Then** the operation fails with a message that names the repository (without
   any credential) and the reason, and the instance's repository is left as it was.
6. **Given** a remote that requires credentials, **When** the instance clones or pulls, **Then** it
   uses the credential stored for the site's Git remote in the instance's secrets store (feature 06),
   and the credential never appears in output, logs, telemetry, the repository's own configuration,
   or the site directory outside the secrets store.
7. **Given** settings whose `repository` is an SSH address, **When** the instance clones or pulls,
   **Then** it refuses with a message that SSH remotes are not supported yet and that an HTTPS
   address with a stored token can be used instead, and changes nothing.
8. **Given** an instance, **When** the operator runs `whisper pull`, **Then** it opens or clones the
   site repository, pulls, prints each environment with its branch, its commits before and after,
   and whether it moved, was current, or was refused, and exits 0 only when no branch was refused
   and no step failed.

---

### User Story 2 - Check that a site repository is sound (Priority: P1)

An operator, a monitoring job, or a server starting up asks whether the site repository can be
trusted as the system of record. `whisper integrity` checks the instance's site repository and
reports, in plain text or in a machine-readable form, every problem it finds: an environment branch
that does not exist, a commit or file the repository cannot produce or whose content no longer
matches its identity, or a working copy whose tracked files were changed outside Git. It exits with
a status that tells a script whether the repository is sound. It never changes the repository.

**Why this priority**: Principle X requires integrity checks at startup and on every pull, and
risk R-08 (repository corruption) needs a way to detect damage before it is served. It is also the
command this feature adds for operators.

**Independent Test**: Run `whisper integrity` on a freshly created site: it reports the repository
sound and exits 0. Remove an environment's branch, corrupt one stored object, and edit a tracked
file in the working copy: each problem is reported by name, and the command exits with the status
for an unsound repository.

**Acceptance Scenarios**:

1. **Given** a sound site repository, **When** the operator runs `whisper integrity`, **Then** it
   reports each environment with its branch and head commit, reports the repository sound, and exits
   0.
2. **Given** an environment in `site.toml` whose branch does not exist, **When** the operator runs
   `whisper integrity`, **Then** it reports the environment and the missing branch and exits with
   the unsound status.
3. **Given** a stored object that is missing or whose content does not match its identity, anywhere
   in the history of an environment branch, **When** the operator runs `whisper integrity`, **Then**
   it reports the damaged object and the environment whose history contains it, and exits with the
   unsound status.
4. **Given** tracked files in the working copy that differ from the checked-out commit, **When** the
   operator runs `whisper integrity`, **Then** it reports each changed path and exits with the
   unsound status.
5. **Given** a site directory with no repository, or invalid settings or site configuration,
   **When** the operator runs `whisper integrity`, **Then** it stops before checking, reports why,
   and exits with the status for that failure, as other commands do.
6. **Given** any repository, **When** `whisper integrity` runs, **Then** the repository, its
   branches, and its working copy are byte-for-byte unchanged afterwards.

---

### User Story 3 - Read an environment's content and configuration from Git (Priority: P2)

Later features (content ingestion, policy, extensions, the server) need to read what an environment
holds. A trusted component asks for an environment by the name the site configuration gives it, and
reads the files of that environment's head commit: it lists the entries under a directory and reads
a file's bytes. Reading uses the commit recorded on the environment's branch, not the working copy,
so an environment can be read while another is checked out, and an edit in the working copy is never
mistaken for committed content.

**Why this priority**: It is the interface content ingestion (feature 10) and the server
(feature 18) build on, but nothing in this feature serves content yet.

**Independent Test**: Commit different files to two environment branches. Read a file and list a
directory in each environment by name: each returns that environment's committed content, whatever
is checked out and whatever is edited in the working copy.

**Acceptance Scenarios**:

1. **Given** a site with environments `production` and `staging` on different branches, **When** a
   component reads `site.toml` from each environment, **Then** each read returns the bytes committed
   on that environment's branch.
2. **Given** a directory in an environment's head commit, **When** a component lists it, **Then** it
   receives each entry's name and kind (file, directory, or link), in name order.
3. **Given** a path that does not exist in the environment, a path that names a directory when a
   file is wanted, a path that leaves the repository (`..`, an absolute path), or an environment the
   site does not define, **When** a component reads it, **Then** the read fails with an error that
   names the environment and the path.
4. **Given** a link in the committed tree, **When** a component reads it as a file, **Then** the read
   is refused; links are never followed.

---

### Edge Cases

- **Empty or unborn repository**: a repository with no commits, or an environment branch with no
  commit, is reported as missing that environment's branch; it is not an error to open.
- **Repository that is not a site**: a directory with a repository but no `site.toml` on its
  environment branches is opened, and the missing configuration is reported by the configuration
  check that already exists (feature 04).
- **Site directory exists but is not a repository**: opening refuses to clone into a non-empty
  directory that is not a repository and reports the path; it never deletes or overwrites files.
- **Interrupted clone**: a clone that fails or is interrupted leaves no partial repository behind;
  the next attempt starts again.
- **Interrupted pull**: a pull that fails part-way leaves every branch at either its old or its new
  commit, never in between.
- **Remote with extra branches**: branches the site configuration does not map to an environment are
  neither required nor checked out; the review branch is fetched only when a later feature needs it.
- **Changed environment mapping**: when `site.toml` maps an environment to a branch the instance has
  never fetched, the next pull fetches it.
- **Submodules, large-file pointers, filters, and hooks**: the repository's own hooks, filters, and
  submodule settings are never run or followed; content is read exactly as committed.
- **Very large files**: reading a file larger than the configured limit is refused with its size,
  rather than loaded into memory.
- **Untrusted Git configuration**: the user's and the system's Git configuration are never read, so
  they cannot change what is fetched or run programs (as already for `whisper init`).

## Requirements *(mandatory)*

### Functional Requirements

**Opening and cloning**

- **FR-001**: The system MUST open the site repository at `<site directory>/repository` when it
  exists, without contacting any remote.
- **FR-002**: When no repository exists there and the instance settings name a `repository`, the
  system MUST clone it into that location, and the same `whisper pull` MUST then fetch every branch
  the site configuration maps to an environment (since 2026-12-17, feature 08, the clone itself holds
  only the default branch, at the trusted commit); when no `repository` is set, opening MUST fail with a message saying so.
- **FR-003**: A clone that fails MUST leave no repository or partial files at the destination, and
  MUST refuse a destination that exists and is not an empty directory.

**Pulling**

- **FR-004**: A pull MUST fetch from the configured `repository` and, for each environment branch,
  move the local branch to the remote's commit only when the local commit is in the remote commit's
  history (a fast-forward).
- **FR-005**: A pull MUST leave unchanged any branch whose remote history does not contain the local
  commit, and MUST report it as refused with the environment, the branch, and both commits. Other
  branches MUST still be updated.
- **FR-006**: A pull's result MUST list each environment with its branch, its commit before and
  after, and whether it moved, was already current, or was refused.
- **FR-006a**: `whisper pull` MUST load the instance settings and the site configuration as other
  commands do, open or clone the site repository, pull, and print the pull outcome as text by
  default and as JSON with `--format json`. It MUST exit 0 when every branch moved or was current,
  and with distinct, documented statuses when a branch was refused, when the remote cannot be
  reached or refuses the credential, and when there is no `repository` to clone from.
- **FR-007**: A pull that fails part-way MUST leave every branch at its old or its new commit; the
  working copy MUST be updated only after every accepted branch has moved.

**Integrity**

- **FR-008**: The system MUST check, without changing anything, that every environment's branch
  exists; that every commit, directory listing, and file in the history of every environment branch
  is present and matches its identity; and that the working copy's tracked files match the
  checked-out commit.
- **FR-009**: The integrity check MUST report every problem it finds, not only the first, each
  naming its kind, the environment, and the commit, object, or path concerned.
- **FR-010**: `whisper integrity` MUST load the instance settings and the site configuration as
  other commands do, stop with their existing statuses when they are invalid, and then run the
  integrity check on the instance's repository.
- **FR-011**: `whisper integrity` MUST print its report as text by default and as JSON with
  `--format json`, and MUST exit 0 when the repository is sound and with a distinct, documented
  status when it is not, different from the statuses for a missing repository and for invalid
  configuration.

**Reading environments**

- **FR-012**: A trusted component MUST be able to resolve an environment, by the name the site
  configuration gives it, to its branch and head commit.
- **FR-013**: A trusted component MUST be able to list the entries of a directory and read the bytes
  of a file in an environment's head commit, without reading or changing the working copy.
- **FR-014**: Reads MUST refuse paths that are absolute, contain `..`, or are otherwise not a plain
  relative path inside the repository; MUST refuse to follow links; and MUST refuse files larger
  than 16 MiB, reporting the size.
- **FR-015**: Reads MUST fail with typed errors that name the environment and path: unknown
  environment, missing branch, missing path, not a file, not a directory, refused path, too large,
  and damaged repository.

**Security and isolation**

- **FR-016**: Repository operations MUST NOT read the user's or the system's Git configuration, and
  MUST NOT run the repository's hooks, filters, or any other program configured by the repository.
- **FR-016a**: Remote access MUST support local paths and HTTPS remote addresses. An HTTPS remote
  that requires authentication MUST be given the token stored for the site's Git remote. SSH remote
  addresses MUST be refused at clone and pull with a message naming the alternative. HTTPS
  certificates are checked against the platform's trust store; an optional local setting names one
  more certificate authority, for a self-hosted Git server with a private authority, and an
  unreadable or invalid one is refused as invalid configuration.
- **FR-016b**: The token is the secret `git.remote.token` of the environment given by
  `whisper pull --environment <name>`. As with `whisper secret`, `--environment` may be left out when
  the site defines one environment. It is needed only for an HTTPS remote: when no token is stored
  for that environment, the remote is contacted without one, and a refusal reports that no token is
  stored. Before the site directory holds a repository there is no site configuration, so
  `whisper secret` accepts any valid environment name and requires `--environment`, and the first
  `whisper pull` of a private remote needs `--environment` too; once the repository exists,
  environments are checked against the site configuration as before. When the cloned site
  configuration does not define the environment the token was stored for, `whisper pull` warns and
  names it, and the secret stays in the store, where `whisper secret list` shows it.
  *(Amended in analysis, 2026-12-17, with the user's approval: without it no token could be stored
  before the first clone, and SC-001 could not be met for private remotes.)*
- **FR-017**: Credentials for the remote MUST come only from the instance's secrets store, read as
  the Git remote trusted reader (feature 06), and MUST NOT be written to the repository, its
  configuration, the site directory, messages, logs, or telemetry. Remote addresses in messages MUST
  carry no user information beyond a user name.
- **FR-018**: Extensions MUST have no route to these operations; they remain reachable only through
  core components (Principle IX), and no adapter other than the binaries depends on the Git adapter.

**Observability**

- **FR-019**: Opening, cloning, pulling, the integrity check, and reads MUST each record a span and a
  counter of outcomes under the `whisper.git.` prefix, following the observability conventions
  (feature 03); the integrity check and pulls MUST also record their duration. Telemetry MUST NOT
  contain file contents or credentials.

### Key Entities *(include if feature involves data)*

- **Site repository**: the instance's working copy of the site's Git repository, at
  `<site directory>/repository`; the system of record for content and configuration.
- **Repository source**: where the site repository comes from: the `repository` instance setting, a
  local path or a remote address, plus the credential for it when one is needed.
- **Environment branch**: an environment from `site.toml` paired with its branch and that branch's
  head commit.
- **Pull outcome**: for each environment: the branch, the commit before and after, and whether it
  moved, was current, or was refused.
- **Integrity report**: the environments checked, each with its head commit, and every problem
  found, each with its kind and the environment, commit, object, or path concerned. Sound when it
  lists no problem.
- **Tree entry**: a name and kind (file, directory, link) in a directory of an environment's head
  commit.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An operator can bring up a new instance of an existing site, with its repository
  cloned and every environment present, by writing the instance settings, storing the remote's token
  when the remote is private, and running `whisper pull` once.
- **SC-002**: In 100 % of pulls where a remote branch's history was rewritten, the instance keeps
  that branch's previous commit and reports the refusal; no previously fetched commit is ever lost.
- **SC-003**: `whisper integrity` reports 100 % of the seeded problems in the test suite (a missing
  branch, a missing or altered object in any environment's history, a changed tracked file) and never
  reports a sound repository as unsound.
- **SC-004**: `whisper integrity` on a repository with 5,000 commits and 10,000 files completes in
  under 30 seconds on the CI machines, and reading a file of up to 1 MiB from an environment takes
  under 50 milliseconds at the 95th percentile.
- **SC-005**: After `whisper integrity`, the repository, its branches, and its working copy are
  unchanged in every test.
- **SC-006**: No credential appears in any output, log, telemetry record, or file outside the
  secrets store, across the whole test suite.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety (data integrity: Git as the system of record, damage detected before it
  is served, rewritten history refused) and DX (one command to check a repository). No effect on
  higher priorities.
- **Platforms**: Server (macOS, Windows, Linux). The ports are shared with administration and
  authoring, which add writing in feature 45; this feature's Git adapter is not built for mobile yet.
- **Core or extension**: Core primitive: Git is the system of record (Principle X), and only core
  components may reach the repository.
- **Offline behavior**: Opening, the integrity check, and reads work without a network. Clone and
  pull need the remote and fail cleanly, leaving the repository as it was.
- **Extensions, agents, and models**: N/A. Extensions and agents cannot reach these operations, and
  no model is involved.
- **Quality targets affected**: startup time (opening and the integrity check run at startup from
  feature 18), bounded by SC-004.

## Assumptions

- Commit signer verification is feature 08. This feature checks that a repository is sound, not who
  signed its commits; feature 08 adds the signer check to opening and pulling.
- Writing commits, pushing, and the review branch arrive with the admin client (feature 45) and the
  change-proposal features; this feature only reads and fetches.
- The working copy keeps the branch `whisper init` checked out. Choosing which environment an
  instance serves, and checking it out, is the server runtime's concern (feature 18); reads go
  through commits, so they do not depend on what is checked out.
- The `repository` instance setting and its accepted address forms are those of feature 04;
  `http://` and `git://` remain refused.
- The file-size limit for reads (16 MiB) matches the largest files the content features expect;
  media is handled by media-provider extensions, not read whole from Git.
- Telemetry follows feature 03; exit statuses follow the existing `whisper` table, adding one for an
  unsound repository.
