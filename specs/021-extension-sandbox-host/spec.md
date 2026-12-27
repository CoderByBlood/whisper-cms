# Feature Specification: Extension Sandbox Host

**Feature Branch**: `021-extension-sandbox-host`

**Created**: 2026-12-20

**Status**: Draft

**Input**: User description: "Feature 21. Extension sandbox host — Implement the extension host as a runtime adapter behind
application ports: isolated, bounded WebAssembly instances, loaded only at startup; capability grants from the manifest and
site policy; execution budgets; quarantine of failing extensions; denial and logging of calls outside granted capabilities.
*(I, II, IX)*"

**Terms**: The *host* is the part of WhisperCMS that runs extensions. Each *invocation* is one call from the host into an
extension, with a beginning and an end. The *sandbox* is what an extension's code runs in; it reaches nothing outside except
what the host offers. A *capability* is the right to use one part of what the host offers. An extension *requests*
capabilities in its manifest, and the site *grants* them in its policy. A *budget* is how much work, time, and memory an
invocation may take. An invocation *fails* when the code faults or exceeds its budget. An extension in *quarantine* is not
invoked.

## Clarifications

### Session 2026-12-20

- Q: What happens when a site does not grant everything that an extension requests? → A: The manifest marks each request as
  required or optional. Without a required one the extension is not loaded; without an optional one it is, and calls to that part
  are denied and logged.
- Q: When does quarantine begin, and when does it end? → A: It begins with 5 failures within a minute and lasts a minute. Then one
  trial invocation decides: success ends it, failure doubles the wait, up to an hour. A restart ends it too.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An extension cannot harm the site (Priority: P1)

An administrator runs a site with an extension that is faulty, or was made to attack. Whatever its code does, it cannot read or
change anything of the site, the machine, or another extension, and it cannot make the server stop, hang, or run out of memory.
The site goes on being served.

**Why this priority**: This is the reason for the sandbox, and the project's first priority. Until it holds, nothing of any
extension may run.

**Independent Test**: Start a server with extensions that loop for ever, take all the memory they can, recurse without end, fault at
once, and try to reach outside their memory. Each is stopped within its budget and reported. All pages are answered as
without them, and a well-behaved extension beside them runs.

**Acceptance Scenarios**:

1. **Given** an extension whose code never ends, **When** it is invoked, **Then** it is stopped at the budget, the failure is
   logged with the extension's name and the reason, and the server answers requests meanwhile.
2. **Given** an extension that asks for more memory than an instance may have, **When** it is invoked, **Then** it does not get
   it, and the server's own memory stays within its limit.
3. **Given** an extension whose code faults, **When** it is invoked, **Then** only this invocation ends, and the server goes on.
4. **Given** two extensions, **When** one writes to all the memory it can reach, **Then** the other one's data, and the
   data of any other invocation, are unchanged.
5. **Given** an extension that stored something in its memory, **When** it is invoked again, **Then** nothing of it is there.

---

### User Story 2 - An extension gets only what the site granted (Priority: P1)

Before an extension may use anything the host offers, its manifest must request it and the site's policy must grant it. The
administrator sees what an extension requests when they install it, and decides by a reviewed, signed commit.

**Why this priority**: In most content management systems, every plugin can do everything. Explicit grants are what makes it
reasonable to run other people's code, and later features hang everything they offer on them.

**Independent Test**: Install an extension that requests the capability to write to the site's log. Without a grant it
cannot write there; with it, its line appears in the log under its name. Take the grant away and start again: the line is gone.

**Acceptance Scenarios**:

1. **Given** a package that requests capabilities, **When** it is validated or installed, **Then** the report lists each with
   what it allows, says which of them the site grants, and shows the exact lines that would grant the others. The policy is
   not changed.
2. **Given** an extension that requests a capability that the policy grants it, **When** it uses it, **Then** the call works.
3. **Given** an extension that uses something without having requested it, **When** the server starts, **Then** the extension is
   refused, naming what it uses and the capability that was not requested.
4. **Given** an extension with a *required* request that the policy does not grant, **When** the server starts, **Then** the
   extension is not loaded, and a warning names the capability and the lines that would grant it.
5. **Given** an extension with an *optional* request that the policy does not grant, **When** the server starts, **Then** the
   extension is loaded, and each call to that part is denied and logged, and tells the extension so, which can go on.
6. **Given** a policy that grants a capability which the extension does not request, **When** the server starts, **Then** the
   extension does not have it, and `whisper validate` reports the needless grant.
7. **Given** a running server, **When** the policy changes in the repository, **Then** nothing changes until the server is
   started on that commit.

---

### User Story 3 - A failing extension is put aside (Priority: P2)

An extension that fails is put in quarantine: the server stops invoking it, says so, and does not spend its time on it.

A single failure is not enough, or a visitor who finds one input that fails could turn the extension off for everyone. After a
while it is tried again.

**Why this priority**: One failure is contained by story 1 already. Quarantine keeps an extension that always fails from costing every
visitor its whole budget.

**Independent Test**: Run an extension that fails on certain input. Let it fail until it is in quarantine: it is no longer
invoked, the log says since when and why, and the other extensions and the site are not affected.

**Acceptance Scenarios**:

1. **Given** an extension that failed 4 times within a minute, **When** it fails a fifth time in that minute, **Then** it is not
   invoked any more, and one error in the log names it, its version, the reason, when it is tried again, and what the administrator can do.
2. **Given** an extension in quarantine, **When** something would invoke it, **Then** the caller is told so at once, and goes on
   without it.
3. **Given** a quarantine whose wait is over, **When** something would invoke the extension, **Then** exactly one invocation is
   let through as a trial. If it succeeds, the quarantine ends and the log says so. If it fails, the next wait is twice as long, up to
   one hour.
4. **Given** an extension in quarantine, **When** the server is started again, **Then** it gets a new chance.
5. **Given** an extension that fails fewer than 5 times in any minute, **When** it goes on like that, **Then** each failure is
   logged and counted, and it stays in use.

---

### User Story 4 - See what extensions do (Priority: P3)

An operator wants to know which extensions run, what they were granted, how long they take, and what was denied or failed.

**Why this priority**: The site is safe without it, but nobody can find a slow or suspicious extension without it.

**Independent Test**: Run a site with a good, a slow, a failing, and an overreaching extension. From the log and the
metrics alone, tell which is which.

**Acceptance Scenarios**:

1. **Given** a site with extensions, **When** the server starts, **Then** the log records for each the capabilities requested and
   those granted, and the report names the granted ones.
2. **Given** a call that is denied, **When** it happens, **Then** the log names the extension and the capability, and it is counted.
3. **Given** an extension that makes a million denied calls, **When** it runs, **Then** every one is counted, and the log
   has only a few lines of it.

---

### User Story 5 - Write an extension that runs (Priority: P3)

A developer writes a module from the documentation alone, and sees it run.

**Why this priority**: A host whose rules nobody can read has no extensions. Real uses come with the next features.

**Independent Test**: Follow the documentation to build, sign, install, and grant a small extension that writes a line to the
log. The line appears when the server starts.

**Acceptance Scenarios**:

1. **Given** the documentation, **When** a developer builds its example in a language that can produce a core module, **Then**
   it passes `whisper extension validate` and runs.
2. **Given** a module that uses something this version does not offer, or uses it with the wrong types, **When** it is
   validated, **Then** the report names it, and a close name that exists.

---

### Edge Cases

- **A module whose mere loading runs code**: refused when it is validated, and told to export that code as its start function, so
  that extension code runs only when the host calls it.
- **A module that declares more memory at the start than it may have**: refused when it is validated, before anything runs.
- **A module that calls the host again and again**: the work the host does for it counts towards its budget.
- **A module that passes the host addresses outside its memory, sizes that overflow, or text that is not valid**: that call is
  refused or the invocation ends as a failure. The host never reads or writes outside the module's memory.
- **Text from an extension in the log**: is limited in length and number, marked as the extension's, and cannot control the
  terminal or pass for a line of WhisperCMS.
- **A grant for an extension that is not installed**: reported by `whisper validate` as a warning, as it may come later.
- **A new version of an extension that requests more**: the new part is not granted by what was granted before.
- **An extension that fails already when the server starts**: it is not loaded, with the reason; the site is served without it.
- **Many invocations at once**: their memory together is limited. In each group of calls that has its own places (FR-006), no
  more run at once than the computer has processors. One beyond that waits as long as the clock allows it (FR-007a), and is then given up as busy. That is no failure of the extension.
- **The server is ending while extensions run**: each ends within a second by the clock, which is far shorter than the time that requests get
  to finish.
- **The machine is much slower**: limits that are counted decide alike everywhere. The limit in processor time is a second one for
  when the machine cannot keep up, and the log says which of them was reached.
- **The machine is busy with other things**: the time in which an invocation is paused is not its own. It goes on when the processor
  is free again, and is not held responsible for the delay. Only if it is not done after a second by the clock is it given up, as
  overdue. That is no failure of the extension either.
- **A platform that forbids making machine code at run time**, such as iOS: extensions run there with the same results,
  though slower.
- **A package whose manifest has no capabilities**: runs, and can use nothing but its own memory.
- **A site without extensions**: nothing is set up for them, and the server starts and answers as fast as before.

## Requirements *(mandatory)*

### Functional Requirements

**Isolation**

- **FR-001**: Extension code MUST run only in the sandbox. It MUST NOT reach files, the network, the clock, random numbers, the
  environment, other processes, or the server's memory by itself.
- **FR-002**: Every invocation MUST start from the module's own initial state. Nothing MUST pass from one invocation, or one
  extension, to another.
- **FR-003**: Data MUST pass between host and extension only as copies, and what comes from an extension MUST be limited in size
  and checked as untrusted. Nothing is passed *to* an extension yet; limits for that come with events (22).
- **FR-004**: The same module with the same input, the same grants, and the same answers from the host MUST give the same
  result on every platform, and on those that forbid making machine code at run time.

**Budgets**

- **FR-005**: Every invocation MUST have a limit for its memory, its counted work, its time, and the depth of its calls. The
  limits MUST be the same for all extensions, MUST be documented, and MUST NOT be something an extension can change.
- **FR-006**: An instance MUST have at most one memory of at most 16 MB, and at most 50,000 table entries. Calls of extensions MUST
  have places in groups, so that none takes the places of another group. The instances of each group MUST have at most 256 MB at one
  time:
  - **events**: the handlers of events. As many run as the computer has processors, at most 16.
  - **the theme**: its handlers. As many as for events, beside them.
  - **endpoints**: half as many as processors, at least 1 and at most 8. A handler that waits for a service gives its place back but
    keeps its memory, so at most 8 more that wait are added (AD-111).
  - **the sitemap**: what decides about its entries. One at a time.
  - **calls to services**: what is told of what came of them. One at a time.

  All together MUST have at most 320 MB on a computer with 4 processors, and at most 800 MB with 16 or more. (Changed from 2026-12-22 to
  2026-12-27 by features 25, 27, 28, and 38, which gave places of their own to the theme, endpoints, services, and the sitemap; before,
  all instances together had at most 256 MB.)
- **FR-007**: An invocation MUST be stopped at its limit of counted work, which an ordinary machine does in about 10 milliseconds,
  and in any case after 100 milliseconds of processor time. Processor time is the time in which a processor works on that invocation;
  the time in which it is paused, waits for a place, or waits for a service MUST NOT count. Work that the host does for an extension
  MUST count too.
- **FR-007a**: So that no visitor waits without end, an invocation MUST also be stopped after 1 second by the clock, the time in which it
  waits for a service aside. That MUST be logged as a warning with its own outcome, and MUST NOT count as a failure.
- **FR-008**: A fault, or a limit that is reached, MUST end only that invocation. Its result MUST be discarded, the caller MUST
  learn the reason, and the server MUST go on.

**Capabilities**

- **FR-009**: The manifest MAY list the capabilities an extension requests, each as required or as optional. A name this
  version does not know MUST be a problem, with a suggestion where one is close.
- **FR-010**: The site's policy MUST say which capabilities each extension is granted, by its full name. There MUST NOT be a grant for
  all extensions, for all of a publisher, or of all capabilities. A site's initial policy MUST grant none, except to the default theme what it needs, `log` and
  `read-content`, when the site is made with it (changed on 2026-12-25 by feature 32, AD-133; `whisper init --no-theme` grants none).
- **FR-011**: An extension MUST have a capability only if its manifest requests it and the policy grants it.
- **FR-012**: A module that uses a part of the host interface whose capability its manifest does not request, or anything that the
  host interface does not have, MUST be refused by `whisper extension validate`, by `install`, and on every load. So
  MUST a module that runs code by being loaded, and one with vector instructions, which is narrower than feature 20.
- **FR-013**: An extension with a required request that is not granted MUST NOT be loaded, and MUST be reported like a refused
  package, with the lines that would grant it. One with an optional request that is not granted MUST be loaded without it.
- **FR-014**: Every call that the granted capabilities do not cover MUST be denied, logged, and counted, MUST have no other
  effect, and MUST tell the extension that it was denied, so that it can go on.
- **FR-015**: Capabilities that the constitution forbids, such as writing directly, reading secrets, or reaching a model while a
  visitor waits, MUST NOT exist.
- **FR-016**: This feature MUST offer one capability: writing lines to the site's log. The features that follow add theirs: each MUST
  be a capability of its own.

**Loading**

- **FR-017**: A server MUST load extensions only when it starts, and only packages that passed every check of feature 20. What it
  loads MUST be exactly the bytes that were checked.
- **FR-018**: At the start each extension MUST be prepared and tried once: an instance is made and, if the module offers a start
  function, that function is invoked, all within a budget. One that fails MUST NOT be loaded. It MUST be reported like a refused package.
- **FR-019**: The granted capabilities MUST be part of the fingerprint that says whether two servers give the same answers.
- **FR-020**: Extension code MUST NOT run in `whisper extension validate`, `seal`, `install`, or `whisper validate`.

**Quarantine**

- **FR-021**: An extension that fails 5 times within a minute MUST be put in quarantine for one minute. While it is there, it MUST NOT
  be invoked. After that one invocation MUST be let through as a trial, and no second one beside it. A success MUST end the quarantine; a
  failure MUST start it again with twice the wait, up to one hour. After a success the first wait is one minute again.
- **FR-022**: Quarantine MUST affect only that extension. Its beginning, with the reason and the wait, and its end MUST be logged and
  counted, the beginning as an error. A new start of the server MUST end it.
- **FR-023**: Denied calls, invocations that found no free memory, and those that were stopped by the clock (FR-007a) MUST NOT count as
  failures. Whether an extension took too long MUST be decided by its processor time and its counted work, never by the clock.

**Reports and documentation**

- **FR-024**: `whisper extension validate` and `install` MUST list the requested capabilities and what each allows. With a site they MUST
  say which are granted, and show the lines that would grant the others. No command MUST change the policy.
- **FR-025**: `whisper serve` MUST report the granted capabilities of each extension it loaded. `whisper validate` MUST report
  grants that are not requested, requests that are not granted, and grants for extensions that are not installed.
- **FR-026**: Invocations MUST be traced, and counted with their outcome and duration. Data passed to or from an extension MUST
  NOT be in logs or metrics, except the lines that it writes itself. Metrics do not name extensions, so an invocation that uses more
  than half of its work or processor time MUST be logged with the extension's name, at most once a minute for each extension. One that
  completes, but takes longer by the clock than the processor time it may use, MUST be reported as a warning of its own, as often at
  most, which says that the extension is not to blame.
- **FR-027**: What an extension may write to the log MUST be limited to 1,000 bytes for a line, 20 lines for an invocation, and 100
  lines for a minute. Longer lines are cut. What is left out MUST be counted, and the log MUST say that something was.
- **FR-028**: The documentation MUST describe the host interface completely, with every limit and capability, and an example that tests
  build and run. The host interface's version MUST rise, and the manifest's schema document MUST describe the new setting.

### Key Entities

- **Host interface**: the functions that extensions can call, and those they offer to the host; it has a version.
- **Capability**: a name, what it allows, and the part of the host interface it opens.
- **Request**: a capability in an extension's manifest, required or optional.
- **Grant**: a capability that the site's policy gives to one extension.
- **Loaded extension**: a checked package that was prepared and tried, with its capabilities.
- **Invocation**: one call into an extension, with its input, budget, outcome, and duration.
- **Outcome**: a result, a fault, a limit reached, busy, or in quarantine.
- **Quarantine**: the state of one extension in one running server: since when, why, and when it is tried again.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In penetration tests with modules made to break out, there are 0 accesses outside the sandbox, and 0 calls without a
  granted capability have an effect.
- **SC-002**: A million random valid modules and host calls never end the server, hang it, or take more memory than allowed.
- **SC-003**: No invocation uses more than 100 milliseconds of processor time and the moment it takes to stop it, at most 10 more, and
  none takes longer than 1 second by the clock and that moment. An extension that
  always fails is invoked at most 10 times in an hour after its first failure, besides those already running when quarantine begins.
- **SC-004**: While extensions loop, fault, and take memory all the time, 95 % of requests are still answered in under 50
  milliseconds.
- **SC-005**: A site of 1,000 posts with 20 extensions of 1 MB each starts in under 1 second. An idle server without extensions stays
  under 50 MB of memory, and each loaded extension adds at most 1.5 times the size of its module and 100 KB. Besides that, the checks
  at the start may leave up to 16 MB in use once, whatever the number of extensions, as the system's allocator keeps memory it
  has once used. This replaces the 50 MB
  with 20 extensions of feature 20 (its SC-008), where no module stayed loaded.
- **SC-006**: A site without extensions starts as fast, and needs no more than 2 % more memory, than before this feature.
- **SC-007**: Invoking an extension that does nothing takes under 0.1 milliseconds.
- **SC-008**: An administrator learns from the report of one command everything an extension requests, and grants it by
  copying the lines shown.
- **SC-009**: Every reason for which an extension is refused, stopped, denied, or in quarantine has its own name and a message that
  says what to do.
- **SC-010**: The same extension gives the same results on every supported platform, with and without machine code made at run time.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: code of others is confined, bounded, and has only what was granted (IX.1 to IX.4, IX.8, IX.9). The cost for
  performance is bounded by SC-004 to SC-007.
- **Platforms**: the server on macOS, Windows, and Linux. What runs extensions must also build for admin clients, where previews use it
  later, and must work without making machine code at run time on iOS and iPadOS (XVIII.4).
- **Core or extension**: core. What confines extensions cannot itself be one.
- **Offline behavior**: everything works without a network.
- **Extensions, agents, and models**: extensions run here for the first time. They can write nothing but log lines, no change
  proposals exist yet, and no model can be reached.
- **Determinism (XI)**: what is loaded, and with which capabilities, depends only on the commit and the version of WhisperCMS, except
  that a machine which cannot finish an extension's start within the time limit leaves it out and reports it.
  Quarantine is a state of one running server, is reported, and is not part of the fingerprint.
- **Quality targets affected**: extension isolation, startup, request latency, idle footprint, optional features, extension API, and
  arc42 scenarios S-01 and P-02.

## Assumptions

- The constitution's "logged and quarantined" (IX.8) is read so that every failure is logged and counts towards quarantine, and that
  quarantine begins when failures repeat. A rule that one failure suffices would let any visitor who finds such an input turn off an
  extension for everyone. The plan records this reading as an architecture decision.
- Someone who finds an input that fails can still bring about a quarantine by repeating it. It affects only that extension, and the first
  waits are short.

- Nothing invokes extensions for visitors yet. Events come with feature 22, templates and themes with 23 to 25, and plugins'
  endpoints with 27. Until then an extension runs only when the server starts, and the host's other behavior is shown by tests.
- Writing to the log is the first capability because it is harmless, useful to developers, and shows requests, grants,
  and denials from end to end. Content queries, change proposals, storage, network, and models come with the features that need them.
- The limits of FR-006 and FR-007 are for invocations while a visitor waits. Agent tasks (67) get their own.
- Limits are fixed in this version. If sites need others, a setting can come later.
- Tools for writing extensions in a particular language are not part of this feature. The interface can be used from any language
  that produces a core module of WebAssembly 2.0.
- Reviewing grants in an app comes with extension management (52); until then they are edited in the policy, like publishers.
- What a site shows while its theme is in quarantine is decided with the theme runtime (25).
- Attacks that draw conclusions from the exact time something takes are made harder by giving extensions no clock. Beyond that they
  are not covered.
