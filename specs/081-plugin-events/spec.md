# Feature Specification: Plugin Events

**Feature Branch**: `081-plugin-events`

**Created**: 2026-12-22

**Status**: Draft

**Input**: User description: "Feature 81. Plugin events — Let plugins define events of their own for other plugins: each declares its event types and their typed data in its manifest, and emits them as commands. The host dispatches an emitted event after the current dispatch ends, never inside it, and only one level deep: a handler of a plugin event cannot emit another. Dispatches stay within the request's budget and in a fixed order. A plugin that subscribes to another's events names it, and is validated against its manifest. Adds plugin events to the SDK. This is the safe equivalent of the custom hooks that plugins such as WooCommerce offer each other. *(IX, XI)*"

**Terms**: *Event*, *handler*, *dispatch*, *phase*, *share*, and *request budget* are those of feature 22; *proposal* is that of feature 26. A *plugin event* is an event that a plugin defines. The plugin that defines it, and alone can send it, is its *emitter*. To *emit* is to ask WhisperCMS to send one. A *subscriber* is another plugin that handles it. A *host event* is one of WhisperCMS's own, such as `request.received`.

## Clarifications

### Session 2026-12-22

- Q: What must the site grant to a plugin before it receives another plugin's events? → A: An event that is emitted while a visitor's request is handled reaches only plugins that are granted `observe-requests`. There is no grant for pairs of plugins.
- Q: May a subscriber propose changes to the answer? → A: Yes, by the same rules as for host events (feature 26).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A plugin tells other plugins what happened (Priority: P1)

The author of a shop plugin wants others to extend it without changing it. The shop declares an event, *product viewed*, with the product's number and its price, and emits it. A separate statistics plugin subscribes to it and counts views.

**Why this priority**: This is the feature. Without it, one plugin can only guess from addresses what another one does.

**Independent Test**: Install both plugins on a site and grant what they ask for. Visit a product: the statistics plugin logs the product's number and price, once.

**Acceptance Scenarios**:

1. **Given** a plugin that declares an event and one that subscribes to it, **When** the first emits it, **Then** the handler of the second runs once, with the data that was emitted.
2. **Given** an event with two subscribers, **When** it is emitted, **Then** both handlers run, one after the other, in the site's order of plugins.
3. **Given** an event without subscribers, **When** it is emitted, **Then** the emitter is told that it was taken, and nothing else happens.
4. **Given** data that does not fit the declaration, **When** it is emitted, **Then** it is refused with the reason, no handler runs, and the emitter goes on.
5. **Given** an emitter that fails after it emitted, **When** its handler ends, **Then** none of what it emitted is sent.

---

### User Story 2 - Events never run inside each other (Priority: P1)

An administrator needs a site that cannot get into a loop and does the same every time, whatever its plugins send each other.

**Why this priority**: Hooks that call hooks are how WordPress sites loop, and why nobody can say in which order things ran. The constitution forbids it (XI.4).

**Independent Test**: Install plugins that emit from each kind of handler, and one that tries to emit while handling a plugin event. Send the same requests twice: handlers run in the same documented order, and the last attempt is refused.

**Acceptance Scenarios**:

1. **Given** a handler of `request.received` that emits, **When** other plugins also handle `request.received`, **Then** they all run first, then the subscribers of the emitted event, and only then the handlers of `content.resolved`.
2. **Given** several emitted events, **When** they are sent, **Then** they are sent in the order in which they were emitted, each to all its subscribers before the next.
3. **Given** a handler of a plugin event, **When** it emits, **Then** it is refused as out of phase, is told so, and nothing is sent.
4. **Given** the same commit and the same requests, **When** they are sent twice, **Then** the same handlers run in the same order with the same data.

---

### User Story 3 - Emitted events do not make a site slow (Priority: P1)

A visitor should not wait longer because plugins talk to each other.

**Why this priority**: Without a bound, one plugin could multiply the work of every request.

**Independent Test**: Install a plugin that emits as much as it may, and 20 subscribers that use all they get. Every request is answered, and the handlers together stay within the budget of feature 22.

**Acceptance Scenarios**:

1. **Given** a handler that emits, **When** its events are sent, **Then** their handlers together use at most what the emitter left of its own share, and every other handler keeps its whole share.
2. **Given** an emitter that left too little for all the calls that its events cause, **When** they would be sent, **Then** none of these calls is made, which is logged and counted, and is no failure of anyone.
3. **Given** a subscriber that is stopped because that share was used up, **When** it ends, **Then** what it did is discarded, and it does not count towards its quarantine.
4. **Given** a site whose plugins declare no events, **When** requests arrive, **Then** they are answered as fast as before.

---

### User Story 4 - The administrator decides who tells whom (Priority: P1)

A plugin that sees visitors' requests could pass them on to a plugin that may not see them. The administrator decides who learns what.

**Why this priority**: Without a rule, a grant of `observe-requests` to one plugin would in effect be a grant to all that it emits to.

**Independent Test**: Install an emitter with `observe-requests` and two subscribers, one with what receiving needs and one without. Only the first receives events that are emitted while a visitor's request is handled, and the reports say why.

**Acceptance Scenarios**:

1. **Given** a plugin that declares events, **When** it is validated or installed, **Then** the report lists each event with its data, and whether the site lets the plugin emit.
2. **Given** a plugin that subscribes to another's events, **When** it is validated or installed, **Then** the report names that plugin and each event.
3. **Given** a plugin without the right to emit, **When** it emits, **Then** it is denied and told so, and nothing is sent.
4. **Given** an event emitted while a visitor's request is handled, **When** it is sent, **Then** only subscribers that are granted `observe-requests` get it.
5. **Given** a plugin that subscribes to another's events without requesting `observe-requests`, **When** it is validated, **Then** a notice says that it receives only what is emitted while the server starts or stops.
6. **Given** an event emitted while handling `system.started`, **When** it is sent, **Then** its subscribers need no grant to receive it, as for `system.started` itself.

---

### User Story 5 - Mistakes between two plugins show before the site runs (Priority: P2)

An administrator updates the shop plugin, whose new version no longer has a value that the statistics plugin reads. They learn it from `whisper validate`, not from missing statistics.

**Why this priority**: In WordPress, a renamed hook fails silently.

**Independent Test**: Install a subscriber whose declared use of an event does not match the emitter's manifest, in each possible way. Each is reported at its place, naming both plugins.

**Acceptance Scenarios**:

1. **Given** a subscriber that names an event that the emitter does not declare, **When** the site is validated, **Then** the problem names both plugins and the event, and a close name that exists.
2. **Given** a subscriber that uses a value that the event does not have, or has with another type, **When** the site is validated, **Then** that value is reported.
3. **Given** a required subscription whose emitter is not installed or not loaded, **When** a server starts, **Then** the subscriber is not loaded, and the report says why.
4. **Given** an optional one, **When** a server starts, **Then** the subscriber is loaded without it, and the report says so.
5. **Given** an emitter that adds a value to its event, **When** the site is validated, **Then** subscribers made before go on working.

---

### User Story 6 - A subscriber takes part in the answer (Priority: P2)

A shop emits *product viewed*. A plugin for recommendations subscribes to it, and wants a notice on that page.

**Why this priority**: Most hooks that plugins such as WooCommerce offer exist so that others can add something to the page.

**Independent Test**: Install a subscriber that proposes a notice when it handles the event. Visit a product.

**Acceptance Scenarios**:

1. **Given** a subscriber that handles a plugin event of a visitor's request, **When** it makes a proposal, **Then** it needs `propose-responses`, and is checked, judged by the theme, and applied as any other proposal.
2. **Given** an event emitted while handling `response.answering`, **When** a subscriber proposes a status or a redirect, **Then** it is refused as too late, as in any handler of `response.answering`.
3. **Given** an event emitted while handling `response.sent` or a system event, **When** a subscriber proposes, **Then** it is refused as out of phase.
4. **Given** proposals of the emitter and of a subscriber that conflict, **When** they are judged, **Then** the first in the site's order of plugins wins, whichever event each handled.
5. **Given** a subscriber that runs out of its part of the time, **When** it ends, **Then** none of its proposals counts.

---

### User Story 7 - Write and test both sides with the SDK (Priority: P2)

A developer writes an emitter or a subscriber in Rust or AssemblyScript, with types for the data, and tests each without the other.

**Why this priority**: Without the SDK, both sides would write and read the bytes of events by hand.

**Independent Test**: Follow the documentation to write an emitter and a subscriber in each language. Test each by its test files, then see them work together on a local site, also across languages.

**Acceptance Scenarios**:

1. **Given** the SDK in either language, **When** a developer declares an event in the project, **Then** the build writes it into the manifest, and emitting takes its typed values.
2. **Given** a subscriber, **When** its test file sends it another plugin's event, **Then** the handler runs as on a server, without the other plugin.
3. **Given** an emitter, **When** its test file expects certain events, **Then** the test fails if it emits others, and shows the difference.
4. **Given** an emitter in one language and a subscriber in the other, **When** they run on a site, **Then** every value arrives as it was sent.

---

### Edge Cases

- **A plugin that subscribes to its own event**: refused when validated. It can call its own code.
- **Two plugins that subscribe to each other's events**: permitted, as handlers of plugin events cannot emit.
- **A theme that declares, emits, or subscribes**: refused when validated, as for all host events but those of the sitemap.
- **An event emitted at `whispercms_start`**: refused as out of phase, as not every plugin is loaded yet.
- **An event emitted while handling `response.sent`**: sent after the visitor has the answer, within the budget of `response.sent`. While handling `system.started` or `system.stopping`: sent before the server goes on, within the emitter's limits.
- **A subscriber in quarantine, or no free place**: skipped, logged, and counted, as for host events.
- **An emitter that is granted nothing optional, or is in quarantine**: its events are never sent, and subscribers go on.
- **A hostile emitter that wants another plugin in quarantine**: it cannot get there by leaving too little work, and its data always fits the declaration.
- **Text with any character, the largest whole numbers, and numbers that no format has, such as "not a number"**: text and whole numbers arrive as they were sent; the last are refused.
- **Two events of the same name from different plugins**: different events, as the name of the plugin is part of an event's.
- **A subscriber that pretends to be the emitter**: impossible, as WhisperCMS and not the plugin says who emits.
- **An emitter that is removed from the site**: `whisper validate` reports what depended on it.

## Requirements *(mandatory)*

### Functional Requirements

**Declaring**

- **FR-001**: A plugin's manifest MAY declare events. Each MUST have a name, MAY have a description, and MUST list its values, each with a name, a type, and whether it may be missing. The full name of an event MUST contain the plugin's full name.
- **FR-002**: The types MUST be text, whole number, number, and yes or no, and lists of each. Data MUST NOT be nested further.
- **FR-003**: A plugin MUST declare at most 50 events, each with at most 50 values. A duplicate, an invalid name, or an unknown type MUST be a problem at its place.

**Subscribing**

- **FR-004**: A plugin's manifest MAY subscribe to events of other plugins, each by its full name, with the values that it uses and their types, and whether it is *required* or *optional*. A subscription to an own event, a duplicate, one without a handler, and a handler without one MUST be problems.
- **FR-005**: On a site, every subscription MUST be checked against the manifest of the emitter that is installed there: the event MUST be declared, and each value that the subscriber uses MUST be declared with the same type. A value that may be missing MUST NOT be used as one that is always there. Values that the subscriber does not name MUST be no problem.
- **FR-006**: A required subscription that does not match, or whose emitter is not installed or not loaded, MUST keep the subscriber from loading. An optional one MUST be left out, and the subscriber loaded. Both MUST be reported by `whisper validate`, `install`, and the start of a server. `whisper validate` MUST report the first as a problem; `install` MUST report it as a notice and install the plugin, so that plugins can be installed in any order.
- **FR-007**: Subscriptions MUST be registered only when a server starts, MUST NOT change while it runs, and MUST be part of the fingerprint that says whether two servers give the same answers.
- **FR-008**: Themes MUST NOT declare, emit, or subscribe to plugin events.

**Emitting**

- **FR-009**: A handler of a host event of a request or of the system, of an endpoint (since 2026-12-24, feature 27), and of what came of a call to a service (since 2026-12-24, feature 28) MUST be able to emit events that its own plugin declares, and no others. A handler of a plugin event or of an event of the sitemap (changed on 2026-12-27 by feature 38, AD-155), and the start of an extension, MUST be refused as out of phase.
- **FR-010**: Data MUST be checked against the declaration when it is emitted. What does not fit MUST be refused with a reason that the handler receives, logged and counted, and MUST NOT count as a failure.
- **FR-011**: One handler MUST be limited to 16 emitted events. The data of one MUST be limited to 16 KB and each value to 4 KB. What is larger MUST be refused, never cut.
- **FR-012**: The events of a handler that fails or exceeds its budget MUST all be discarded.
- **FR-013**: An emitter MUST NOT learn whether an event has subscribers, or what they did, and MUST NOT receive anything back.

**Sending**

- **FR-014**: An emitted event MUST be sent only after the dispatch in which it was emitted has ended for all its handlers, and before the next host event of that request. No handler MUST ever run inside another.
- **FR-015**: Events MUST be sent in the order in which they were emitted: that of the handlers that emitted them, then that within a handler. The subscribers of one MUST run one after another in the site's order of plugins (feature 26).
- **FR-016**: What a subscriber receives MUST be a copy of the values that it named, the event's name, and nothing else of the request. Nothing MUST pass from one request to another.
- **FR-017**: A subscriber MUST be able to call what the phase in which the event was emitted allows, but for emitting. That includes proposals, by every rule of feature 26. The limits of proposals MUST hold for each of its invocations, and those of an answer for all together.

**Budgets**

- **FR-018**: The handlers of the events that one handler emitted MUST together use at most what it left of its own share, in work and in processor time (feature 38, AD-158), each an equal part of it. The shares of all other handlers MUST be as without them, so the bounds of feature 22 hold.
- **FR-019**: If the part of each call that one handler's events cause would be below a fixed, documented least amount, none of these calls MUST be made. That, and a subscriber that ran out of its part, MUST be logged and counted, and MUST NOT count towards quarantine. Any other failure of a subscriber MUST count as for host events, for the subscriber only.

**Rights and privacy**

- **FR-020**: Emitting MUST need a new capability, requested in the manifest and granted in the site's policy, under the rules of feature 21.
- **FR-021**: An event that is emitted while a request is handled, `response.sent` included, MUST be sent only to subscribers that are granted `observe-requests`. One that is emitted while handling a system event MUST need no grant to receive. A subscriber that is left out for this reason MUST be told of in the reports. The documentation and the description of `observe-requests` MUST say that it includes what other plugins tell about requests.
- **FR-022**: The data of events MUST NOT be in logs, metrics, or traces by WhisperCMS.

**SDK, reports, and documentation**

- **FR-023**: The SDK MUST offer declaring, emitting, and handling plugin events, with types, in Rust and AssemblyScript alike. The build MUST write declarations, subscriptions, and the capability into the manifest: in Rust from the code, and in AssemblyScript, which cannot list the values of a type, from the project's settings, from which it also writes the types.
- **FR-024**: `whisper extension test` MUST let test files send events of other plugins to a subscriber, and expect what a plugin emits and what is refused. It MUST decide as a server does.
- **FR-025**: `whisper extension validate`, `install`, and `whisper serve` MUST list the events that each plugin declares and those that it receives, and from whom. A site's validation MUST tell of subscriptions that never receive anything because the emitter is not granted the right to emit, as a notice.
- **FR-026**: Sent events MUST be counted by outcome, timed, and in the traces of requests. Development mode (feature 26) MUST show the handlers of plugin events, with the event's full name.
- **FR-027**: The documentation MUST describe declaring, emitting, subscribing, types, limits, order, budget, and every reason for a refusal, with an emitter and a subscriber as examples that tests run. It MUST say how an emitter can change its events without breaking others.
- **FR-028**: Plugins made before this feature MUST go on working without being built again.

### Key Entities

- **Plugin event**: an event that a plugin defines: its full name, its description, and its values.
- **Value**: a named part of an event's data, with a type, and whether it may be missing.
- **Subscription to a plugin event**: the event's full name, the values used, and whether it is required.
- **Emission**: one event that a handler asked to send, with its data, kept until the current dispatch ends.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site whose plugins declare no events answers as fast as before this feature: its 95th percentile is within 2 % of the previous version's.
- **SC-002**: With a plugin that emits one event of 1 KB for each request and 20 subscribers that do nothing with it, 95 % of requests take at most 3 milliseconds longer than without them.
- **SC-003**: With plugins that emit as much as they may and subscribers that use all they get, no request spends more than 50 milliseconds of processor time on handlers or waits more than 1 second for them, and every request is answered.
- **SC-004**: The same 1,000 requests to the same commit, on macOS, Windows, and Linux, run the same handlers in the same order with the same data.
- **SC-005**: Of a million random emissions by a hostile plugin, none reaches a subscriber with data that does not fit the declaration, none starts a handler inside another, and none causes a second level of events.
- **SC-006**: In every combination of grants for an emitter and a subscriber, no plugin receives an event that the documented rules do not permit.
- **SC-007**: Every mismatch between a subscriber and an emitter that a test site has is reported before a server answers, naming both plugins.
- **SC-008**: A developer goes from nothing to two plugins that work together on a local site in under 20 minutes, by the documentation alone.
- **SC-009**: Every type and limit is in both SDKs, checked by the project's tests, and every value arrives unchanged between the two languages.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: plugins still never call each other. They exchange small, typed, checked copies through WhisperCMS, and the site grants the right to do so (IX.3, IX.5). Performance follows: an emitter pays for what it causes from its own share, and unused events cost nothing (SC-001, SC-003). DX: plugins can build on each other, and mismatches show early (US5).
- **Platforms**: the server on macOS, Windows, and Linux; writing plugins on the same. The rules are pure logic, so previews in admin clients can use them later.
- **Core or extension**: core. It carries messages between untrusted extensions, so it cannot be one itself.
- **Offline behavior**: everything works without a network.
- **Extensions, agents, and models**: events never persist and change nothing by themselves; change proposals come with 58. No model is needed or can be reached (VI).
- **Determinism (XI)**: events are sent in a fixed order, never inside a dispatch, and one level deep, so there is no feedback loop (XI.4).
- **Quality targets affected**: request latency, extension isolation, determinism, optional features, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `do_action()` in a plugin, such as `woocommerce_thankyou` | Emitting a declared event (here) |
| `add_action()` on another plugin's hook | A subscription that names the plugin (here) |
| `has_action()`, `did_action()` | Left out: an emitter does not learn of its subscribers |
| Plugin dependencies (`Requires Plugins`) | Required subscriptions (here) |
| Hook priorities | The site's order of plugins (26) |
| Hooks for orders and stock that change stored data | Change proposals (58) |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| `apply_filters()` between plugins, which gives a value back | The emitter would wait for untrusted code inside its own, which IX.5 and XI.4 forbid. |
| Hooks that call hooks | They are how loops arise (XI.4). |
| Passing live objects | Subscribers get copies of named values. |
| Hooks nobody declared | They cannot be checked, and break silently. |

## Assumptions

- The data of an event is flat, with lists of simple values. A plugin with more to say sends an identifier, or several events. Nesting can be added when a use needs it.
- Compatibility is decided by the values that a subscriber names, not by version numbers of events. An emitter that changes a type gives the event a new name.
- An event is sent on the server that handles the request. Events between servers are not needed.
- Emitting from plugin endpoints came with feature 27, by the same rules. Emitting from scheduled events comes with feature 66.
- Commands that persist something come with change proposals (58).
- Themes stay outside of plugin events. A theme shows what plugins contribute through proposals (26), and later through regions and content components (35, 36).
