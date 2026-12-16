# 06 Runtime View
## 6.1 Overview
**Summary:** WhisperCMS defines explicit, deterministic runtime sequences for startup, content delivery, and administrative workflows, and runs agent tasks in a separate flow outside the request/response cycle.

WhisperCMS emphasizes **predictability, traceability, and isolation** during execution.
Each runtime flow is statically defined to prevent untrusted code from influencing core initialization, I/O, or content delivery paths.

Runtime behavior falls into four categories:
1. **Server Startup Flow** – initialization and registration of core components.
2. **Server Content Delivery Flow** – user-facing request handling and theme rendering.
3. **Admin Client Flow** – authoring, configuration, extension management, proposal review, and publishing, on desktop and mobile.
4. **Agent Task Flow** – agent work hosted by the core, outside the request/response cycle.

Flows are described by role. Technology selections are recorded in sections 04 and 09.
The flow diagrams are generated from PlantUML sources in `docs/flows/`; change the source and run `cargo make generate-diagrams` rather than editing the SVGs.

## 6.2 Server Startup Flow
**Summary:** The server runtime initializes by establishing configuration, synchronizing repositories, and registering extensions for sandboxed execution.

### **Primary Actors**
- **User / Administrator**
- **CLI / WhisperCMS Server Process**
- **Git Repository**
- **Content Index**
- **Extension Host**
- **Web Server**
- **Ingress Controller**

### **Sequence**

![WhisperCMS Server Startup](../diagrams/WhisperCMS-Flow-Server-Startup.svg)

1. **Start CLI or Server Process**
   - Entry point via the WhisperCMS command-line binary.
   - Reads or creates the local instance settings.

2. **Repository Initialization**
   - If no local Git repo: clone from remote.
   - If existing: verify integrity and update.

3. **Configuration Validation**
   - Parse and validate the site configuration.
   - Exit gracefully if missing or invalid.

4. **Content Ingestion**
   - Scan content directories.
   - Split metadata (front matter) from the content body.
   - Update the content index with structured data and metadata. The index is derived: a full rebuild from Git is always possible and yields the same result as incremental ingestion.

5. **Extension Registration**
   - Load all installed Plugins and Themes.
   - Validate each manifest, and validate each WebAssembly module against the capabilities granted to it.
   - Prepare modules for execution so that per-request work is limited to running handlers.
   - Register Plugin event subscriptions, Theme routes, and declared agents.

6. **Web Server Bootstrapping**
   - Mount Theme routes in the web server.
   - Start the event bus and tracing layers.
   - Bind network ports and start the ingress controller.

7. **Ready State**
   - WhisperCMS listens for incoming requests.
   - System guarantees that no extension executes before the server is fully initialized.
   - The agent runtime accepts agent tasks only from this point on.

**Key Properties:**
- Deterministic startup order.
- No untrusted code execution during initialization.
- An extension whose manifest or module fails validation is not registered.
- Git provides a verifiable system baseline at runtime start.

## 6.3 Server Content Delivery Flow
**Summary:** The server handles HTTP requests through controlled routing, event dispatch, and template rendering while maintaining sandbox isolation. No model interaction takes place in this flow.

### **Primary Actors**
- **End User (Browser)**
- **Ingress Controller**
- **Web Server**
- **Theme Handlers**
- **Plugin Handlers**
- **Event Bus**
- **Extension Host**
- **Persistence Layer (content index + Git)**

### **Sequence**

![WhisperCMS Server Delivery](../diagrams/WhisperCMS-Flow-Server-Delivery.svg)

1. **Ingress Validation**
   - The ingress controller receives the HTTP request.
   - Validates against safety rules (e.g., rate limits, allowed methods).
   - Forwards to the web server.

2. **Routing**
   - The web server matches request paths to the active Theme’s HTTP handlers (GET, POST, HEAD…).
   - Theme selected based on site configuration and route patterns.
   - The Theme decides whether request, content, and response events are dispatched to Plugins.

3. **Event Dispatch (Request Stage)**
   - Event Bus emits typed request events.
   - Plugins subscribed to those events handle them in their sandboxes, under the host's execution budget.

4. **Content Resolution**
   - Server queries the content index for relevant content, metadata, and taxonomies.
   - Content events are dispatched; Plugin proposals may enrich or transform metadata before rendering.

5. **Rendering**
   - The Theme supplies the rendering context (content + metadata).
   - The host renders the associated precompiled template.
   - The host applies accepted transforms to the HTML stream.

6. **Event Dispatch (Response Stage)**
   - Event Bus emits typed response events.
   - Plugins may propose header or body changes; the Theme decides which to apply.

7. **Response Completion**
   - Waits for all plugin event processing to finish or exhaust its budget.
   - The web server writes headers and body to the response stream.
   - Returns finalized response to the user.

**Key Safeguards:**
- Extension execution isolated from core logic in WebAssembly sandboxes.
- Events are typed and time-bounded.
- No blocking or unsafe thread access to runtime state.
- No model interaction: request-path handlers cannot reach the model gateway, and the flow never waits for an agent task.
- Tracing spans capture end-to-end diagnostics for observability.

## 6.4 Admin Client Flow
**Summary:** Admin clients on macOS, Windows, Linux, Android, iOS, and iPadOS provide the same local-first administrative and authoring workflow, backed by Git synchronization.

### **Primary Actors**
- **User / Administrator**
- **Admin Backend**
- **Admin UI**
- **Git Repositories (Content and Extensions)**
- **Local Filesystem**
- **Extension Marketplace (optional)**

### **Sequence**

![WhisperCMS Admin Client Startup](../diagrams/WhisperCMS-Flow-AdminClient-Startup.svg)

![WhisperCMS Admin Client Administration](../diagrams/WhisperCMS-Flow-AdminClient-Admin.svg)

1. **Application Launch**
   - User opens the WhisperCMS admin client on a desktop or mobile device.
   - System checks for existing local instance settings.

2. **Configuration Initialization**
   - If settings exist: load configuration.
   - If not: prompt user for remote Git repository details.

3. **Repository Setup**
   - Clone or initialize local Git repo.
   - Parse the site configuration.
   - Create base configuration if missing.

4. **Console Startup**
   - Load extensions (themes and plugins) from local repo.
   - Parse manifests and verify version compatibility.
   - Display admin dashboard (core, themes, plugins, configuration).

5. **Extension Management**
   - User actions (enable, disable, configure, uninstall, upgrade).
   - Enabling or upgrading an extension presents the capabilities it requests, including model access for its agents, for review. The change is applied only after confirmation.
   - Each action updates local Git repo and triggers configuration parsing.
   - Marketplace search integrates remote extension metadata if enabled.

6. **Proposal Review**
   - Pending change proposals — from agents, visitor submissions, or other sources — are listed with their author, reasoning, and diff; agent proposals include the agent task trace.
   - The administrator approves or rejects each one. Approved changes are committed to Git; every decision is recorded in the operational store's audit log.

7. **Publishing Flow**
   - Git pull → merge → commit → push.
   - Synchronizes local configuration with remote repository.
   - Ensures all state changes are traceable and reversible.

**Key Properties:**
- No central API dependency — all actions local-first.
- Git ensures versioned configuration and reproducibility.
- The UI reaches the backend only through the UI-to-backend bridge.
- The UI is isolated from the backend and has no direct access to the filesystem or Git.

## 6.5 Event and Extension Runtime Flow
**Summary:** Events are the communication backbone between core, plugins, and themes.

### **Actors**
- **Event Bus**
- **Extension Host (WebAssembly Sandbox)**
- **Plugin Handlers**
- **Theme Handlers**
- **Core Services**

### **Sequence**
1. The core emits a typed event (e.g., Request, Content, Response, System).
2. The Event Bus determines the subscribed handlers from the registrations made at startup.
3. The extension host invokes each handler in its sandbox with bounded memory and execution time.
4. The handler reads the event data and may call the host interfaces its capabilities allow.
5. A Plugin handler returns proposals; a Theme handler issues render and write commands.
6. The host validates what the handler returns. Calls outside the granted capabilities are denied and logged.
7. The core waits for the handlers of that stage to complete, or to exhaust their budget, before proceeding to the next stage.

**Properties:**
- Typed events and commands instead of imperative callbacks or global hooks.
- Supports local reasoning and verifiable event flow.
- Phase rules prevent re-entrant dispatch and feedback loops.
- A handler that exceeds its budget is terminated and its proposals are discarded.
- Handlers in this flow cannot reach the model gateway.

## 6.6 Agent Task Flow
**Summary:** Agents run as tasks hosted by the core. Model interaction happens only here, never in the request/response cycle.

### **Actors**
- **Agent Runtime**
- **Agent (in the extension's WebAssembly sandbox)**
- **Model Gateway**
- **Model**
- **Policy Engine**
- **Core Services**
- **Git Repository**

### **Sequence**
1. **Trigger**
   - An event or command outside the request path matches a trigger declared for an agent.

2. **Schedule**
   - The agent runtime queues the task and applies the agent budget and concurrency limits.

3. **Run**
   - The extension host invokes the agent in its extension's sandbox.

4. **Model Interaction**
   - The agent sends model requests through the model gateway.
   - The gateway checks the agent's model capability and policy, applies usage limits, and attaches credentials that the extension never sees.
   - Model output is returned to the agent as untrusted data.

5. **Propose**
   - The agent submits change proposals; it has no other way to change anything.
   - The core validates each proposal against schema and policy and records it, with its author and reasoning, in the operational store.

6. **Approve**
   - By default a human reviews the proposal in an admin client (see 6.4).
   - Automatic approval applies only under an explicit, narrowly scoped policy created by a human, and is logged as such.

7. **Apply and Record**
   - Approved changes are committed to Git under the extension identity.
   - These commits follow the same branch and promotion rules as any other change.

8. **Serve**
   - Once the committed changes are ingested into the content index, they are available to the request path like any other content.

9. **Trace**
   - The trigger, model interactions, proposals submitted, and outcome are recorded.

**Failure Handling:**
- If the model is unavailable, a budget is exhausted, or a proposal fails validation, the task ends and the failure is logged. Rejected proposals are never applied.
- A failed or slow agent task has no effect on content delivery.

**Key Properties:**
- No step of this flow runs inside a request/response cycle, and no request waits on it.
- An agent holds no privilege beyond the capabilities granted to its extension.
- Without a configured model, agent tasks cannot complete; all other flows are unaffected.

## 6.7 Error Handling and Resilience
**Summary:** Error handling follows the “fail-fast, isolate, recover” principle.

- **Typed errors** ensure contextual error propagation.
- **Circuit breaking** prevents cascading failures from external calls such as Git remotes and model endpoints.
- **Tracing** captures spans for structured logging and observability.
- **Recovery:** Failed extension execution, including agent tasks, is contained and logged; core continues processing safely.
- **Verification:** Configuration, content parsing, and persistence operations validated before commit.

## 6.8 Security and Policy Enforcement
**Summary:** Runtime safety is maintained through layered enforcement mechanisms.

| Layer | Enforcement Mechanism |
| ----- | --------------------- |
| **Ingress** | Ingress controller validates request safety (CORS, method, headers). |
| **Core Execution** | Policy engine evaluates authorization policies before sensitive actions. |
| **Extension Host** | WebAssembly sandbox enforces isolation; capability-based access to host interfaces. |
| **Model Access** | Model gateway is the only route to a model; denied on the request path; subject to capability, policy, and usage limits. |
| **Persistence** | Git cryptographically secures commits; unauthorized mutations rejected. |
| **Secrets** | Secrets store holds encrypted secrets accessible only to trusted components. |

These guarantees ensure no untrusted code can alter system behavior outside its declared scope.

## 6.9 Summary
**Summary:** WhisperCMS runtime flows are deterministic, observable, and safe.

- **Startup Flow:** Deterministic initialization and safe registration.
- **Delivery Flow:** Event-driven request handling and templated response generation, with no model interaction.
- **Admin Client Flow:** Local-first authoring, configuration, extension management, and proposal review on desktop and mobile.
- **Extension Flow:** Typed, sandboxed event execution with bounded cost.
- **Agent Task Flow:** Agent work and model interaction hosted by the core, outside the request/response cycle.

**Result:**
A runtime architecture in which request handling stays predictable and verifiable, and agent work cannot affect response time.
