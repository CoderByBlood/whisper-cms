# Feature Specification: Event Bus and Request Phases

**Feature Branch**: `022-event-bus-phases`

**Created**: 2026-12-20

**Status**: Draft

**Input**: User description: "Feature 22. Event bus and request phases — Implement typed request, content, response, and system
events. Request handling runs four deterministic phases: observe, propose, apply, finalize. Subscriptions come from manifests and
are registered at startup. Phase rules prevent re-entrant dispatch, and every handler runs under a budget. This replaces
WordPress actions and filters. *(IX, XI)*"

**Terms**: An *event* is a typed message from the host that something happened: a visitor's request arrived, an address was resolved
to content, a response is about to be written or was sent, or the server started or is stopping. Events come in five *families*: request,
content, response, system, and, since 2026-12-27 (feature 38, AD-155), sitemap. An extension *subscribes* to events in its manifest. A *handler* is the extension's code that the host
invokes for one event. A *dispatch* is the delivery of one event to every subscribed handler, one after another. A *phase* is one
step of handling a request: **observe** (the host publishes the request's events), **propose** (handlers run and return what they
propose), **answer** (the theme or an endpoint makes the answer; since 2026-12-22, feature 25, AD-094), **apply** (the theme decides what of that is used), and **finalize** (the response is written and everything of the request
is discarded).

## Clarifications

### Session 2026-12-20

- Q: Are events dispatched live by the running server in this feature, or only defined and tested? → A: Live. Each request that
  passes ingress, except one for the health address, dispatches request, content, and response events, and the server dispatches
  *started* and *stopping*. The response itself is not changed until feature 26.
- Q: Do subscriptions need a grant in the site's policy? → A: Request, content, and response events need the capability
  `observe-requests`, requested as required or optional and granted like `log`. System events need no grant.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An extension reacts to what happens on the site (Priority: P1)

A developer wants an extension to do something when visitors ask for pages, or when the server starts. In WordPress they would
hook an action. Here they name the events in the extension's manifest, export one handler, and the host invokes it for each
such event, with the event's data.

**Why this priority**: Without events, extensions run only when the server starts. Every later extension feature, from themes to
plugins' proposals and endpoints, is built on this.

**Independent Test**: Install a plugin that subscribes to request events and writes one line to the log for each, naming the
method and path it received. Send requests: each one leaves its line, in order, with the right data.

**Acceptance Scenarios**:

1. **Given** a plugin subscribed to request events, **When** a visitor sends a request that passes ingress, **Then** the plugin's
   handler is invoked once for it, with the request's method, path, and query.
2. **Given** a plugin subscribed to the system event *started*, **When** the server is ready to answer, **Then** the handler is
   invoked once, before the first request is handled.
3. **Given** a plugin subscribed to the system event *stopping*, **When** the server is asked to stop, **Then** the handler is invoked
   once, after new requests are refused and within the time requests get to finish.
4. **Given** a request that ingress refuses, **When** it is refused, **Then** no handler is invoked for it.
5. **Given** a plugin that subscribes to nothing, **When** requests arrive, **Then** it is never invoked for them.
6. **Given** a plugin subscribed to the response event *sent*, **When** a response has been written, **Then** the handler is invoked
   once for it, with its status, its size, and how long the request took, and the visitor does not wait for it.

---

### User Story 2 - Every request runs the same steps in the same order (Priority: P1)

An administrator needs a site that behaves the same on every server and every time, however many extensions it has.

**Why this priority**: Unordered hooks are why WordPress sites behave differently from one load to the next, and why they are hard
to debug. Determinism is a principle of the constitution (XI).

**Independent Test**: Send the same 1,000 requests twice to a site with several subscribed plugins, on two machines. The handlers
are invoked in the same order, with the same data, with the same results each time.

**Acceptance Scenarios**:

1. **Given** several plugins subscribed to the same event, **When** it is dispatched, **Then** their handlers run one after another, in
   the site's order of plugins, and those that it does not name after them in the order of their full names (changed on 2026-12-22
   by feature 26, AD-101).
2. **Given** a request, **When** it is handled, **Then** its phases run in the order observe, propose, answer, apply, finalize, and
   none is skipped or repeated.
3. **Given** a handler, **When** it tries to do something that its phase does not allow, **Then** that call is refused, the handler is
   told why, and the attempt is logged and counted.
4. **Given** a handler, **When** it is running, **Then** nothing it does can cause another dispatch before its own has ended. Events
   of plugins that it emits are sent afterwards (since 2026-12-23, feature 81, AD-102).

---

### User Story 3 - Handlers cannot slow the site down beyond a fixed bound (Priority: P1)

A visitor should not wait for an extension that is slow, broken, or hostile.

**Why this priority**: Handlers of request events run while a visitor waits. Without a bound for all of them together, 20 slow
extensions would make every page slow.

**Independent Test**: Install 20 plugins whose request handlers use their whole budget. Each request is answered within the
bound for all handlers together, and the plugins that were not reached are reported.

**Acceptance Scenarios**:

1. **Given** the handlers of one request, **When** they run, **Then** together they take at most the request's budget for handlers,
   and each one at most its share of it.
2. **Given** a handler that fails or exceeds its share, **When** that happens, **Then** only that invocation ends, it counts
   towards that extension's quarantine as in feature 21, and the request goes on with the next handler.
3. **Given** an extension in quarantine, **When** an event it subscribes to is dispatched, **Then** it is skipped, and the other
   handlers run as usual.
4. **Given** a site with no subscribed handler for an event, **When** that event would be dispatched, **Then** nothing is prepared
   for it and the request takes no longer than before.

---

### User Story 4 - The site decides what extensions may observe (Priority: P2)

An administrator wants to know which extensions see visitors' requests, and to choose whether they may.

**Why this priority**: What a visitor asks for is information about that visitor. The administrator should see and decide who
receives it, as they do for capabilities.

**Independent Test**: Install a plugin that subscribes to request events and requests `observe-requests`. Without a grant its
handler is never invoked for requests, and the reports say why; with the grant it is.

**Acceptance Scenarios**:

1. **Given** a plugin with subscriptions, **When** it is validated or installed, **Then** the report lists each event it subscribes to
   and what that event shows the extension, and with a site, whether `observe-requests` is granted and the lines that would grant it.
2. **Given** a plugin that subscribes to request, content, or response events without requesting `observe-requests`, **When** it
   is validated, installed, or loaded, **Then** it is refused, naming the capability.
3. **Given** a plugin that requests `observe-requests` as optional, **When** the site does not grant it, **Then** the plugin is
   loaded, its request, content, and response subscriptions are not registered, and the report says so.
4. **Given** a server that starts, **When** it registers subscriptions, **Then** its report names, for each extension, the events it
   will receive.
5. **Given** any event, **When** its data is passed to an extension, **Then** it never contains the visitor's address, cookies, or
   credentials.

---

### User Story 5 - Write a handler from the documentation (Priority: P3)

A developer writes an extension that handles an event, from the documentation alone.

**Why this priority**: Events are useless if nobody can write a handler. The SDK (24) makes it easier later; until then the
interface itself must be clear.

**Independent Test**: Follow the documentation to build an extension that subscribes to request events and logs the path, sign and
install it, and see its lines when requests arrive.

**Acceptance Scenarios**:

1. **Given** the documentation, **When** a developer builds its example, **Then** it passes `whisper extension validate` and runs.
2. **Given** a manifest that names an event that does not exist, **When** it is validated, **Then** the report names it, and a
   close name that does.

---

### Edge Cases

- **A theme that subscribes to events**: refused when validated, except for `sitemap.entries` and `sitemap.additions` (changed on
  2026-12-27 by feature 38, AD-155). Themes handle routes (25); all other events are for plugins.
- **A subscription without a handler in the module**, or a handler without any subscription: refused when validated, naming
  what is missing.
- **The same event subscribed twice in one manifest**: refused when validated.
- **A request whose path, query, or headers are very large**: what is passed is limited in size; longer values are cut and marked
  as cut, and the handler can tell.
- **A request with headers that carry personal data or credentials**: cookies, authorization, and the visitor's address are never
  passed. Other headers are passed only from a fixed list.
- **An extension in quarantine when the server stops**: it is not invoked for *stopping*.
- **Many requests at once**: each request's handlers run one after another; different requests run side by side, within the
  memory limit that feature 21 sets for the handlers of events (FR-006 there). A handler that finds no memory is skipped as busy, which is no failure.
- **The server is stopping while handlers run**: they finish within their budget; the *stopping* event comes after.
- **A handler that runs out of phase** (for example, a later feature's call that is only allowed while applying): refused, and the
  extension is told so; it is no failure.
- **Events for a request that is answered by the server itself** (the health address, a redirect, or media):
  request and response events are dispatched for every request that passes ingress except the health address, which stays as fast
  and as independent of extensions as possible.
- **A site without extensions, or without subscriptions**: nothing is set up for events, and requests are answered as before.

## Requirements *(mandatory)*

### Functional Requirements

**Events**

- **FR-001**: The host MUST define events in five families: *request* (a request passed ingress), *content* (the request's address was
  resolved to a content item), *response* (*answering*: the response's status and headers are known and it is about to be written;
  *sent*: it was written), *system* (*started*, *stopping*), and *sitemap* (*entries*, *additions*: the sitemap is being made; since
  2026-12-27, feature 38, AD-155). Each event MUST have a documented, versioned shape, the same on every platform.
- **FR-002**: The running server MUST dispatch these events live: request, content, and response events for each request that passes
  ingress, except one for the health address, and the system events *started* and *stopping*. Handlers MUST NOT change the response
  themselves; they can propose changes (since 2026-12-22, feature 26, AD-097).
- **FR-003**: An event MUST carry only what its documentation lists. A request event MUST carry the method, path, query, and the
  headers of a fixed documented list. It MUST NOT carry the visitor's address, cookies, authorization, or the body. A content event
  MUST carry the item's kind and address. *answering* MUST carry the status and the headers of a fixed list. *sent* MUST carry the
  status, the size of the body that was written, how long the request took, and whether it was written to the end.
  Request events and both response events MUST also carry `feed`, the format of the feed that was asked for or `null` (since 2026-12-25,
  feature 31).
- **FR-004**: What is passed to an extension in one event MUST be limited to 16 KB, each value to 4 KB. A longer value MUST be cut and
  marked as cut. What is passed MUST be a copy; nothing an extension does changes it for the next handler.

**Subscriptions**

- **FR-005**: A plugin's manifest MAY list the events it subscribes to, and a theme's `sitemap.entries` and `sitemap.additions` (changed on
  2026-12-27 by feature 38, AD-155). A name this version does not know MUST be a problem, with a
  suggestion where one is close. A theme's subscriptions to other events, a duplicate, a subscription without a handler in the module, and a handler
  without a subscription MUST be problems.
- **FR-006**: Subscriptions MUST be registered only when a server starts, for extensions that were loaded (feature 21), and MUST NOT
  change while it runs.
- **FR-007**: Subscribing to request, content, or response events MUST need the capability `observe-requests`, requested in the
  manifest as required or optional and granted in the site's policy, under the rules of feature 21. A plugin that subscribes to them
  without requesting it MUST be refused. Without the grant, a required request MUST keep the plugin from loading, and an optional one
  MUST leave those subscriptions unregistered. The events of the sitemap MUST need the capability `guide-crawlers` in the same way (feature 38).
  System events MUST need no grant.
- **FR-008**: The registered subscriptions MUST be part of the fingerprint that says whether two servers give the same answers.

**Phases and order**

- **FR-009**: Each request that passes ingress, except one for the health address, MUST run the phases observe, propose, answer,
  apply, finalize, in that order, exactly once each. In *answer* the theme or an endpoint of a plugin makes the answer, and *answering* is
  dispatched (since 2026-12-22 and 2026-12-24, features 25 and 27, AD-094). *sent* is dispatched in the finalize phase, after the response is written and
  before what belongs to the request is discarded. The apply phase uses what handlers proposed and
  the theme accepts (since 2026-12-22, feature 26, AD-097).
- **FR-010**: The handlers of one event MUST run one after another, in the site's order of plugins, and those that it does not name after
  them in the order of their full names (changed on 2026-12-22 by feature 26, AD-101). The events of one
  request MUST be dispatched in a fixed order: request, then content (when there is one), then *answering*, then *sent*.
- **FR-011**: Each phase MUST allow a fixed, documented set of host calls. A call outside it MUST be refused, logged, and counted,
  MUST tell the handler why, and MUST have no other effect. It MUST NOT count as a failure.
- **FR-012**: No host call MUST start a dispatch inside another. A handler MUST NOT be able to cause an event of the host, of its own request
  or any other. Events of plugins that it emits MUST be sent only after the current dispatch has ended (changed on 2026-12-23 by feature
  81, AD-102).
- **FR-013**: Everything belonging to a request MUST be discarded in its finalize phase. Nothing MUST pass from one request to the next.

**Budgets**

- **FR-014**: Every handler MUST run under the limits of feature 21. In addition, the handlers of one request together MUST have a budget
  of counted work that an ordinary machine does in about 20 milliseconds, and in any case at most 50 milliseconds of processor time
  (feature 21, FR-007). Each handler's share MUST be the request's budget divided by the number of handlers it has, and at most the
  limit of one invocation, so a handler that uses up its share MUST NOT take anything from those after it.
- **FR-014a**: When the handlers of one request together take longer than 50 milliseconds by the clock, without any of them using more
  than its share, they MUST go on, and the delay MUST be counted and reported in the log as a warning, at most once a minute.
- **FR-014b**: The plugins that a request calls, its endpoint included, MUST together take at most 1 second by the clock, the time in
  which they wait for a service aside. What is not done by then MUST be stopped, logged as a warning, and MUST NOT count towards
  quarantine.
- **FR-015**: Handlers of *sent* MUST have a budget of their own, of the same size, so that they never take from the handlers the
  visitor waits for, and the visitor MUST NOT wait for them.
- **FR-016**: A handler that fails MUST end only its own invocation, and MUST count towards its extension's quarantine (feature 21). One
  that the clock stopped (FR-014b) has not failed.
  The other handlers and the request MUST go on.
- **FR-017**: A handler that is skipped, because its extension is in quarantine or no memory was free, MUST be logged and counted,
  and MUST NOT count as a failure.
- **FR-018**: Handlers of system events MUST run outside any request, each within the limit of one invocation. Those of *stopping*
  MUST finish within the time that requests get to finish.

**Reports and documentation**

- **FR-019**: `whisper extension validate` and `install` MUST list the events a plugin subscribes to and what each shows the
  extension, and with a site whether `observe-requests` is granted, with the lines that would grant it. `whisper serve` MUST report the subscriptions it registered, for each extension.
- **FR-020**: Dispatches MUST be traced, and counted by event and outcome, with their duration. Event data MUST NOT be in logs or
  metrics.
- **FR-021**: The documentation MUST describe every event, its data and limits, the phases and the host calls each allows, and the
  order, with an example of a handler that tests build and run. The host interface's version MUST rise.

### Key Entities

- **Event**: a typed message with its family, its name, and its data, which is a copy and is limited in size.
- **Subscription**: an extension's wish to receive one event, from its manifest; registered at startup.
- **Handler**: the function of an extension's module that the host invokes for its subscribed events.
- **Dispatch**: the delivery of one event to its subscribed handlers, in order, under the request's budget.
- **Phase**: one of observe, propose, answer, apply, finalize, with the host calls it allows.
- **Request budget**: the counted work that all handlers of one request may take together, and each one's share.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site whose extensions subscribe to nothing answers requests as fast as before this feature: its 95th percentile is
  within 2 % of the previous version's.
- **SC-002**: With 20 plugins whose request handlers do nothing, 95 % of requests take at most 2 milliseconds longer than without them.
- **SC-003**: With 20 plugins whose request handlers use every bit of work they may, no request spends more than 50 milliseconds of
  processor time, or waits more than 1 second by the clock, for
  handlers, and the server answers every request.
- **SC-004**: The same 1,000 requests sent twice to the same commit, on macOS and on Linux, invoke the same handlers in the same order
  with the same data, except the time that *sent* reports.
- **SC-005**: Of a million random requests, none passes a cookie, credential, or visitor address to an extension.
- **SC-006**: Every call out of phase, and every attempt to cause a dispatch inside another, in a test suite of hostile handlers, is refused
  and has no other effect.
- **SC-007**: A developer builds, installs, and sees running the example handler of the documentation in under 15 minutes.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: extensions take part only through typed events, receive copies limited in size and free of personal
  data and credentials, and cannot call each other or start dispatches (IX.5). Performance follows: handlers of a request share one
  fixed budget (SC-002, SC-003).
- **Platforms**: the server on macOS, Windows, and Linux. The rules of events and phases are pure logic, so admin clients can use them
  for previews later (XVIII).
- **Core or extension**: core. The bus decides what extensions may do, so it cannot be one.
- **Offline behavior**: everything works without a network.
- **Extensions, agents, and models**: plugins handle events and can write log lines; what they may propose comes with 26. No model is
  reachable, and no handler runs outside its budget (VI).
- **Determinism (XI)**: order and phases are fixed (XI.4). Which handlers run for a request, and with what data, depends only on the
  commit, the request, and the state of quarantine, which is reported.
- **Quality targets affected**: request latency, determinism, extension isolation, optional features, extension API, and arc42
  scenarios S-01 and P-02.

## WordPress Parity

This feature replaces WordPress actions. Its filters are replaced by response proposals (26), which build on it.

| WordPress | WhisperCMS |
| --- | --- |
| `plugins_loaded`, `init`, `wp_loaded` | `whispercms_start` (21) and *started* (here) |
| `parse_request`, `wp`, `template_redirect`, watching a request | The request event (here); changing where it goes is a response proposal (26) |
| `the_post`, `loop_start` | The content event (here) |
| `send_headers`, `status_header`, `wp_headers` | *answering* (here); changing them is a response proposal (26) |
| `shutdown` at the end of each request | *sent* (here), after the visitor has the response |
| `wp_head`, `wp_footer`, `wp_enqueue_scripts` | Transforms (26) and theme assets (25) |
| `the_content`, `the_title`, `body_class`, and other output filters | Response proposals and transforms (26), content components (36) |
| `template_include` | Themes own routes and templates (25) |
| `rest_api_init`, `admin_post_*` | Plugin endpoints (27) |
| `save_post`, `transition_post_status`, `publish_post` | Live content updates (39, 40) and change proposals (58) |
| `comment_post` | Comments (62) |
| WP-Cron events | Scheduled system events (66) |
| `admin_init`, `admin_menu` | Admin pages in the admin client (53) |
| Hook priorities | An order of plugins chosen by the administrator (26); without one, the order of the extensions' full names |
| Hooks that plugins define for each other (`do_action` in a plugin) | Plugin events (81, after 26): declared in the manifest, emitted as commands, dispatched after the current dispatch, never inside it |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| `remove_action` on another plugin's handler | One extension cannot change another (IX.5); the administrator removes it or withdraws its grant. |
| Handlers that change live objects (`pre_get_posts`, references) | Handlers get copies and return proposals (IX.5, V.2). |
| Unlimited time | Every handler has a budget (IX.2). |
| `$_COOKIE`, credentials, and the visitor's address | Not passed (IX.3); visitor identity is outside core scope. Rate limits and blocking are done by ingress (19). A capability for the visitor's address can come later if a use needs it. |
| Output written in `shutdown` | Plugins never write responses; themes decide (IX.6). |

## Assumptions

- *Commands*, which extensions send to the host, come with the features that need them: response proposals (26) and change
  proposals (58). This feature only delivers events. Events that plugins define for each other come with plugin events (81), as commands.
- The visitor's address is not passed to extensions, on purpose. If a use needs it, it can become a capability of its own later.
- Events that come from time come with scheduled system events (66), and events about content that changes while a server runs come
  with live updates (39, 40).
- Only plugins subscribe to events, except those of the sitemap, which a theme can have too (changed on 2026-12-27 by feature 38, AD-155).
  Themes handle routes (25), which is a separate mechanism.
- The administrator can choose the order of handlers (since 2026-12-22, feature 26, AD-101). Without that, it is the order of the
  extensions' full names.
- The list of request headers passed to extensions is documented and fixed for a version of the host interface. Anything more, such as
  a visitor's preferred languages beyond the fixed list, can become a capability later.
- The bounds of FR-014 leave room within the constitution's 50 ms at the 95th percentile, because handlers that do nothing take
  microseconds (feature 21).
