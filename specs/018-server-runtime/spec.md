# Feature Specification: Server Runtime

**Feature Branch**: `018-server-runtime`

**Created**: 2026-12-19

**Status**: Draft

**Input**: Feature 18 of `docs/features.md`: "Build the web server in `adapter-http` and run the deterministic
startup sequence: verify the repository and its signers, load configuration, ingest content, then bind ports.
The server runs on macOS, Windows, and Linux and provides a health endpoint, static asset serving, a clear "no
theme installed" response, and graceful shutdown. Rendered content is kept and reused until the served commit
changes or an item's visibility does. Adds `whisper serve`, and switches on the invariant tests that keep the
request path free of model calls. (VI, XI, XIII, XVIII)"

**Terms**: The *served commit* is the verified commit of one environment that a running server answers from. The
server is *ready* once every step of its startup succeeded. *Media* are the files below `media/` in the site
repository. *Rendered content* is the safe HTML and the outline made from an item's body (feature 16). An address
*names* something as feature 14 decides it, and *redirects* as feature 15 does.

## Clarifications

### Session 2026-12-19

- Q: What does the address of an existing page answer while no theme is installed? → A: Only a short "no theme
  installed" page, as temporarily unavailable; the item's content is not shown. (Changed on 2026-12-22 by feature 25,
  AD-096: the content is shown on a built-in page.)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Start a site with one command (Priority: P1)

An operator runs `whisper serve`. The server checks everything it is about to serve, in a fixed order, says what
it is doing, and only then accepts visitors. If anything is wrong, it says what and how to fix it, and stops
without ever having answered a request.

**Why this priority**: Nothing else in this feature works without it, and the order is what makes the site safe:
nobody sees a site that was not verified.

**Independent Test**: Serve a valid site and get an answer from it; then break the repository, a signer, the
configuration, the policy, and the content one at a time, and see each start refused with no port opened.

**Acceptance Scenarios**:

1. **Given** a site directory with a valid repository, **When** the operator runs `whisper serve`, **Then** the
   server checks the repository and its signers, then the configuration and the policy, then the content and its
   index, then listens, and prints the address it listens on, the environment, and the served commit.
2. **Given** no local repository and a configured remote, **When** the server starts, **Then** it clones the
   repository first, as `whisper pull` does.
3. **Given** a repository and a remote that cannot be reached, **When** the server starts, **Then** it warns and
   serves the last verified commit it has.
4. **Given** a commit whose signer is not allowed to make it, **When** the server starts, **Then** it reports the
   refusal and serves the last verified commit before it.
5. **Given** an invalid configuration, policy, or content, or a damaged repository, **When** the server starts,
   **Then** it reports every problem as `whisper validate` and `whisper integrity` do, exits with their status,
   and never listens.
6. **Given** an address that is already in use, **When** the server starts, **Then** it says so and exits.

---

### User Story 2 - Visitors get a correct answer at every address (Priority: P1)

A visitor opens an address. The server finds what it names at that moment and answers truthfully: a redirect leads
to the present address, media is delivered, an address that names nothing is "not found", and, when no theme shows
the site, a page that exists is shown as a plain built-in page (changed on 2026-12-22 by feature 25, AD-096; before,
it said that the site has no theme).

**Why this priority**: This is what a web server is for, and themes build on it.

**Independent Test**: With a site that has posts, a draft, a scheduled post, redirects, and media, request each
kind of address and compare the answers with `whisper address resolve` for the same moment.

**Acceptance Scenarios**:

1. **Given** the address of a visible item, archive, or listing, and no theme, **When** it is requested, **Then**
   the answer is a built-in page with its title and content, marked as not to be stored (changed on 2026-12-22 by
   feature 25, AD-096).
2. **Given** an address written otherwise than its canonical form, or one that was changed or is declared as a
   redirect, **When** it is requested, **Then** the visitor is sent to the present address, for good or for now as
   the redirect says, and the query part of the request is kept.
3. **Given** an address that names nothing, or an item visitors do not see, **When** it is requested, **Then** both
   get the same "not found" answer, so the hidden item is not revealed.
4. **Given** a scheduled post, **When** its moment passes while the server runs, **Then** the next request sees it,
   without a restart.
5. **Given** a malformed address or a method the server does not offer, **When** it is requested, **Then** the
   answer says so and nothing is looked up.

---

### User Story 3 - Media is delivered with the site (Priority: P1)

An author's images and files in `media/` are shown at the addresses the rendered content uses.

**Why this priority**: Content already links to these addresses (feature 16), and nothing answers there yet.

**Independent Test**: Request a file of each common kind and compare its bytes with the served commit; request it
again with what the first answer gave and get "not changed".

**Acceptance Scenarios**:

1. **Given** a file in `media/` at the served commit, **When** its address is requested, **Then** the visitor gets
   exactly its bytes, with the right type and size.
2. **Given** a browser that already has the file, **When** it asks whether it changed, **Then** it is told that it
   has not, without getting the bytes again.
3. **Given** a path that leaves `media/`, a link, or a file whose name starts with `.`, **When** it is requested,
   **Then** it is "not found".
4. **Given** a file that could run script in the site's name, such as an SVG or HTML file, **When** it is opened by
   itself, **Then** its script does not run.
5. **Given** a file changed in the working copy but not committed, **When** it is requested, **Then** the served
   commit's version is delivered.

---

### User Story 4 - Know whether the server is healthy (Priority: P2)

A load balancer, container platform, or monitoring tool asks one fixed address whether the server can take traffic.

**Why this priority**: Every way of hosting a server relies on it, and blue-green swaps (feature 40) will too.

**Independent Test**: Ask during startup, while serving, and during shutdown, and compare the answers.

**Acceptance Scenarios**:

1. **Given** a ready server, **When** the health address is requested, **Then** it answers healthy at once, without
   reading content, and the answer may not be stored by caches.
2. **Given** a server that is shutting down, **When** it is requested on a connection that is already open, **Then** it
   answers unhealthy; a new connection is refused.
3. **Given** a server still starting, **When** it is requested, **Then** the connection is refused.
4. **Given** any answer of the health address, **When** a stranger reads it, **Then** it reveals no path,
   version, commit, or configuration.

---

### User Story 5 - Stop without cutting visitors off (Priority: P2)

An operator stops the server with Ctrl+C or the platform's way to end a service. Requests being answered are
finished, new ones are refused, and the process ends.

**Why this priority**: Restarts were how configuration changes are applied until feature 40. (Changed by feature 40: they still are for settings of the machine, secrets, and a new version.)

**Independent Test**: Start a slow download, stop the server, and see the download complete, a new connection
refused, and exit status 0.

**Acceptance Scenarios**:

1. **Given** requests in progress, **When** the server is told to stop, **Then** it takes no new ones, finishes
   those, and exits with status 0.
2. **Given** a request that does not finish within the time allowed, **When** that time passes, **Then** the server
   closes it, says how many it closed, and exits with status 0.
3. **Given** a second signal to stop, **When** it arrives while the server is finishing, **Then** it stops at once.
4. **Given** a signal during startup, **When** it arrives, **Then** the process ends at once with the platform's own
   status and leaves no half-made index or repository; an interrupted clone leaves only a temporary folder, which the
   next start removes.

---

### User Story 6 - Rendering once is enough (Priority: P2)

The HTML of an item is made when it is first needed and reused, so a busy site does not do the same work again.

**Why this priority**: The result is the same for the same commit until something becomes visible, so making it
again is waste (agreed in feature 16).

**Independent Test**: Through the operation that themes will use, ask for an item's rendered content many times and count how often it was made; then let an
item it links to become visible and see it made anew, once.

**Acceptance Scenarios**:

1. **Given** an item rendered before, **When** it is needed again and nothing changed, **Then** the kept result is
   used and is identical to a new one.
2. **Given** an item that links to a scheduled post, **When** the post becomes visible, **Then** the next result has
   the link.
3. **Given** many requests for one item that is not kept yet, **When** they arrive at the same time, **Then** it is
   made once.
4. **Given** a site larger than what may be kept, **When** every item is requested, **Then** memory stays within its
   limit and every answer is correct.

### Edge Cases

- `whisper pull` runs while the server runs: the server goes on answering from its served commit, media included;
  a restart takes the new one (live updates are feature 39).
- Another server on the same site directory: refused as "in use". `whisper rebuild-index` works beside a server, which
  takes the new index at its next start (changed on 2026-12-24 by feature 30, AD-118; it was refused before).
- The index is missing, of another version, or of another commit: the server builds it; one that already matches is
  used as it is, so a restart is quick.
- The site has several environments and none was named, or an unknown one was: refused, naming them, as by
  `whisper pull`.
- The base address has a path, such as `https://example.com/blog/`: addresses outside it are "not found", except the
  health address.
- The same server is reached under another host name: it answers the same; redirects on the site never repeat a host
  name that the request gave.
- A request that is too large, or that is sent too slowly: it is ended, and others are not held up.
- The index or the repository cannot be read while serving: that request gets an error without details, the operator
  gets them in the log, and the server goes on.
- A defect makes one request fail: only that request gets an error.
- The clock moves backwards: an item is shown or hidden by the clock as it is at each request.
- A very large file in `media/`: it is read as a whole once, when it is first delivered after a start, one file at a
  time; after that it is delivered in pieces from a private copy on disk. A file of zero bytes is delivered as such.

## Requirements *(mandatory)*

### Functional Requirements

**Startup**

- **FR-001**: `whisper serve` MUST start a server for one environment of the instance, found through the same
  settings, options, and variables as the other commands.
- **FR-002**: Startup MUST follow one fixed order: get the repository (clone it if there is none yet; a start does not pull, changed by feature 39); check its integrity and that every environment's commits are verified; load the
  configuration and the policy; check and index the content; then listen. A failed step MUST end startup, and
  nothing may listen before the last step.
- **FR-003**: A remote that cannot be reached, or refuses the credentials, MUST be a warning in the log when the repository is
  present, and an error when it must be cloned. When it is present, the remote is asked once after the start whether it has
  something new, and nothing waits for that (changed by feature 39). Without a configured remote, nothing is contacted.
- **FR-004**: The server MUST serve only a verified commit, and report each refused one with its reason.
- **FR-005**: Every problem MUST be reported as the existing commands report it, with the same exit statuses. An
  address that cannot be listened on MUST be named, with the reason.
- **FR-006**: The index MUST be built when it does not match the served commit and configuration, and reused when it
  does.
- **FR-007**: The address to listen on MUST be a local instance setting that an option and a variable override. By
  default only the same machine can reach the server; the documentation MUST say what to consider before opening it.
- **FR-008**: The configuration, the policy, and the served commit MUST NOT change while the server runs.
- **FR-009**: The same commit, settings, and program version MUST give the same state: startup MUST report a
  fingerprint of it, equal on every platform.

**Answering**

- **FR-010**: The server MUST read the clock once for each request and answer everything in it for that moment.
- **FR-011**: The answer to an address MUST agree with `whisper address resolve` for that moment. For a malformed
  address, which that command calls "not found", the server MUST say that the request is malformed (400); and it
  delivers files below `/media/`, which that command does not know.
- **FR-012**: While no theme shows the site, an address that names something visitors see MUST be answered with a
  built-in page that shows its content: a success (200), never stored by caches. It MUST NOT say anything about the
  installation. (Changed on 2026-12-22 by feature 25, AD-096: before, the answer was "no theme installed", 503, without
  the content.)
- **FR-013**: Redirects MUST say whether they are for good or for now, as feature 15 decided; a canonical redirect is
  for good. The request's query MUST be kept, unless the target has one.
- **FR-014**: For the site, the server MUST answer reading requests only, with or without the body; another method MUST
  be refused, naming those offered. Only the endpoints of plugins, below `/_whisper/plugins/`, MAY have other methods
  (changed on 2026-12-24 by feature 27, AD-105).
- **FR-015**: A hidden item MUST be answered exactly as one that does not exist.
- **FR-016**: Media MUST be delivered from the served commit, below the base address at `/media/`, with its type, its
  size, and a mark by which a browser can ask whether it changed; a part of a file MUST be delivered when asked for,
  since players of sound and video need it. Links, names that start with `.`, and paths that leave `media/` MUST NOT be
  served.
- **FR-017**: Every answer MUST tell browsers not to guess types, and media opened by itself MUST NOT run script.
- **FR-018**: The health address MUST be fixed, outside what content may use, independent of the base address, and
  behave as User Story 4 says. Addresses below `/_whisper/` are the server's: an item's address, a declared redirect,
  or a base address there MUST be reported as a problem.
- **FR-019**: An internal error MUST end only its own request, with an answer that gives no details and a reference by
  which the operator finds them in the log.
- **FR-020**: The server MUST bound the size of a request's head and body, the time to receive them, and the number of
  connections, so that one visitor cannot use it up.

**Rendered content**

- **FR-021**: Rendered content MUST be kept and reused for as long as it is identical to a new result: until the served
  commit or the visibility of the item or of one it links to changes.
- **FR-022**: What is kept MUST stay within a fixed limit of memory, MUST NOT be written to disk or Git, and MUST be
  lost without harm.

**Stopping and observing**

- **FR-023**: The server MUST stop gracefully on Ctrl+C and the platform's request to end a process, allowing up to 30
  seconds for requests in progress, as User Story 5 says.
- **FR-024**: Each request MUST leave a trace, a log event, and metrics of its count, duration, and outcome. None may
  hold a visitor's address, a query, a cookie, or another header's value.

**Keeping models out of the request path**

- **FR-025**: The build MUST fail when code that answers requests could reach a model, in the product's own structure
  and not only in tests of behaviour, so that a later feature cannot add it unnoticed.
- **FR-026**: The acceptance tests of the server MUST pass with no network but the server's own, showing that answers
  depend on no model and no other service.

### Key Entities

- **Server settings**: the listening address and the environment; local to the instance, never in Git.
- **Served state**: the environment, the served commit, the configuration, the policy, and their fingerprint; fixed
  for the life of the process.
- **Request**: a method, an address, and the moment it is answered for.
- **Answer**: a page of the theme or a built-in page, redirect, media, not found, refused, or failed.
- **Rendered entry**: an item's rendered content with how long it stays valid.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site of 1,000 posts whose index is up to date accepts requests within 1 second of the command, not
  counting the time to reach a remote.
- **SC-002**: With 10,000 posts and 50 visitors at a time, 95 % of answers take under 50 milliseconds.
- **SC-003**: Each way startup can fail in User Story 1 ends with its documented status and no port opened, in every
  one of its tests.
- **SC-004**: For every address of a generated site, the server's answer agrees with `whisper address resolve`, as
  FR-011 says.
- **SC-005**: An idle server of a site with 1,000 posts uses under 50 MB of memory and no measurable processor time.
- **SC-006**: In 100 stops under load, no answer that had begun is cut off within the time allowed.
- **SC-007**: An item asked for 1,000 times is rendered once, and each result is identical.
- **SC-008**: Two servers started from the same commit on two platforms report the same fingerprint.
- **SC-009**: An operator starts a server for an existing site with one command, and, when it does not start, the
  message says what to do.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety first: nothing unverified is ever served, and hidden content is never revealed. Then
  Performance, by a quick start and by rendering once.
- **Platforms**: the server on macOS, Windows, and Linux.
- **Core or extension**: core. Serving, startup, and stopping are primitives no extension may own; presentation stays
  with themes.
- **Offline behavior**: a server with a repository starts and serves without a network; a remote that cannot be
  reached is a warning.
- **Extensions, agents, and models**: no extension runs yet. No model is needed or reachable to answer a request, and
  the tests that keep it so start here.
- **Quality targets affected**: startup, request latency, idle footprint, determinism, model-free request path, and
  platform support.

## Assumptions

- The server speaks plain HTTP and is meant to stand behind a proxy that adds encryption when it faces the internet.
  It therefore listens on the same machine only by default, at `127.0.0.1:8080`.
- Rate limits, CORS rules, and limits from site configuration are the ingress controller's (feature 19); this feature
  has fixed limits only.
- Media is served here as plain files. Media references, checking that a file exists, and media providers are feature
  37. All media of the served commit is public, also that of a draft.
- Until themes exist (feature 25), no visitor sees rendered content, so its reuse (User Story 6) is built as the
  operation themes will call and shown by tests, not by answers of the server.
- The health address is `/_whisper/health`.
- SC-001 and SC-005 are measured with a history of 300 commits and an index that is up to date: checking the
  repository's integrity takes longer with a longer history.
- Out of scope: live updates (39), swapping to a new configuration without a restart (40), themes and error pages of a
  theme (25, 32), feeds, sitemaps, and search, HTTPS in the server, several sites in one process, and running as a
  system service.
