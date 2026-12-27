# Feature Specification: Plugin Endpoints

**Feature Branch**: `027-plugin-endpoints`

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: "Feature 27. Plugin endpoints — Let plugins declare endpoint routes of their own in their manifest, such as webhooks, payment callbacks, and media URLs, outside the active theme's page routes. Endpoints are registered at startup, validated by ingress, dispatched through the event bus to the plugin's sandbox, and answer within a budget. Persisting what they receive becomes possible with change proposals (58). *(V, IX)*"

**Terms**: *Event*, *handler*, *dispatch*, *phase*, and *request budget* are those of feature 22; *plugin event* is that of feature 81. An *endpoint* is an address, with a method, that a plugin answers instead of the theme. A *caller* is whoever asks at that address: a service's server, a program, or a visitor's browser. A *webhook* is a message that another service sends to the site when something happened there. A *proof* is what a caller adds to a request to show who sent it: a signature or a token.

## Clarifications

### Session 2026-12-23

- Q: Who checks that a message is from the service that it claims to be from? → A: WhisperCMS, in this feature. The plugin declares the kind of proof, the administrator stores the secret on the server, and what fails the check never reaches the plugin.
- Q: Which addresses do endpoints get? → A: One fixed place for each plugin, below `/_whisper/plugins/` and the plugin's full name. Addresses that the administrator chooses can be added later.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Another service tells the site that something happened (Priority: P1)

The author of a payment plugin wants the payment provider to tell the site when an order was paid. The plugin declares an endpoint, `payment`, for `POST`. The administrator installs the plugin, grants what it asks for, and enters the endpoint's address at the provider.

**Why this priority**: This is the feature. Without it, no service can reach a plugin.

**Independent Test**: Install a plugin with one endpoint and grant it. Send a message to its address: the plugin gets exactly the message's bytes, and the sender gets the status and the text that the plugin chose.

**Acceptance Scenarios**:

1. **Given** a plugin with a granted endpoint for `POST`, **When** a service sends a message there, **Then** the plugin's handler runs once with the message's bytes, its type, the query, and the headers that the endpoint declares, and the service gets the handler's answer.
2. **Given** the same address, **When** it is asked with a method that no endpoint there has, **Then** the answer is 405 and lists the methods that it has.
3. **Given** an address below a plugin's own that no endpoint has, **When** it is asked, **Then** the answer is 404, and no code of any plugin or theme runs.
4. **Given** an endpoint with a part that varies, such as `orders/{number}`, **When** `orders/17` is asked, **Then** the handler gets `17` as the number.
5. **Given** a message larger than the endpoint permits, **When** it is sent, **Then** it is refused as too large, and no handler runs.

---

### User Story 2 - Only the real sender is believed (Priority: P1)

Anybody can send a message to a public address. An administrator needs to know that "order 17 was paid" came from the payment provider, and not from the customer.

**Why this priority**: Services show who they are by a secret that they share with the site. Plugins must never hold secrets (IX.4), so without an answer to this no webhook can be trusted.

**Independent Test**: Declare an endpoint that needs a signature, and store the secret on the server. Send a message with a right signature, a wrong one, an old one, and none. Only the first reaches the plugin.

**Acceptance Scenarios**:

1. **Given** an endpoint that needs a signature, and its secret on the server, **When** a message comes with a right one, **Then** the handler runs, and is given neither the secret nor the proof.
2. **Given** the same endpoint, **When** the signature is missing, wrong, or made for another message, **Then** the answer is a plain 401 that is the same in each case, no handler runs, and the log and the metrics have the reason.
3. **Given** a kind of signature that includes the time, **When** a right message is sent again more than 5 minutes later, **Then** it is refused in the same way.
4. **Given** an endpoint that needs a token, **When** it is called without the right one, **Then** it is refused before the message is read.
5. **Given** an endpoint whose secret is not on the server, **When** the server starts, **Then** it warns, with the command that stores the secret, and the endpoint answers 503 until a start with the secret.
6. **Given** a plugin with an endpoint that needs no proof, **When** it is validated or installed, **Then** the report says that anybody can send messages to it.

---

### User Story 3 - An endpoint cannot harm the site (Priority: P1)

An administrator needs the site to stay fast and safe, whatever an endpoint does and whoever calls it.

**Why this priority**: An endpoint is untrusted code that anybody on the internet can start, as often as they like.

**Independent Test**: Install plugins whose endpoints never end, crash, use too much memory, and answer with forbidden headers and markup. Call them all at once while visitors read pages. Every page is answered as fast as the targets say.

**Acceptance Scenarios**:

1. **Given** an endpoint whose handler never ends or crashes, **When** it is called, **Then** the caller gets a plain error, the log names the plugin, the endpoint, and the reason, and it counts towards the plugin's quarantine.
2. **Given** a plugin in quarantine, or no free place to run its handler in time, **When** its endpoint is called, **Then** the answer is 503, says when to try again, and does not count as a failure.
3. **Given** callers that send their messages as slowly as they may, **When** visitors ask for pages, **Then** these are answered as before, as no handler and no place waits for a message that has not arrived.
4. **Given** an endpoint that answers with a page of HTML or a script, **When** it does, **Then** the answer is refused as the plugin's failure.
5. **Given** an endpoint that answers with a file that a browser could run in another way, **When** a visitor opens its address, **Then** nothing in it can run or act as a part of the site.

---

### User Story 4 - The administrator knows and decides which addresses are open (Priority: P1)

An administrator wants to see which addresses a plugin opens to the internet before it does, and to be able to say no.

**Why this priority**: In WordPress, plugins open addresses without telling anyone, and many attacks begin there.

**Independent Test**: Validate and install a plugin with endpoints, with and without the grant. The report lists every address with its method, what it is for, and the proof it needs. Without the grant, none of them answers.

**Acceptance Scenarios**:

1. **Given** a plugin with endpoints, **When** it is validated or installed, **Then** the report lists each address in full, with its methods, its description, the headers that it sees, its largest message, the proof that it needs, and whether the site lets it answer, with the lines that would.
2. **Given** a plugin whose endpoints are not granted, **When** a server starts, **Then** none is registered, and their addresses answer 404 as if they did not exist.
3. **Given** a site without endpoints, **When** requests arrive, **Then** they are answered as fast as before, and every method but `GET` and `HEAD` is refused.
4. **Given** any set of plugins, **When** a site is validated, **Then** no endpoint can have the address of content, of a theme's route, of a redirect, of media, or of another plugin's endpoint.

---

### User Story 5 - Visitors and programs read from an endpoint (Priority: P2)

A plugin offers a calendar file that phones subscribe to, a picture that it draws, and an address to which the payment provider sends customers back. That last one checks the query and sends the visitor on to a page of the site.

**Why this priority**: These are the other uses that the roadmap names. They need only a little more than webhooks do.

**Independent Test**: Install a plugin with an endpoint for each of the three, and open them with a browser.

**Acceptance Scenarios**:

1. **Given** an endpoint for `GET`, **When** it is asked with `GET` or `HEAD`, **Then** the answer has a type from a documented list, and for `HEAD` no content.
2. **Given** an answer that the caller already has, **When** it is asked for again with its tag, **Then** the answer is 304.
3. **Given** an endpoint that answers with a redirect, **When** it leads to an address of the site, **Then** the visitor is sent there; one that leads elsewhere is refused as the plugin's failure.
4. **Given** an endpoint that does not say how long its answer may be kept, **When** it is asked, **Then** the answer tells caches not to keep it.
5. **Given** another website that the site's CORS rules permit, **When** a page there reads an endpoint, **Then** the rules hold as for every other address.

---

### User Story 6 - An endpoint tells other plugins (Priority: P2)

The shop's endpoint learns that an order was paid, and emits *order paid*. A plugin for statistics subscribes to it.

**Why this priority**: Until change proposals exist (58), telling others is the most useful thing that an endpoint can do with a message.

**Independent Test**: Install both plugins and call the endpoint. The caller gets its answer, and the subscriber's handler runs once with the values.

**Acceptance Scenarios**:

1. **Given** an endpoint's handler that emits a plugin event, **When** it ends, **Then** the event is sent by every rule of feature 81, and only to plugins that are granted `observe-requests`.
2. **Given** a handler that fails after it emitted, **When** it ends, **Then** nothing that it emitted is sent.
3. **Given** a plugin that is granted `observe-requests`, **When** another plugin's endpoint is called, **Then** it learns that the address was asked for, and never the query or the message.
4. **Given** a handler of an endpoint, or a subscriber of an event that it emitted, **When** it makes a proposal for the answer, **Then** it is refused as out of phase.

---

### User Story 7 - Write and test an endpoint with the SDK (Priority: P2)

A developer writes an endpoint in Rust or AssemblyScript, and tests it without the service that will call it.

**Why this priority**: Without this, the only way to test a webhook is to put it on the internet.

**Independent Test**: Follow the documentation to write a webhook in each language, test it by its test files, and call it on a local site.

**Acceptance Scenarios**:

1. **Given** the SDK in either language, **When** a developer declares an endpoint, **Then** the build writes it and its capability into the manifest.
2. **Given** a test file that calls an endpoint, **When** it runs, **Then** the handler gets what a server would give it, and the test compares status, headers, content, and emitted events.
3. **Given** a test file that sends what a server would refuse, a wrong signature included, **When** it runs, **Then** it is refused with the same answer, and the handler does not run.

---

### Edge Cases

- **A theme that declares endpoints**: refused when validated. Themes have page routes.
- **Two endpoints of one plugin that match the same address**: a problem when validated, unless their methods differ.
- **An address with encoded slashes, dots, or characters that no text has**: treated as for every other address; the handler never gets `..` or a slash in a varying part.
- **A message without content, or of a type that nobody expects**: reaches the handler, which decides. Its bytes are never changed or interpreted.
- **A message that states no length, or a wrong one**: read up to the limit, and refused when it is larger or ends too early.
- **A caller that waits to be told to send its message** (`Expect: 100-continue`): is told so only when the address, the method, and the stated length are acceptable.
- **A caller that leaves before the answer**: the handler ends as it would, and its emitted events are sent.
- **A message sent twice**: runs the handler twice. Nothing is stored yet, so WhisperCMS cannot know; the documentation says so.
- **A plugin that wants the secret of another plugin, or of the server**: impossible. A secret's name is made from the plugin's own name, and no plugin is ever given a secret.
- **A header with several signatures**, as services send while they change their secret: one right signature is enough.
- **A server whose clock is wrong**: refuses signatures with a time. The reason in the log says that the time did not fit.
- **An endpoint asked while the server stops**: answered if it was accepted before, as every other request.
- **An endpoint that calls the site's own endpoint**: possible only if the site grants calls to its own public address, like any other host. The call passes ingress like everybody's (changed on 2026-12-24 by feature 28, AD-109).
- **A plugin that is removed**: its addresses answer 404 from the next start.
- **A form on another website that sends to an endpoint**: reaches it, as any caller does. There is no cookie or session that it could misuse.

## Requirements *(mandatory)*

### Functional Requirements

**Declaring**

- **FR-001**: A plugin's manifest MAY declare endpoints. Each MUST have a path of literal segments and named segments that match any one segment, and one method, and MAY have a description, the names of the headers it sees, the size of its largest message, and the proof that it needs.
- **FR-002**: The methods MUST be `GET`, which also answers `HEAD`, and `POST`. Adding methods later MUST NOT change what plugins made for this feature do.
- **FR-003**: A plugin MUST declare at most 50 endpoints. An invalid path, method, header name, or size, two endpoints that could match the same address with the same method, an endpoint without a handler, and a handler without an endpoint MUST be problems at their place. Themes MUST NOT declare endpoints.
- **FR-004**: The address of every endpoint MUST be `/_whisper/plugins/<publisher>/<name>/` followed by its path, at the place where the server's other addresses are. No content, redirect, route of a theme, or other plugin MUST be able to have an address there.
- **FR-005**: Endpoints MUST be registered only when a server starts, for plugins that were loaded, MUST NOT change while it runs, and MUST be part of the fingerprint that says whether two servers give the same answers.

**Rights**

- **FR-006**: Answering at endpoints MUST need a new capability, requested in the manifest and granted in the site's policy, under the rules of feature 21. Where it is shown, it MUST say that anybody on the internet can then send messages to the plugin.
- **FR-007**: Without the grant, no endpoint of the plugin MUST be registered, and its addresses MUST answer like any address of the server's own that does not exist: with a plain 404 of the server's own, for every method, of which no plugin and no theme learns.

**Receiving**

- **FR-008**: Every request to an endpoint MUST pass every check and limit of ingress (feature 19). Methods other than `GET` and `HEAD` MUST be permitted only at the addresses of registered endpoints that have them. Outside the server's own addresses, they MUST be refused as before.
- **FR-009**: A message MUST be limited to what its endpoint declares, at most 1 MiB, and to 64 KiB when it declares nothing. A larger one MUST be refused, never cut, as soon as it is known to be larger.
- **FR-010**: A message MUST have arrived in full before a handler starts, and MUST NOT take a place to run while it arrives. It MUST arrive within a fixed, documented time. All messages held at one time MUST stay within a fixed limit of memory, and one caller's within a part of it. A message that takes too long MUST be answered with 408, and one for which there is no room at once with 503 and when to try again.
- **FR-011**: A handler MUST be given: the method, the path, the values of the named segments, the query, the headers that its endpoint declares, the message's bytes as they were sent, and the moment of the request.
- **FR-012**: A handler MUST NOT be given the caller's address, cookies, credentials (`Authorization` and the like), or what proxies say of the caller, and a manifest that declares such a header MUST be a problem that names it.

**Answering**

- **FR-013**: An answer MUST be a status with content and its type, a status alone, or a redirect to an address of the site. The statuses, types, and headers MUST be from fixed, documented lists. The types MUST have JSON, plain text, calendars, feeds, and common pictures, and MUST NOT have HTML, scripts, or style sheets. `Set-Cookie` MUST NOT be on the list of headers.
- **FR-014**: Every answer MUST have headers that a plugin cannot change and that keep browsers from guessing another type, running anything in it, or showing it as a part of the site. Unless the plugin says otherwise, caches MUST NOT keep it. The answer of an endpoint that needs a proof MUST never be kept by a cache, whatever the plugin says.
- **FR-015**: Content MUST be limited to 1 MiB. An answer that is larger, or not permitted, MUST be the plugin's failure. Nothing of an answer MUST be sent before the whole of it is known to be good.

**Who sent it**

- **FR-016**: An endpoint MAY declare that it needs a proof: a *signature* of the message, made with a shared secret by a method without known weakness, or a *token* in a header. The forms MUST cover what GitHub, Stripe, Shopify, Slack, and GitLab send, and the *Standard Webhooks* convention, and MUST be documented. A signature MUST be possible only for `POST`.
- **FR-030**: WhisperCMS MUST check the proof before the handler runs: a token before the message is read, and a signature over the message's bytes as they were sent. The check MUST NOT tell by its duration how much of a proof was right.
- **FR-031**: A call without a right proof MUST be refused with a plain 401 that does not say why, MUST be logged and counted with its reason, and MUST NOT count as a failure of the plugin. A form that includes the time MUST be refused when it is more than 5 minutes from the server's.
- **FR-032**: The secret MUST be in the server's secrets store, for each environment of its own, under a name that is made from the plugin's full name and a name that the endpoint declares. A plugin MUST NOT be able to name any other secret. The server MUST take it at its start.
- **FR-033**: No plugin MUST ever be given a secret or a proof (IX.4), and neither MUST be in a log, metric, trace, report, or error.
- **FR-034**: When the secret is missing, the server MUST start and warn with the command that stores it, and the endpoint MUST answer a plain 503. An endpoint MUST NOT run without the proof that it declares.

**Running**

- **FR-017**: A handler MUST be run by the event bus, in the sandbox, under the limits of one invocation (feature 21), and for its own plugin only. Its budget MUST be apart from that of the handlers of events.
- **FR-018**: A handler that fails MUST end only its own invocation, count towards its plugin's quarantine, and give the caller a plain 500. When the plugin is in quarantine, or no place is free in time, the caller MUST get a plain 503 that says when to try again, which MUST NOT count as a failure. Neither MUST tell the caller anything of the plugin.
- **FR-019**: Endpoints MUST NOT take the places that the theme's pages and the handlers of events need to the point that these wait longer than without them, whatever callers do.
- **FR-020**: A request to an endpoint MUST have the events `request.received`, `response.answering`, and `response.sent`, in this order, with the endpoint's handler between the first two. A request that is refused before it reaches the event bus has none of them. What these events carry of it MUST NOT have the query. Proposals for it MUST NOT be applied (feature 26).
- **FR-021**: An endpoint's handler MUST be able to write to the log and to emit plugin events, with the grants that these need. Emitted events MUST follow every rule of feature 81 and be sent before `response.answering`. With the grants that these need, it MAY also call services and wait for them (feature 28, AD-109), read its settings (feature 29, AD-116), and read published content (feature 38, AD-157) (changed on 2026-12-27). Every other call, proposals included, MUST be refused as out of phase.
- **FR-022**: Endpoints MUST NOT be able to change anything that persists (V.2), or reach the network, the file system, another plugin, or an earlier request. The only way out is a service that the site grants, which WhisperCMS calls for them, and which may be a model (changed on 2026-12-24 by feature 28, AD-112).

**SDK, reports, and documentation**

- **FR-023**: The SDK MUST offer declaring and answering endpoints, with types, in Rust and AssemblyScript alike, and the build MUST write them and the capability into the manifest. In Rust they are declared in the code, and in AssemblyScript in `package.json`, as plugin events are.
- **FR-024**: `whisper extension test` MUST let test files call an endpoint and expect its answer, what it emits, and what is refused. Test files MUST be able to give a secret made for the test, and have a message signed with it. It MUST decide as a server does.
- **FR-025**: `whisper extension validate`, `install`, and `whisper serve` MUST list the endpoints of each plugin, with their full addresses, methods, and descriptions, and the proof that each needs with the name of its secret, or that anybody can send messages to it.
- **FR-026**: Calls MUST be counted by outcome, timed, and traced with the plugin and the endpoint as it is declared. No log, metric, or trace of WhisperCMS MUST have the query, a varying part of the path, a header's value, or a message.
- **FR-027**: The documentation MUST describe declaring, addresses, limits, lists, answers, every form of proof with the services that use it, storing and changing a secret, and every problem, with a webhook and an address for reading as examples that tests run. It MUST say that anybody can call an endpoint, that a message can come twice, and that nothing can be stored yet.
- **FR-028**: Plugins made before this feature MUST go on working without being built again.
- **FR-029**: The project's `README.md` MUST say what exists today. It says that there is no code yet, and does not list all parts of the project.

### Key Entities

- **Endpoint**: a method and a path that a plugin declares, with its description, the headers it sees, and its largest message.
- **Endpoint request**: what a handler is given of one call.
- **Message**: the content that a caller sends, kept only until its request ends.
- **Proof**: the kind and form that an endpoint needs, and the name of its secret.
- **Endpoint answer**: a status with content, a status alone, or a redirect on the site.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site without endpoints answers as fast as before this feature: its 95th percentile is within 2 % of the previous version's.
- **SC-002**: With 50 callers at a time that send messages of 10 KB to an endpoint that reads them and answers, 95 % of the answers take less than 50 milliseconds on the reference machine.
- **SC-003**: While endpoints never end, crash, or are sent messages as slowly as possible by 100 callers, 95 % of the answers to visitors who read pages take less than 50 milliseconds, and none fails.
- **SC-004**: Of a million random answers of a hostile endpoint, none reaches a caller with a status, type, or header that is not on the documented lists, and none ends the server.
- **SC-005**: Of every message sent to an endpoint in the tests, from nothing to the largest permitted, the handler gets the same bytes, on macOS, Windows, and Linux.
- **SC-006**: In every combination of plugins, grants, content, and theme routes of the test sites, each address has at most one that answers it, and it is the documented one.
- **SC-007**: Without the grant, everything that a caller can see is the same as when the plugin is not installed.
- **SC-008**: A developer goes from nothing to a webhook that answers on a local site in under 15 minutes, by the documentation alone.
- **SC-009**: Every status, type, header, and limit is in both SDKs, checked by the project's tests; the same endpoint in both languages gives the same answers.

- **SC-010**: Of a million calls with random or altered proofs, none reaches a handler, and the complete examples that the named services publish for their signatures are all judged right. For a service that publishes none, messages that an independent program signed by that service's documentation are.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: endpoints are untrusted code that anybody can call. They run only in the sandbox, only when the site grants it, on whole and limited messages, and answer only with what cannot act as a part of the site (IX.2, IX.3, IX.5). Secrets stay in the server, which checks who sent a message (IX.4). Performance follows: they have a budget and places apart from those of pages (SC-001 to SC-003). DX: services can reach plugins, and endpoints can be tested without them.
- **Platforms**: the server on macOS, Windows, and Linux; writing plugins on the same.
- **Core or extension**: core gives addresses, checks, and limits. What an endpoint does is always a plugin's.
- **Offline behavior**: writing and testing endpoints need no network.
- **Extensions, agents, and models**: endpoints submit no change proposals yet; these come with 58 and 61. An endpoint has no other way to write (V.2). It is not an API for administration: nobody can sign in, and it changes nothing (XII.1). No model is needed or can be reached (VI).
- **Presentation (IX.6)**: endpoints are outside the theme's page routes and cannot answer with HTML, so pages stay the theme's.
- **Determinism (XI)**: endpoints are fixed at the start, and which one answers does not depend on order.
- **Quality targets affected**: request latency, extension isolation, determinism, optional features, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `register_rest_route()` | An endpoint in the manifest (here) |
| `rest_api_init`, `admin_post_nopriv_*` | Registered at the start (here) |
| `wp_ajax_nopriv_*` | An endpoint that a script of a page reads (here) |
| `permission_callback`, a plugin's own check of a signature | Proofs that WhisperCMS checks (here) |
| Webhook secrets in the options table | The secrets store (06) |
| `woocommerce_api_*` | An endpoint of the shop's plugin (here) |
| `WP_REST_Response` | An endpoint's answer (here) |
| Endpoints that save what they receive | Change proposals (58), visitor submissions (61) |
| The REST API's content routes | Headless read API (74) |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| Endpoints for signed-in users | There is no remote administration (XII.1). |
| Endpoints that print HTML | Pages are the theme's (IX.6), and a plugin's markup could act as the site. |
| Endpoints that nobody knows of | Each is in the manifest and in every report. |
| Endpoints that send visitors to other sites | They are how attackers make links look trustworthy. |

## Assumptions

- `GET` and `POST` cover webhooks, callbacks, and addresses for reading. Other methods are for changing things, which nothing can do before change proposals (58).
- Plugins cannot read the site's published content yet: `read-content` is for themes. Endpoints that serve content come with the features that need them (31, 74). *Since feature 38 they can, also at endpoints, if the site grants `read-content`.*
- "Media URLs" are pictures that an endpoint makes, and redirects to the site's media. Delivering stored files comes with media providers (37), which also decides about parts of files and content above 1 MiB.
- Without a network (28), an endpoint cannot ask a service back, for example whether a payment is real.
- Settings of a plugin (29), such as which currency a shop uses, are not available to endpoints yet.
- CORS rules go on covering reading only. A page of another website can send a simple `POST`, as any caller can, and cannot read the answer.
- Services that sign with a private key and publish the public one, such as PayPal and Discord, share no secret. A plugin can check these itself, within its budget; a form of proof for them can be added later.
- When a secret is changed, the server must start again, as for all configuration until feature 40. Services send failed messages again, so none is lost.
- Limits for single endpoints, beyond the site's limit for each caller, come with visitor submissions (61).
- The correction of `README.md` was asked for by the user and is made with this feature, as the user wished.
