# Feature Specification: Extension SDK

**Feature Branch**: `024-extension-sdk`

**Created**: 2026-12-21

**Status**: Draft

**Input**: User description: "Feature 24. Extension SDK — Publish the guest SDK that extension authors use, starting with Rust: the
typed events and commands, ergonomic handler registration, manifest generation, a local test harness that runs an extension against a
fake host, and a plugin starter template. Each later extension-facing feature adds its API to the SDK. This is the WordPress plugin
developer experience, without global hooks."

**Terms**: An *author* is a developer who writes an extension. The *SDK* is the library and tools an author uses to write, test, and
package one. A *handler* is the author's function that runs for one event. A *command* is a request an extension makes of the host,
such as writing a line to the log; today's host interface (0.3.0) has two: writing to the log and reading the data of the event being
handled. The *harness* runs an extension against a *fake host*, which the author's tests control: they send events, grant or deny
capabilities, and read what the extension did. A *test file* describes such a test without code: the events to send, the grants, and
what is expected. The *starter* is a new, ready-to-build plugin project. The SDK comes in two *languages*: Rust, and AssemblyScript, a
language with the syntax of TypeScript that compiles to WebAssembly. Both offer the same things, each in the way natural to it.

## Clarifications

### Session 2026-12-21

- Q: Is the SDK published to the public package registry in this feature, or used from the WhisperCMS repository until WhisperCMS's
  first release? → A: From the repository, by its Git address; publishing to a registry is part of the first release (FR-025).
- Q: Is Rust the only language? → A: No: AssemblyScript too, as the second language, because it reaches the JavaScript and PHP
  developers that WordPress attracts and compiles to small modules that need nothing the host does not offer.
- Q: What does AssemblyScript get? → A: Everything Rust gets: typed events and commands, handler registration, the generated manifest,
  the test harness, and the starter. The harness is therefore a `whisper` command that runs language-neutral test files, which Rust
  tests can also use as a library (FR-013).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Write a plugin with typed handlers (Priority: P1)

An author writes a plugin, in Rust or in AssemblyScript, that handles events as ordinary functions with typed data: a handler for
`request.received` receives the
request's method, path, query, and headers as named, typed values, and logs through a typed call. The author never handles memory
addresses, byte lengths, event numbers, or JSON, and cannot register a handler for an event that does not exist or call the host in a
way the host interface does not allow.

**Why this priority**: It is what the SDK is for. Today a plugin is written against raw WebAssembly imports and exports, which only
an expert can do and every author would get wrong in a different way.

**Independent Test**: In each language, write a plugin with one handler for each event of host interface 0.3.0 that logs a field of the
event's data; build it; load it in a server with the needed grants; send a request; the log shows each field as sent, and each handler
ran in its phase.

**Acceptance Scenarios**:

1. **Given** a plugin whose handler for `request.received` logs the request's path, **When** a server with the plugin installed and
   granted serves `/hello`, **Then** the log shows `/hello` from that plugin.
2. **Given** a handler for an event name that does not exist, or with the data of another event, **When** the author builds the
   plugin, **Then** the build fails, naming the handler, before anything runs, in either language.
3. **Given** a handler that logs, **When** the site grants `log` only optionally and not at all, **Then** the handler runs, the log
   call tells the handler it was denied, and the server counts and logs the denial as for any module.
4. **Given** an event whose data was cut at the host's limits, **When** the handler reads it, **Then** it sees which values were cut.

---

### User Story 2 - Get the manifest from the code (Priority: P1)

The author builds the plugin and gets its package folder: the module and its manifest. The events the manifest subscribes to and the
capabilities it requests come from the code itself: a handler is a subscription, and a capability the code uses is a request. The
plugin's identity, version, descriptive settings, and the capabilities it can do without come from the project's own settings. The
author then seals and signs the folder as today.

**Why this priority**: A manifest written by hand drifts from the code: a handler that never runs because its event is missing, or a
plugin that is refused because it uses what it did not request. Generating it removes that whole class of mistakes.

**Independent Test**: In each language, build a plugin with two handlers; the manifest lists exactly those two events and requests
`log` (which every SDK plugin uses for its failure messages) and `observe-requests`, as the module says; `whisper extension validate`
accepts the sealed and signed folder unchanged.

**Acceptance Scenarios**:

1. **Given** a plugin with handlers for `request.received` and `system.started`, **When** it is built, **Then** its manifest
   subscribes to exactly those two events, and requests `observe-requests`, which request events need.
2. **Given** a project whose settings mark a capability as optional, **When** it is built, **Then** the manifest requests it with
   `need = "optional"`, and with `"required"` otherwise.
3. **Given** a project whose identity is not a valid `publisher/name`, or whose version is not a semantic version, **When** it is
   built, **Then** the build stops and says which setting is wrong, as `whisper extension validate` would.
4. **Given** a plugin built twice from the same sources, **When** the two package folders are compared, **Then** their manifests are
   byte for byte the same.

---

### User Story 3 - Test a plugin locally against a fake host (Priority: P2)

The author tests the plugin on their own computer, without a site or a server: a test sends an event with chosen data to the plugin,
chooses which capabilities are granted, and checks what the plugin logged, what it was denied, and whether it failed or ran out of its
budget. In any language, the author writes such tests as test files and runs them with one `whisper` command; a Rust author can also
write them as ordinary Rust tests.

**Why this priority**: Without it, the only way to try a plugin is to install it in a site and start a server, which is slow and hides
why a handler failed. WordPress authors test plugins in isolation; WhisperCMS authors must be able to as well.

**Independent Test**: In each language's starter project, send `request.received` with the path `/hello` and check that the plugin
logged `/hello`; deny `log` and check that the denial was reported to the plugin; make a handler loop forever and check that the harness
reports it as over its budget, as a server would. Do the same once from a test file and once from a Rust test.

**Acceptance Scenarios**:

1. **Given** a plugin and a test that sends `request.received` with a chosen path, **When** the test runs, **Then** it can read the
   lines the plugin logged, with their levels, in order.
2. **Given** a test that grants no capabilities, **When** the plugin logs, **Then** the test sees the call denied, as a server with
   that policy would deny it.
3. **Given** a handler that never ends, or that uses more memory than an invocation may, **When** the test sends its event, **Then**
   the harness stops it and reports the same reason a server would, within one second.
4. **Given** a test that sends an event the plugin does not handle, **When** it runs, **Then** the harness says the plugin does not
   subscribe to it, as a server would not deliver it.
5. **Given** a test file whose expected log does not match what the plugin logged, **When** the command runs it, **Then** it exits
   with a failure and shows each difference, naming the test and the event; with every expectation met, it exits with success.

---

### User Story 4 - Start a new plugin from the starter (Priority: P2)

An author creates a new plugin project with one command, giving its identity and its language, Rust or AssemblyScript. The project
builds as it is into a package that
`whisper extension validate` accepts once sealed and signed, has one example handler and one example test that pass, and says in its
readme how to build, test, seal, sign, and install it.

**Why this priority**: The first ten minutes decide whether an author stays. WordPress has a plugin boilerplate and `wp scaffold
plugin`; WhisperCMS needs the same, but safe by default.

**Independent Test**: For each language, run the command on a clean computer with that language's documented prerequisites; build and
test the new project without changing it; seal, sign, validate, and install it in a site; start a server; the example handler's line
appears in the log.

**Acceptance Scenarios**:

1. **Given** the identity `acme/hello` and a language, **When** the author creates a project, **Then** a folder with a buildable
   plugin named `acme/hello` in that language exists, and nothing outside it is changed.
2. **Given** a folder that already exists and is not empty, **When** the author creates a project there, **Then** nothing is written
   and the command says why.
3. **Given** the new project, **When** its tests run, **Then** they pass without network access, once its dependencies are present.

---

### User Story 5 - Read the SDK's documentation (Priority: P3)

An author learns the SDK of their language from its documentation: every event with its data, every command with the capability it
needs and the
phases where it is allowed, and every way a handler can fail, each with an example that is compiled and run as a test.

**Why this priority**: Typed and discoverable is the DX promise of the constitution; an undocumented SDK breaks it.

**Independent Test**: Every example in either SDK's documentation compiles and passes as part of the project's checks.

**Acceptance Scenarios**:

1. **Given** any public item of either SDK, **When** the project's checks run, **Then** the item has documentation, and the checks
   fail for one without.

### Edge Cases

- A handler panics in Rust, or aborts or throws in AssemblyScript: the extension's invocation fails as any failing module does, it
  counts towards quarantine, and the harness reports the message where the language makes it available. An AssemblyScript module
  needs no import of its own to abort; the SDK routes it through the host interface.
- A handler reads an event's data in a phase that does not allow reading: the call is refused, as the host interface says, and the
  SDK surfaces it as an error value, never a crash.
- Event data that the SDK cannot parse (a newer host that adds a field, or a value it does not expect): unknown fields are ignored, so a
  plugin built for host interface 0.3 keeps working on any later 0.3 host; a missing required field fails the handler with a clear
  error.
- A plugin with no handlers and no start function: it builds, and the manifest subscribes to nothing.
- A plugin built with a later SDK whose host interface the site's server does not offer: the server refuses it with
  `incompatible-host`, as for any package, because the manifest's range is the SDK's.
- A module built with compiler settings that produce instructions the host refuses (such as vector instructions): the starter's
  settings avoid them, and building the package refuses a module that the host would refuse, naming the reason.
- The same capability used by several handlers: it is requested once.
- Two handlers for the same event: the build fails, naming both.
- A test file that is malformed, names an unknown event, or gives data that is not that event's: the command refuses it, naming the
  file, the line, and the problem, and runs nothing.
- A test file for a folder that holds no built package: the command says to build it first.
- A theme: the starter and the build make plugins only in this feature; the theme API comes with feature 25.

## Requirements *(mandatory)*

### Functional Requirements

**Languages**

- **FR-001**: The SDK MUST exist for two languages, Rust and AssemblyScript, and each MUST offer everything this specification
  requires, in the way natural to that language; a requirement below holds for both unless it names one.

**Events and commands**

- **FR-002**: The SDK MUST offer every event of host interface 0.3.0 — `request.received`, `content.resolved`, `response.answering`,
  `response.sent`, `system.started`, and `system.stopping` — each with its data as named, typed values exactly as the host interface
  documents them, including which values were cut.
- **FR-003**: The SDK MUST offer every command of host interface 0.3.0 — writing a line to the log at a level, and reading the data of
  the event being handled — as typed calls whose result says whether the call was done, denied, over a limit, or out of phase.
- **FR-004**: An extension built with the SDK MUST use the host interface only as its documentation allows: the SDK MUST NOT offer a way
  to make a call the host interface does not define, and the module it produces MUST pass the host's checks of modules.
- **FR-005**: Reading event data MUST ignore fields it does not know, so that a plugin keeps working on later hosts of the same
  compatible range.

**Handler registration**

- **FR-006**: An author MUST be able to register a handler for an event, and an optional start function, by marking or naming an
  ordinary function, as the language makes natural; the event is chosen by a name the SDK checks when the plugin is built, and the
  function's parameter type MUST match the event's data.
- **FR-007**: Registering an unknown event, the wrong data for an event, or two handlers for one event MUST fail the build with a
  message naming the function.
- **FR-008**: There MUST be no global hooks: a handler is reachable only through the event it is registered for, and nothing an
  extension does can register, remove, or reorder another extension's handlers.

**Manifest generation**

- **FR-009**: Building a plugin MUST produce its package folder: the module and a manifest whose `events` are exactly the events it has
  handlers for, and whose `capabilities` are exactly those its module uses, each `required` unless the project's settings mark it
  optional, plus `observe-requests` when it handles a request, content, or response event. Both SDKs write failure messages
  through the log, so every SDK plugin requests `log`.
- **FR-010**: The manifest's `id`, `version`, `name`, `description`, `license`, and `homepage` MUST come from the plugin project's
  settings, its `kind` MUST be `plugin` (themes come with feature 25), and its `host_interface` MUST be the range of the SDK
  version used; the build MUST refuse settings that `whisper extension validate` would refuse, with the same problem codes.
- **FR-011**: The same sources MUST give a byte-identical manifest on every build and on macOS, Windows, and Linux, and a
  byte-identical module on every build on the same platform.
- **FR-012**: The build MUST NOT seal or sign: sealing and signing stay `whisper extension seal` and the publisher's own key, so
  WhisperCMS still never handles a private key.

**Test harness**

- **FR-013**: The harness MUST run a built plugin of either language against a fake host: send any event of FR-002 with chosen data,
  choose the capabilities granted, and observe the lines logged with their levels, the calls denied, and the outcome of each invocation.
  It MUST be offered as a `whisper` command that runs test files, which state each test's events, data, grants, and expected results in
  a documented, language-neutral format, and as a library that Rust tests use directly.
- **FR-014**: The command MUST exit with success only when every expectation of every test file holds, and otherwise show each
  difference with the test's file, name, and event; it MUST refuse a test file that does not follow the format, naming the line, before
  running anything.
- **FR-015**: The harness MUST decide as a server does: the same capabilities, phases, limits, and budgets, so a plugin that passes its
  tests is not stopped by a server for a reason the harness could have shown.
- **FR-016**: The harness MUST report a failing invocation — a panic, a fault, or work, memory, or time over its limit — with the same
  reason a server gives, and return to the test instead of ending it.
- **FR-017**: The harness MUST need no site, server, network access, or signing key.

**Starter**

- **FR-018**: One command MUST create a new plugin project for a given `publisher/name` and language in a given folder that does not
  exist or is empty, with one example handler, one example test (a test file, and for Rust also a Rust test), and a readme with the
  steps to build, test, seal, sign, validate, and install it.
- **FR-019**: The new project MUST build into a package that `whisper extension validate` accepts once sealed and signed, and its test
  MUST pass, without any change by the author.
- **FR-020**: The command MUST refuse a folder that exists and is not empty, and an invalid identity, writing nothing.

**Versioning and growth**

- **FR-021**: Each SDK's version MUST say which host interface versions it supports; a plugin built with it MUST state that range in its
  manifest, and an SDK MUST NOT offer an event or command that the host interface version it targets does not have.
- **FR-022**: Each later feature that adds to the host interface MUST add the matching events, commands, manifest settings, and harness
  support to both SDKs in the same change, so each always covers the whole host interface; the project's checks MUST fail when the host
  interface has an event or command that either SDK lacks.

**Documentation**

- **FR-023**: Each SDK MUST document every public item; every example in its documentation, and each language's starter project, MUST
  be built and run by the project's checks.
- **FR-024**: `docs/guide/extensions.md` MUST teach writing a plugin with the SDK first, in both languages, and document the test file format,
  keeping the raw host interface as the reference for other languages.

**Distribution**

- **FR-025**: Authors MUST be able to depend on the SDK and use the starter command from the WhisperCMS repository, by its Git
  address and a version tag or commit. Publishing the SDK to a public package registry is part of WhisperCMS's first release, not of
  this feature; nothing in this feature publishes anything outside the repository.

### Key Entities

- **Event**: one of the six events of host interface 0.3.0, with its typed data and the list of values the host cut.
- **Command**: a request of the host — log, read event data — with the capability it needs, the phases that allow it, and its result.
- **Handler registration**: an author's function bound to one event, or the start function; checked when the plugin is built.
- **Plugin project**: the author's source project, whose settings give the manifest's identity and descriptions.
- **Generated manifest**: the manifest made from the plugin project and its handlers and capability use.
- **Fake host**: the harness's host, with the grants a test chooses, recording what the plugin did.
- **Test file**: a language-neutral description of tests: for each, the events to send with their data, the grants, and the expected
  log lines, denials, and outcomes.
- **Starter project**: the new plugin project that the starter command writes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An author with the documented prerequisites goes from nothing to a plugin that logs each visitor's path in a running
  local site in under 15 minutes, following only the documentation.
- **SC-002**: Each language's starter project, unchanged, builds, passes its tests, and, sealed and signed, is accepted by `whisper
  extension
  validate` and loaded by a server, on macOS, Windows, and Linux.
- **SC-003**: For each event of host interface 0.3.0, a plugin built with either SDK receives exactly the data that the host sends, value
  for value, including cut values, checked against the host's own examples.
- **SC-004**: In every manifest built in the project's tests, the events and capabilities equal those the code uses: none missing and
  none extra.
- **SC-005**: For every way a server can stop or deny an invocation, the harness reports the same outcome for the same plugin, event,
  and grants.
- **SC-006**: Reading and handling the largest event (16 KiB of data) with either SDK takes at most 10 % of one invocation's work budget,
  so the SDK leaves authors nearly all of their budget.
- **SC-007**: Each language's example plugin module is at most 256 KiB, so packages stay small and quick to check.
- **SC-008**: Every event and command of the host interface is in both SDKs, checked by the project's tests.
- **SC-009**: The same test file gives the same result for the same plugin on macOS, Windows, and Linux, and for a Rust plugin the same
  result as the same test written in Rust.

## Constitution Alignment *(mandatory)*

- **Priority served**: DX — typed, explicit, discoverable extension points instead of raw imports and global hooks (VII.1.4). Safety is
  unchanged: the SDK runs inside the extension's sandbox, gets no capability the host interface does not already give, and cannot widen
  any grant; manifests generated from the code make a plugin's requests match what it does, which helps reviewers (IX). Performance is
  protected by SC-006 and SC-007.
- **Platforms**: Authoring of extensions on macOS, Windows, and Linux, where authors build and test; the plugins it makes run on the
  server on all three (XVIII). The administration clients are not affected.
- **Core or extension**: Core tooling for extension authors, the guest side of the host interface. It is not on the out-of-core-scope
  list; the constitution's DX priority and arc42 section 5's Developer Experience name typed events and commands for authors.
- **Offline behavior**: Building and testing a plugin needs no network once the SDK and its dependencies are present; nothing in it
  calls home.
- **Extensions, agents, and models**: Extensions remain under the same sandbox, capabilities, budgets, and signatures; the SDK adds no
  write path and no model access. No model is needed to build, test, or serve a plugin.
- **Quality targets affected**: none of the server's; the SDK's own targets are SC-006 and SC-007.

## Assumptions

- Rust and AssemblyScript are the languages; others use the documented host interface directly until an SDK for them is a feature of
  its own.
- Authors install their language's toolchain themselves: Rust with its WebAssembly target, or Node.js with npm for AssemblyScript; the
  readme and `docs/guide/extensions.md` say how. The AssemblyScript SDK is used from the repository as the Rust one is (FR-025).
- The project's own checks build and test the AssemblyScript SDK and starter, so CI gains Node.js and the AssemblyScript compiler as
  tools of the build, pinned like the Rust toolchain; they are never part of WhisperCMS itself.
- The SDK supports host interface 0.3.0, as the server of this version offers it.
- Commands are those of host interface 0.3.0: response proposals (26), plugin events (81), endpoints (27), configuration (29), and every
  later service add their commands to the SDK in their own features (FR-022).
- The starter makes plugins only; the theme API and a theme starter come with feature 25.
- The harness runs the built module in WhisperCMS's own sandbox, not the handlers as native code, so that FR-015 holds; a test builds
  the plugin first.
- The harness is for authors' tests on their own computers; it does not replace `whisper extension validate`, which still checks a
  package as a site would, signature included.
- Translatable strings for admin text (arc42 5.5) come with the admin client features that show extension text.
