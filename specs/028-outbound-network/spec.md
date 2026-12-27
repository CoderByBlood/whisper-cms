# Feature Specification: Outbound Network Capability

**Feature Branch**: `028-outbound-network`

**Created**: 2026-12-24

**Status**: Approved

**Input**: User description: "Feature 28. Outbound network capability — Provide a capability-gated network service that extensions can be granted for calling external services (media services, email providers, spam checks, embed providers). Calls are restricted to the hosts in the grant, time-bounded, circuit-broken, and traced. They run outside the request path by default; request-path use needs an explicit grant and a strict time budget. The service never reaches a model. *(VI, IX, XIII)*"

**Terms**: *Handler*, *phase*, *invocation*, and *quarantine* are those of features 21 and 22; *endpoint*, *caller*, and *secret* are those of feature 27; *plugin event* is that of feature 81. A *service* is a program on another server, such as an email provider. A *call* is one request to a service and what comes of it. A *background call* is one that a handler hands over and does not wait for. A *waiting call* is one that a handler waits for. A *host* is the name of a service's server, with its port. An *internal address* is one that only the server itself or its own network can reach.

## Clarifications

### Session 2026-12-24

- Q: May only the handlers of endpoints wait for a service, or also handlers that take part in answering visitors' pages? → A: Only the handlers of endpoints, for at most 3 seconds for each request. Pages never wait.
- Q: How far should WhisperCMS go to keep plugins from calling a model provider directly? → A: Not at all. The rule that models are reached only through the model gateway does not apply to plugins. When a plugin explicitly requests an external service and the site grants it, the grant is honored, also when the service is an AI model. This replaces "The service never reaches a model" in the description, and needs the amendment below.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A plugin uses another service (Priority: P1)

The author of a shop plugin wants a confirmation email to be sent when an order is paid. The plugin's handler hands a call to the email provider over to WhisperCMS, and ends. WhisperCMS makes the call, and then tells the plugin what the provider answered.

**Why this priority**: This is the feature. Email, media services, spam checks, and embeds all need it.

**Independent Test**: Install a plugin that hands over a call when its endpoint is asked, and grant it the host of a test service. The service gets the message exactly once, and the plugin's second handler gets the service's status, headers, and content.

**Acceptance Scenarios**:

1. **Given** a plugin that is granted a service's host, **When** a handler hands over a call to it, **Then** the handler goes on at once, and the service gets the method, the path, the query, the headers, and the message that the handler gave.
2. **Given** a call that was answered, **When** the answer has arrived in full, **Then** the plugin's handler for answers runs once, with the answer and the note that the plugin gave with the call.
3. **Given** a call that failed, **When** it is given up, **Then** the same handler runs once, and is told the kind of the failure.
4. **Given** a visitor who asks for a page, **When** plugins hand over calls because of it, **Then** the page is sent without waiting for any of them.

---

### User Story 2 - The administrator decides where data may go (Priority: P1)

An administrator wants to know which services a plugin talks to before it does, and to permit only those.

**Why this priority**: A plugin with a network can send away what it learns. In WordPress every plugin can call any address, and nobody is told.

**Independent Test**: Validate and install a plugin that names two hosts, and grant one. Calls to that one are made. Calls to the other, to a third, and to internal addresses are refused, and nothing leaves the server.

**Acceptance Scenarios**:

1. **Given** a plugin that names hosts, **When** it is validated or installed, **Then** the report lists each host with what it is for, the secret that it needs, and whether the site permits it, with the lines that would.
2. **Given** a granted host, **When** a plugin calls any other, **Then** the call is refused, no name is looked up, and the log says which host was refused.
3. **Given** a granted host whose name leads to an internal address, **When** it is called, **Then** the call is refused, unless the grant says that this host is internal.
4. **Given** a service that answers with a redirect, **When** the call ends, **Then** the plugin is given the redirect as the answer, and WhisperCMS does not follow it.
5. **Given** a plugin that may both see visitors' requests and call services, **When** it is validated or installed, **Then** the report says that it can send away what it learns of visitors.

---

### User Story 3 - The plugin never holds the key (Priority: P1)

The email provider demands a key with each call. The administrator stores it on the server, and WhisperCMS adds it to the call. The plugin never sees it.

**Why this priority**: Nearly every service needs a key, and extensions must never be given secrets (IX.4).

**Independent Test**: Declare a host that needs a key, store it, and make a call. The service gets the key. Neither the plugin, nor any log, report, or trace does.

**Acceptance Scenarios**:

1. **Given** a host that is declared with a secret, **When** the plugin calls it, **Then** WhisperCMS adds the secret in the declared form, and only to calls to that host.
2. **Given** a secret that is not on the server, **When** the server starts, **Then** it warns with the command that stores it, and calls to that host fail with a kind of their own, without leaving the server.
3. **Given** a service that sends the secret back in its answer, **When** the answer arrives, **Then** the plugin is not given it, and the call counts as failed.

---

### User Story 4 - A slow or broken service harms nobody (Priority: P1)

The email provider is down for an hour. Visitors must not notice, and the server must not fill up with calls that cannot succeed.

**Why this priority**: Other people's servers fail. Without limits, their failures become the site's.

**Independent Test**: Let services never answer, answer a byte at a time, answer without end, and refuse connections, while plugins call them as often as they can and visitors read pages. Pages are as fast as before, and memory stays within its limit.

**Acceptance Scenarios**:

1. **Given** a service that does not answer, **When** the time of a call is over, **Then** the call is ended and fails.
2. **Given** a service that failed several times in a row, **When** it is called again, **Then** the call fails at once without leaving the server, until a pause is over; then a single call tries whether it works again.
3. **Given** one service that is down, **When** the same plugin or another calls other services, **Then** these calls are made as usual.
4. **Given** a plugin that hands over more calls than it may, **When** it hands over one more, **Then** it is told at once that there is no room, and other plugins still have theirs.
5. **Given** a background call that failed without reaching the service, or that is safe to repeat, **When** it is tried again, **Then** it is tried at most twice more, after fixed pauses.
6. **Given** a server that is told to stop, **When** calls are under way or wait, **Then** they get the time that the server takes to stop, and the log says how many were lost.

---

### User Story 5 - An endpoint asks a service before it answers (Priority: P2)

A payment provider sends a customer back to the shop. The plugin's endpoint must ask the provider whether the payment is real before it says "paid".

**Why this priority**: A few services can only be used this way. It is also the only use that keeps somebody waiting, so it needs a right of its own.

**Independent Test**: Install a plugin whose endpoint waits for a call, with and without the additional grant, and with a service that answers quickly, slowly, and never.

**Acceptance Scenarios**:

1. **Given** a plugin that is granted to wait for a host, **When** its endpoint's handler makes a waiting call, **Then** it gets the answer in the same invocation, and can use it in its own answer.
2. **Given** the grant to call that host but not to wait for it, **When** a handler tries to wait, **Then** it is refused, and a background call still works.
3. **Given** a service that does not answer in time, **When** the budget for waiting is used up, **Then** the handler goes on, is told so, and can still answer the caller, unless the server is so busy that the handler cannot go on in time: then the caller is told to come back.
4. **Given** as many handlers that wait as may at one time, **When** visitors ask for pages and callers for other endpoints, **Then** they are answered as if nobody waited.
5. **Given** a plugin that is granted to wait, **When** a handler of a visitor's page request, of a plugin event, or of an answer tries to wait, **Then** it is refused as out of phase, and logged.

---

### User Story 6 - A grant is honored, whatever the service is (Priority: P2)

A plugin suggests descriptions for pictures and asks an AI provider for them. It names the provider's host, and the administrator decides to grant it. It then works like every other service.

**Why this priority**: The administrator decides which services a site uses. WhisperCMS shows what is asked for, and does not judge the service behind it.

**Independent Test**: Declare and grant the host of a model provider, and make calls to a test service in its place. They are treated as those to every other host. Without the grant, none is made.

**Acceptance Scenarios**:

1. **Given** a plugin that names the host of a model provider, **When** the site grants it, **Then** calls are made under the same rules, limits, and traces as to every other host.
2. **Given** the same plugin without the grant, **When** it calls the host, **Then** the call is refused like every other that is not granted.
3. **Given** any grant of this feature, **When** a plugin uses it, **Then** it has no access to the model gateway, its credentials, or its budgets.
4. **Given** that every service is unavailable, model providers included, **When** visitors ask for pages, **Then** each is served as before.

---

### User Story 7 - Write and test calls with the SDK (Priority: P2)

A developer writes a plugin that calls a service, in Rust or AssemblyScript, and tests it without the service and without a network.

**Why this priority**: Tests that need somebody else's server are slow, cost money, and fail by themselves.

**Independent Test**: Follow the documentation to write a plugin in each language that calls a service, and test success, failure, and refusal by its test files, on a computer without a network.

**Acceptance Scenarios**:

1. **Given** the SDK in either language, **When** a developer declares hosts and a handler for answers, **Then** the build writes the hosts and the capabilities into the manifest.
2. **Given** a test file that says what a service answers, **When** it runs, **Then** the test compares the call that the plugin made, and gives it that answer; nothing leaves the computer.
3. **Given** a test file that makes a call for which it has no answer, **When** it runs, **Then** the test fails and shows the call.

---

### User Story 8 - A server behind a proxy (Priority: P2)

A company lets its servers reach the internet only through a proxy. The administrator names the proxy once. Plugins' calls and the server's automatic certificates then go through it.

**Why this priority**: Many company networks permit nothing else. Without this, no plugin there could use a service, and the server could not get a certificate by itself.

**Independent Test**: Start a server that can reach a test service and a test certificate authority only through a test proxy that asks for a password. The call arrives, the certificate is obtained and renewed, and the proxy has seen the hosts and nothing of what was sent.

**Acceptance Scenarios**:

1. **Given** a proxy in the instance's settings or the usual variables, **When** a plugin calls a granted service, **Then** the call goes through the proxy, encrypted up to the service.
2. **Given** a host that is granted as internal or named as direct, **When** it is called, **Then** the proxy is not asked.
3. **Given** a name that the proxy leads to another server, **When** it is called, **Then** nothing of the call is sent, as that server cannot prove the name.
4. **Given** a proxy that is not there or refuses, **When** a call is made, **Then** it fails with a kind of its own, and is never made around the proxy.
5. **Given** a server with an automatic certificate and a proxy, **When** a certificate is needed or due, **Then** it is obtained through the proxy, unless the authority's host is named as direct.

---

### Edge Cases

- **A theme that asks for the network**: refused when validated. Themes show pages, and pages do not wait for services.
- **A host written with a wildcard, an IP address, or a user name**: a wildcard and a user name are problems when validated. An IP address is permitted only for an internal host.
- **A name that leads to a public address when it is checked and to an internal one when it is called**: the address that is checked is the one that is called.
- **A name with several addresses, of which one is internal**: the internal one is never used.
- **A service whose certificate is wrong or out of date**: the call fails. There is no setting that ignores it.
- **An answer that is larger than permitted, or never ends**: the call fails; an answer is never cut.
- **An answer that is not UTF-8**: given to the plugin as bytes.
- **An answer that arrives after the plugin went into quarantine**: dropped, and counted.
- **A handler that fails after it handed over a call**: the call is not made, as with everything else that a failed handler did.
- **A handler for answers that hands over another call**: permitted, up to a fixed number after each other, so that plugins cannot call for ever.
- **A plugin that calls the site itself**: the site's own public address is a host like any other, and needs a grant. Its calls pass ingress like everybody's.
- **A server that crashes with calls waiting**: they are lost. The documentation says so.
- **A site that is served by several servers, or two instances during a change**: each makes the calls that its own handlers hand over.
- **A server without a network**: starts and serves as usual; calls fail.

## Requirements *(mandatory)*

### Functional Requirements

**Declaring and granting**

- **FR-001**: A plugin's manifest MAY declare the hosts that it calls. Each MUST have a name, and MAY have a port, a description, the secret that it needs, and whether the plugin wants to wait for it. Themes MUST NOT declare hosts.
- **FR-002**: A plugin MUST declare at most 20 hosts. An invalid host, a wildcard, a host that is there twice, and calls without a handler for their answers MUST be problems at their place.
- **FR-003**: Calling services MUST need a new capability, and waiting for them a second one, both under the rules of feature 21. The grant in the site's policy MUST name the hosts, and MUST be the only thing that decides which can be called: a host that is declared and not granted MUST NOT be called.
- **FR-004**: The grant MUST say so for each host that is internal. Without that, a call MUST NOT reach an address of the server itself, of a private network, or of any other range that is not public, whatever the host's name leads to at that moment. Through a proxy, which looks the name up itself, nothing of a call MUST be sent before the service has proved the granted name.
- **FR-005**: Where the capabilities are shown, they MUST say that the plugin can send what it knows to these hosts. When the plugin may also learn of visitors' requests or messages, the report MUST say this too.

**Calling**

- **FR-006**: A handler MUST be able to hand over a background call in every phase that permits emitting plugin events, except while `response.answering` is handled, when the answer is ready; also when it handles a plugin event, and in the handler for answers. It MUST be told at once whether the call was taken, or why not. A call MUST be made only after its handler came to its end.
- **FR-007**: A call MUST have a method of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, or `DELETE`, a path with a query, headers, a message of at most 1 MiB, and a note of at most 4 KiB for the plugin itself, which is not sent.
- **FR-008**: Calls MUST be encrypted, and the service's certificate MUST be checked. Only an internal host MAY be called without encryption, and only if its grant says so.
- **FR-009**: Headers that steer the connection, name the host, or could pass for WhisperCMS MUST NOT be set by plugins; the list MUST be documented. Every call MUST name WhisperCMS and the plugin as its sender, and MUST NOT tell anything of a visitor that the plugin did not put there.
- **FR-010**: Redirects MUST NOT be followed. Cookies MUST NOT be kept between calls.

**Answers**

- **FR-011**: When a background call ends, the plugin's handler for answers MUST run once in the background, with the limits of one invocation. It MUST be given the note, and either the status, the headers, and the content as bytes, or the kind of failure. The kinds MUST be a fixed, documented list.
- **FR-012**: An answer MUST be limited to 1 MiB. A larger one MUST be a failure, never cut. Every status that a service gives MUST be an answer, and no failure.
- **FR-013**: The handler for answers MUST be able to write to the log, emit plugin events, and hand over calls, with the grants that these need. What it emits after a call that began with a visitor's request MUST go only to plugins that may observe requests. A chain of calls, in which each is handed over by the handler for the answer of the one before, MUST be at most 5 long.
- **FR-014**: Handlers for answers MUST NOT take the places that pages, events, and endpoints need. A failing one MUST count towards the plugin's quarantine. A failed call MUST NOT.

**Waiting**

- **FR-015**: A handler that is granted to wait MUST be able to make a call and get its answer in the same invocation. All waiting for one request MUST take at most 3 seconds together, of which services get at most 2.5 and the rest is for going on afterwards, and the time MUST NOT count as the handler's own work.
- **FR-016**: Only so many handlers MUST be able to wait at one time, for all plugins together and for each plugin, that pages and other endpoints are not affected. One more MUST be refused at once, and the handler told.
- **FR-017**: Only the handler of an endpoint MUST be able to wait. No page MUST ever wait for a call. A handler of any other phase that tries to wait MUST be refused as out of phase, and this MUST be logged.

**Secrets**

- **FR-018**: A host MAY declare a secret, and one of these forms in which it is sent: as a bearer token, in a header that the manifest names, or as a user name and password. WhisperCMS MUST add it to calls to that host only. A secret's name MUST be made as in feature 27, so that no plugin can name another's. A secret of fewer than 8 bytes MUST NOT be used.
- **FR-019**: No plugin MUST ever be given a secret, and neither MUST any log, metric, trace, report, or error have one. An answer that has the secret in it, as it is, as it was sent, in base64, or in percent-encoding, MUST be a failure of a kind of its own. A compressed answer MUST be a failure. The documentation MUST say that a secret that a service changed in another way is not found.
- **FR-020**: The server MUST take the secrets at its start. When one is missing, it MUST warn with the command that stores it, and calls to that host MUST fail without leaving the server.

**When services fail**

- **FR-021**: Each attempt of a background call MUST end within 30 seconds, and a connection MUST be there within 5. A plugin MUST be able to ask for less, never for more.
- **FR-022**: After 5 failures in a row of one plugin's calls to one host, further ones MUST fail at once for 30 seconds. Then one call MUST try again: if it fails, the pause MUST double, up to 10 minutes; if it succeeds, calls MUST be made as usual. A status of 500 or above MUST count as a failure here.
- **FR-023**: A background call MUST be tried again when a failure on the way kept it from the service, or when it got no answer or a status of 502, 503, or 504 and is safe to repeat: by its method, or because the plugin says so. It MUST be tried at most twice more, after pauses that are fixed and documented. A call that WhisperCMS itself refuses, or whose service is paused, MUST NOT be tried again. The plugin MUST be told only the last result.
- **FR-024**: The calls that wait, those under way, and the memory that they take MUST be limited for each plugin and for the server. One plugin MUST NOT be able to use up what others have. A plugin MUST also be limited in how many calls it makes in a minute.
- **FR-025**: When a server stops, calls MUST get the time that it takes to stop, and no more. What is lost MUST be logged with its number for each plugin. The documentation MUST say that calls are kept in memory only.

**Models**

- **FR-026**: Neither capability MUST give access to the model gateway or anything that belongs to it. Agents MUST go on reaching models only through the gateway (67, 68).
- **FR-027**: A host that is requested and granted MUST be honored whatever service is behind it, an AI model included. WhisperCMS MUST NOT refuse or treat a host differently for that reason. The documentation MUST say that what a model answers is untrusted, as every answer is.

**SDK, reports, and documentation**

- **FR-028**: The SDK MUST offer declaring hosts, making calls, and handling answers, with types, in Rust and AssemblyScript alike. The build MUST write the hosts and capabilities into the manifest.
- **FR-029**: `whisper extension test` MUST let test files say what services answer, how they fail, and what calls they expect. It MUST decide as a server does, except for pauses, repeats, room, and the number of calls in a minute, which depend on time and on other plugins. It MUST NOT use the network.
- **FR-030**: `whisper extension validate`, `install`, and `whisper serve` MUST list the hosts of each plugin with their descriptions, their secrets' names, whether they are granted, internal, and may be waited for.
- **FR-031**: Calls MUST be counted by outcome, timed, and traced with the plugin and the host, and tied to the request or event that caused them. A host that begins or stops to fail MUST be logged. No log, metric, or trace of WhisperCMS MUST have a path, a query, a header's value, a message, an answer, or a note.
- **FR-032**: The documentation MUST describe declaring, granting, limits, failures, repeating, waiting, secrets, internal hosts, and every problem, with an email and a check of a payment as examples that tests run. It MUST say that a call can be lost, and that a service can get one twice.
- **FR-033**: Plugins made before this feature MUST go on working without being built again.

**Servers behind a proxy**

- **FR-034**: A server that reaches the internet only through a proxy MUST be able to call services through it, by a setting of the instance or the usual variables. The call MUST be encrypted from WhisperCMS to the service, so that the proxy learns only the host. Hosts granted as internal MUST be called directly. A password for the proxy MUST come from the secrets store or the variable, and MUST be in no log or report. A proxy that fails MUST be a kind of failure of its own.
- **FR-035**: A server MUST obtain and renew automatic certificates through the proxy that it calls services through, unless the authority's host is named as direct. A proxy that fails MUST be told apart from an authority that does, and MUST be tried again in the same way. The documentation MUST say that the authority must still be able to reach the server.

### Key Entities

- **Service host**: a name and a port that a plugin declares and a grant permits, with its description, its secret, and whether it is internal or may be waited for.
- **Call**: a method, a path, headers, a message, and a note, for one host.
- **Service answer**: a status, headers, and content, or the kind of failure.
- **State of a service**: for one plugin and one host, whether calls are made, paused, or being tried again. It is kept in memory only.
- **Proxy**: what the server reaches the internet through, with its user and password, and the hosts that are reached without it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site whose plugins call no service answers as fast as before this feature: its 95th percentile is within 2 % of the previous version's.
- **SC-002**: While plugins hand over as many calls as they may to services that never answer, answer without end, and refuse connections, 95 % of the answers to visitors who read pages take less than 50 milliseconds, none fails, and memory stays within the documented limit.
- **SC-003**: With a service that answers at once, 95 % of background calls are made, and their answers are with the plugin, within 100 milliseconds of the end of the handler that handed them over, on the reference machine.
- **SC-004**: Of a million random hosts, paths, and headers that a hostile plugin gives, none reaches a host that is not granted or an internal address that the grant does not permit, and none changes the call in a way that the rules do not permit.
- **SC-005**: No request takes more than 3 seconds longer because of waiting calls, whatever services do.
- **SC-006**: In every test with a secret, it is found nowhere but in the calls to its own host.
- **SC-007**: After a service that was down works again, calls succeed again within 10 minutes without anybody doing anything.
- **SC-008**: A developer goes from nothing to a tested plugin that calls a service in under 20 minutes, by the documentation alone and without a network.
- **SC-009**: Every method, limit, and kind of failure is in both SDKs, checked by the project's tests; the same plugin in both languages makes the same calls.
- **SC-010**: On a server that reaches other servers only through a proxy, calls succeed and a certificate is obtained and renewed, and in every such test the proxy sees no byte of a call but its host.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: plugins still have no network. They ask WhisperCMS, which calls only what the site grants, keeps the secrets, and refuses internal addresses (IX.3, IX.4). Performance follows: pages never wait, and services that fail are left alone (SC-001, SC-002). DX: calls can be tested without a service.
- **Platforms**: the server on macOS, Windows, and Linux; writing plugins on the same.
- **Core or extension**: core gives the way out, with its checks and limits. Email, media services, spam checks, and embeds stay extensions.
- **Offline behavior**: writing and testing plugins need no network. A server without one serves every page.
- **Extensions, agents, and models**: this feature submits no change proposals; what a plugin learns from a service can be stored when they exist (58). A plugin may reach a model as any other service that it is granted. WhisperCMS itself calls none and needs none, no page can wait for one, and the model gateway is not part of this service. This needs the amendment below.
- **Determinism (XI)**: pages are the same whatever services answer. Which hosts can be called is fixed at the start.
- **Containment (XIII.3)**: every call is limited in time, paused when its service fails, tried again after fixed pauses, and traced.
- **Quality targets affected**: request latency, extension isolation, memory, optional features, and extension API.

### Amendment of the constitution

The answer to the second question departs from the constitution as it is, version 4.1.1. These changes are proposed, and are made with `/speckit-constitution` in this feature's pull request once the user approves them. As they narrow a rule, the version becomes 5.0.0.

| Where | Now | Proposed |
| --- | --- | --- |
| V.6 | "Every model request MUST go through the model gateway and requires a model capability declared per agent and explicitly granted by an administrator." | "Every model request of an agent MUST go through the model gateway and requires a model capability declared per agent and explicitly granted by an administrator. A plugin MAY call an external service that is or uses a model through the outbound network service, when it requests the service's host and an administrator explicitly grants it." |
| VI.1 | "Serving a request MUST NOT wait on, call, or depend on an AI model, local or remote." | The same, and: "The one exception is a plugin's endpoint, which MAY wait, within a strict time budget, for an external service that an administrator explicitly granted it to wait for. Page requests have no exception." |
| VI.2 | "Model work MUST run in the background." | "Model work of agents MUST run in the background." |
| VI, enforcement, and the target "Model-free request path" | No handler on the request path can express a model request. | The same for the core and for the handlers of page requests. |

VI.3 and VI.4 stay as they are. `docs/features.md` (28) and the sections of `docs/arc42/` that say that the outbound network is never a route to a model change with it.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `wp_remote_get()`, `wp_remote_post()`, `wp_remote_request()` | A call to a granted host (here) |
| `wp_safe_remote_get()` | Every call: internal addresses are refused (here) |
| `'blocking' => false` | A background call, which is the usual kind (here) |
| `WP_HTTP_BLOCK_EXTERNAL`, `WP_ACCESSIBLE_HOSTS` | Without a grant there is no network (here) |
| API keys in the options table | The secrets store (06) |
| `wp_mail()` | An extension, with this and scheduled events (66) |
| oEmbed | Embeds (75), with this |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| Calls to any address | Nobody could say where the site's data goes. |
| `'sslverify' => false` | Then nobody knows who answers. |
| Calls that hold up a page | A slow service would make the site slow. |

## Assumptions

- Only plugins call services. Themes get what services know through plugins and their content, which comes with later features (35, 37, 75).
- Answers can only be logged, emitted as plugin events, or used for another call until change proposals (58) and extension data (60) exist. Calls at fixed times come with 66.
- Calls are kept in memory only. Keeping them through a crash needs the operational store (57), and can be added then without changing plugins.
- Services that sign each call with a key, such as Amazon S3, or that want the key in the address or the message, are not covered by the three forms. Further forms can be added later.
- Mail is sent through the provider's web interface. SMTP and other protocols are left out.
- Media files above 1 MiB and their transfer in parts are decided with media providers (37).
- Services are called with HTTP/1.1. Those that speak only HTTP/2, such as Apple's push notifications, can be added later.
- Git pulls and telemetry use the usual variables for a proxy, as before, and not the new setting. Proxies that ask for a Windows login, and SOCKS, are left out.
- WhisperCMS cannot know what a service does with what it is sent. The grant is the administrator's decision to trust it.
