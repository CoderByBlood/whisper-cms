# 05 Building Block View
## 5.1 Whitebox Overall System
**Summary:** WhisperCMS is a modular content engine built with Clean Architecture and hexagonal ports. A trusted core (kernel) hosts untrusted extensions inside WebAssembly sandboxes and interacts with them only through typed events, commands, and granted capabilities.

![WhisperCMS Context](../diagrams/structurizr-WhisperCMS-Context.svg)
![WhisperCMS Context Key](../diagrams/structurizr-WhisperCMS-Context-key.svg)

### **Purpose**
WhisperCMS delivers a secure, extensible architecture for content modeling, publishing, and site delivery. It is divided into **core**, **extension**, and **interface** layers, all governed by strict safety and abstraction rules.

Extensions may be **agentic**: they may contain agents that work with AI models. The core hosts those agents, but no model interaction takes place inside the request/response cycle.

Building blocks in this section are named by role. Technology selections are recorded in sections 04 and 09; the only technologies named here are Rust, Git, and WebAssembly. Data store engines are chosen per store and recorded in feature plans.

### **Structure**
```
WhisperCMS
├── Core (kernel)                    trusted
│    ├── Domain
│    ├── Application services
│    ├── Event bus
│    ├── Extension host
│    │    ├── Manifest validator
│    │    ├── WebAssembly sandbox    runs all extension code
│    │    ├── Agent runtime          runs agent tasks outside the request path
│    │    └── Model gateway          the only route from an agent to a model
│    └── Policy and security
├── Delivery adapters                trusted
│    ├── Server runtime              ingress controller and web server
│    ├── Admin client runtime        desktop and mobile
│    └── CLI                         binary (composition root)
├── Infrastructure
│    ├── Git                         system-of-record
│    ├── Content index               derived, rebuildable from Git
│    ├── Operational store           authoritative, backed up
│    └── Model endpoint              optional, external to the core
└── Extensions                       untrusted WebAssembly modules
     ├── Plugins                     logic
     └── Themes                      presentation
```

### **Top-Level Components**

| Component | Description |
| --------- | ----------- |
| **Core (Kernel)** | Trusted domain and application layer. Defines content entities, workflows, metadata, taxonomy, identity, and policy; manages persistence, revisioning, and policy enforcement; hosts extensions. |
| **Extension Host** | The part of the core that loads, sandboxes, and supervises extensions: manifest validation, WebAssembly execution, capability enforcement, and agent hosting. |
| **Extensions** | Untrusted plugins and themes, delivered as WebAssembly modules. An extension that declares agents is an agentic extension. |
| **Event Bus** | Routes typed events and commands between trusted and untrusted code. |
| **Server Runtime** | Web-facing delivery process (ingress controller and web server) that routes requests to theme handlers, serves content, and dispatches events to plugins. |
| **Admin Client Runtime** | Local-first native application on macOS, Windows, Linux, Android, iOS, and iPadOS, used for authoring, configuration, extension management, proposal review, and site publishing. |
| **CLI Interface** | Command-line control surface for setup, migration, and maintenance operations. |
| **Persistence Layer** | Git as system-of-record for content and configuration; a derived content index for queries and search; an authoritative operational store for proposals, approvals, audit log, and operational settings. |
| **Policy and Security** | Policy engine, secrets store, capability enforcement, and ingress validation. |
| **Model Gateway** | Outbound port through which agents reach AI models. It is not available on the request path. |

The core and its adapters are implemented in safe **Rust**. Extensions execute as **WebAssembly** modules inside the extension host.

### Crate Structure
The building blocks map onto concentric circles of crates. Source-code dependencies point inward only, and adapters never depend on each other.

| Circle | Crates | Contains |
| ------ | ------ | -------- |
| **Domain** | `domain` | Entities, value objects, and domain rules. Pure; no I/O, async runtime, framework, or storage-engine crates. |
| **Application** | `application` | Use cases and the ports they need, e.g. `ContentRepository`, `IndexStore`, `ProposalQueue`, `Clock`. |
| **Adapters** | `adapter-git`, `adapter-index`, `adapter-ops`, `adapter-http`, `adapter-models`, … | One crate per external concern, each implementing application ports. |
| **Binaries** | server, admin clients, CLI | Composition roots that choose and wire concrete adapters. |

Request-path crates never depend on `adapter-models`.

## 5.2 Level 1: Core Structure and Boundaries
**Summary:** The system core follows Clean Architecture with hexagonal ports, separating the domain from its adapters and infrastructure.

![WhisperCMS Containers](../diagrams/structurizr-WhisperCMS-Containers.svg)
![WhisperCMS Containers Key](../diagrams/structurizr-WhisperCMS-Containers-key.svg)

### **Domain Layer**
Defines core concepts:
- **Content Entity**: text, metadata, and taxonomy models.
- **Workflow**: draft → revision → publish state machine.
- **Policy**: authorization rules and capability definitions, including model access.
- **Identity**: administrative, machine, and extension identities.
- **Proposal**: a change submitted for validation and approval before it is applied.

### **Application Services**
Implements:
- Content modeling, revisioning, and validation.
- Event dispatching and subscription management.
- Coordination between Git, the content index, and the operational store, with no cross-store transactions.
- Extension hosting: lifecycle, capability enforcement, and scheduling of agent tasks.

### **Adapters**
Provide integration with external actors:
- **Plugins/Themes** → via the Event Bus, across the WebAssembly sandbox boundary.
- **CLI/Admin clients** → via structured commands.
- **HTTP Server** → via web server routes behind the ingress controller.
- **Models** → via the model gateway, for agent tasks only.

### **Infrastructure**
Implements:
- Embedded data stores (content index and operational store), each owned by one adapter crate.
- Version control (Git).
- The WebAssembly runtime that executes extension modules.
- Telemetry, filesystem I/O, network access, and runtime configuration.

### **Trust Boundaries**
| Zone | Contents | Trust |
| ---- | -------- | ----- |
| **Core and adapters** | Domain, application services, extension host, delivery adapters. | Trusted. |
| **WebAssembly sandbox** | Plugin and theme code, including agents. | Untrusted. |
| **Outside the system** | Visitor requests, Git remotes, marketplace metadata, model output. | Untrusted input, validated at the boundary. |

## 5.3 Level 2: Server Runtime
**Summary:** The server runtime orchestrates ingress, routing, extension dispatch, and response generation.

The server's components are shown in views drawn from the same model, one per runtime path, plus an operations view for the CLI (see 5.8). Both group components by Clean Architecture circle — inbound adapters, the core (domain and application), the WebAssembly sandbox, and outbound adapters — so every dependency can be checked to point inward.

**Request path** (see 6.3). The agent runtime, agents, and model gateway do not appear: no model interaction takes place on this path.

![WhisperCMS Server Request Path](../diagrams/structurizr-WhisperCMS-Component-Server-RequestPath.svg)
![WhisperCMS Server Request Path Key](../diagrams/structurizr-WhisperCMS-Component-Server-RequestPath-key.svg)

**Agent path** (see 6.6). Agent tasks run outside the request path, reach a model only through the model gateway, and change nothing except by submitting proposals.

![WhisperCMS Server Agent Path](../diagrams/structurizr-WhisperCMS-Component-Server-AgentPath.svg)
![WhisperCMS Server Agent Path Key](../diagrams/structurizr-WhisperCMS-Component-Server-AgentPath-key.svg)

### **Main Building Blocks**
| Element | Description |
| ------- | ----------- |
| **CLI** | Command-line entry point for setup, maintenance, and server control. |
| **Ingress Controller** | Edge entry point; validates request safety and forwards traffic to the web server. |
| **Web Server** | HTTP router that maps routes to theme handlers and triggers event dispatches. |
| **Theme Handlers** | Theme code, running in the sandbox, that handles HTTP methods (GET, POST, etc.) and controls presentation. |
| **Plugin Handlers** | Plugin code, running in the sandbox, that reacts to events and returns proposals. |
| **Agents** | Agent code of agentic extensions, running in the sandbox as agent tasks and never on the request path. |
| **Event Bus** | Connects server requests and extension actions through typed events and commands. |
| **Core Services** | Domain and application services: content, revisioning, and validation of commands. |
| **Extension Host** | Validates manifests, manages the sandbox lifecycle, and enforces capabilities and execution budgets. |
| **Agent Runtime** | Schedules and supervises agent tasks outside the request path. |
| **Template Engine** | Host service that renders precompiled theme templates with a context supplied by the theme. |
| **Content Repository** | Git-based content store providing immutable commit history and rollback. |
| **Content Index** | Derived store holding structured content, metadata, and search indexes, rebuildable from Git. |
| **Operational Store** | Authoritative store for proposals, approvals, audit log, and operational settings (its placement across runtimes is an open point, see 7.8). |
| **Security & Policy Layer** | Policy engine and secrets store; enforces policy-based authorization and verifies access scope. |
| **Model Gateway** | The only route from an agent to a model; not available on the request path. |
| **Telemetry** | Tracing provides observability across layers. |

### **Runtime Flow (from delivery diagram)**
1. Request arrives → Ingress validates → Theme route matched.
2. Theme dispatches request events to plugins.
3. Plugins may propose content, metadata, or response modifications.
4. Theme renders via templates.
5. Response written to stream → Plugin processing finalized.

No step in this flow performs or waits for a model interaction. Agent tasks run outside it (see 5.5).

## 5.4 Level 3: Admin Client Runtime
**Summary:** The admin client provides a local management and authoring interface on desktop and mobile platforms, whose user interface is separated from a trusted backend.

![WhisperCMS Admin Client Runtime](../diagrams/structurizr-WhisperCMS-Component-AdminClient.svg)
![WhisperCMS Admin Client Runtime Key](../diagrams/structurizr-WhisperCMS-Component-AdminClient-key.svg)

### **Main Building Blocks**
| Element | Description |
| ------- | ----------- |
| **Admin Backend** | Trusted application services that execute admin commands and own filesystem and Git access. |
| **Admin UI** | Administrative interface for content and extension management. It cannot perform privileged operations itself. |
| **UI-to-Backend Bridge** | The single mediated channel through which the UI invokes backend commands. |
| **Git Client** | Clones, commits, and synchronizes repositories for configuration and content. |
| **Local Persistence** | Manages local instance settings and local Git metadata. |
| **Marketplace Client** | Queries extension metadata from the optional marketplace. |
| **Admin Console** | Handles configuration flows for plugins, themes, and the core system, including review of the capabilities an extension requests. |
| **Proposal Review** | Presents pending change proposals, including agent proposals with their traces, for human approval or rejection. |

### **Startup Flow**
1. User opens WhisperCMS → system checks for existing local instance settings.
2. Initializes Git repository or connects to remote.
3. Loads configuration and extensions.
4. Displays admin console (themes, plugins, site settings).
5. Executes admin actions through the local backend.

## 5.5 Extension Subsystem
**Summary:** Extensions are untrusted WebAssembly modules. They take part in request handling through typed events and commands, and they may contain agents, which the core runs outside the request/response cycle.

### **Key Components**
| Component | Description |
| --------- | ----------- |
| **Extension Host** | Manages extension loading, sandbox lifecycle, and communication. |
| **Manifest Validator** | Validates declared capabilities, version compatibility, event subscriptions, routes, and agents. |
| **WebAssembly Sandbox** | Executes extension modules with isolated memory, bounded resources, and only the host interfaces their capabilities allow. |
| **Event Interface** | Exposes structured event types: request, content, response, and system. |
| **Theme Adapter** | Bridges theme commands (HTTP handlers) to templates and the response. |
| **Plugin Adapter** | Delivers events to plugin handlers and collects their proposals. |
| **Agent Runtime** | Schedules and supervises agent tasks outside the request path. |
| **Model Gateway** | The only route from an agent to a model; applies capability, policy, credential, and usage controls. |

### Extension Package
An extension is delivered as a package containing:
- a **manifest** describing its type, version compatibility, capabilities, configuration schema, event subscriptions or routes, and any agents;
- a **WebAssembly module** containing all of its executable logic;
- for themes, **templates and static assets**.

How modules are built and which source languages are supported is not specified here.

### Isolation by WebAssembly
The WebAssembly sandbox is the isolation boundary for all extension code.
- **No ambient authority:** a module has no filesystem, network, clock, or environment access of its own. It can only call host interfaces, and only those its granted capabilities allow.
- **Isolated memory:** each instance has its own bounded memory. It cannot address host memory or the memory of another extension.
- **Bounded execution:** the host limits the memory and execution time of every invocation.
- **Contained failure:** a fault or exhausted budget ends only that invocation. The core logs it, quarantines the extension if needed, and continues serving.
- **Validated before use:** modules are validated at startup. A module that requires a host interface it has not been granted is rejected.
- **Typed boundary:** data crosses the boundary as typed values that are copied, never shared.

### **Extension Boundaries**
- No direct access to filesystem or network unless declared and granted.
- No reflection, native dynamic linking, or loading after startup.
- Capability declarations verified at load time.
- Communication with the core and with other extensions only through events, commands, and granted host interfaces.
- Extension code is never called inline by core code; it is invoked only through the event bus, inside the sandbox.
- No model interaction on the request path.

### Plugins vs. Themes
WhisperCMS distinguishes between Plugins and Themes by capability rather than by packaging or structure. Both are WebAssembly modules running in the same kind of sandbox.

### Plugins — Observers and Proposers
Plugins observe events, analyze them, and propose changes to the eventual response. They cannot directly modify the response stream or headers. Plugins submit three kinds of proposals, all represented as small typed values:
1. Status suggestions
2. Header additions
3. Transform descriptors

Transform descriptors define what modification a Plugin suggests (for example, “insert this HTML snippet before `</head>`”) but not how or when it executes. Each descriptor specifies the operation type, selector, insertion position, and conditions such as content type or path prefix. The host bounds descriptor size and complexity.

### Themes — Executors and Writers
Themes are the only extensions permitted to handle a request, apply proposals, and write responses. A Theme reads the Plugin proposals aggregated by the host, filters them according to policy, and applies them through host services:
- HTML and JSON transforms
- Templating and layout, using precompiled templates and a context supplied by the theme

Themes may also set the response status and headers and control the final response stream. This division of responsibility preserves safety: Plugins can never directly mutate output, and Themes retain complete control over what actually reaches the client.

Bulk and streaming work stays in the host. Extensions exchange small typed values and descriptors with the host instead of whole bodies, which keeps the cost of crossing the sandbox boundary low.

### Phases of Request Handling
Each request passes through four conceptual phases:
1. Observe — The host publishes typed request and content events.
2. Propose — Plugins handle those events in their sandboxes and return proposals.
3. Apply — The Theme reads the aggregated proposals, resolves order and conflicts, and applies them through host services.
4. Finalize — The response stream is written and all request-scoped state is discarded.

Handlers run only in their appropriate phase; invoking actions out of phase yields a clear error, ensuring predictable ordering and preventing feedback loops.

### Agentic Extensions
An agentic extension is an extension whose manifest declares one or more **agents**. An agent is extension logic that carries out a task by interacting with a model and then acting through the capabilities granted to its extension.

Agents are packaged in the same WebAssembly module, run in the same sandbox, and are subject to the same boundaries as all other extension code. Being agentic grants no additional trust, and the plugin/theme separation still applies.

The core provides the hosting, not the intelligence. It schedules agent tasks, mediates model access, and enforces limits, but it contains no agents and no AI features of its own (see section 03). What an agent does is defined by its extension.

Extension code therefore runs in one of two contexts:

| | Request-path handlers | Agent tasks |
| --- | --- | --- |
| **Purpose** | Serve a visitor request. | Carry out agent work. |
| **Triggered by** | A request routed to the active theme and the events dispatched for it. | Events and commands outside the request path, such as content and system events. |
| **Model interaction** | Never. | Permitted, only through the model gateway. |
| **Timing** | Bounded, inside the request/response cycle. | Asynchronous, outside the request/response cycle. |
| **Result** | Response proposals and the response. | Change proposals, validated by the core and applied only after approval. |

**Model-free request path.** This is an architectural invariant:
- The model gateway is not available to request-path handlers. A model request made from the request path is denied.
- The request path never waits for an agent task. It reads only content and metadata already present in the content index.
- With no agentic extension installed, the agent runtime and model gateway impose near-zero overhead.

**Agent results.**
- Agents propose; the core decides; humans approve by default. An agent has no write access to content, configuration, data stores, or Git. Its only action that changes anything is submitting a **change proposal** to the core. (Change proposals are distinct from the response proposals plugins return during a request.)
- The core validates each proposal against schema and policy and records it, with its author and reasoning, in the operational store.
- By default every proposal requires human approval. Automatic approval is possible only through an explicit, narrowly scoped policy created by a human, and every automatically approved proposal is logged as such. Agents cannot approve proposals, change approval policy, or widen their own permissions.
- Model output is untrusted data and is treated like any other extension output.
- Approved changes to content or configuration are applied as Git commits attributed to the extension identity. Because the content index is rebuilt from Git, a result reaches the request path only through normal ingestion.
- Agent-originated commits follow the same branch and promotion rules as any other change.

**Models are optional.** No model is required to run WhisperCMS. Without one, agent tasks cannot complete, and delivery and administration work unchanged.

### Execution Budgets
Every invocation runs under host-enforced limits on memory and execution time. Limits for request-path handlers are set once at the host level and apply uniformly to all extensions, which avoids extension-specific quota systems. Agent tasks run under separate budgets that also cover model usage.

### Capability Manifests
Every extension declares a Capability Manifest specifying which events it may observe and which host interfaces it may call. The manifest is checked at load time, and only the granted host interfaces are made available to that extension’s module. Capabilities are additive but not hierarchical — Themes require write capabilities, whereas Plugins may be restricted to read and propose capabilities. Model access is a separate capability that must be declared per agent and granted explicitly.

### Observability and Traceability
Each request produces a structured trace that records:
- All events delivered to each extension
- Proposals submitted (status, headers, transforms)
- Filters and ordering decisions made by the Theme
- Final applied operations and results

In development mode, this trace can be returned through diagnostic headers (X-Theme-Trace, X-Proposals-Applied) or logged for interactive replay. A “dry-run” mode allows the host to evaluate Plugin logic without applying proposals, supporting extension testing and tuning.

Each agent task produces its own trace: the trigger, the model interactions made, the change proposals submitted, and the outcome.

### Lifecycle and Isolation
Extensions are loaded, validated, and registered at startup; activating a new or changed extension requires a restart. All request-scoped state is discarded when the request completes, guaranteeing no cross-request state leakage. Extensions cannot persist state except through capability-gated host interfaces.

### Developer Experience
Extension authors work against a clean, predictable interface:
- Typed events and commands instead of global hooks
- Efficient analysis through host services that return small typed values
- Safe participation via proposals
- Agents that are declared in the manifest and scheduled by the host

The design emphasizes power with predictability: developers can observe, compute, and propose freely within the sandbox, while WhisperCMS enforces deterministic and safe application of their work.

## 5.6 Persistence and Version Control Subsystem
**Summary:** Persistence is layered — Git for immutable content and configuration, plus embedded stores classified as derived or authoritative.

### **Main Elements**
| Element | Description |
| ------- | ----------- |
| **Git Repository** | Stores site content, configuration, and history; forms the system-of-record. |
| **Content Index** | Derived store for fast local querying, indexing, and search. Owned by `adapter-index`; a `rebuild-index` command recreates it from Git, and CI verifies that a rebuild matches the incrementally maintained index. |
| **Operational Store** | Authoritative store for proposals, approvals, audit log, and operational settings. Owned by `adapter-ops`; uses forward-only migrations and crash-safe durability; backed up with tested restores. |
| **Sync Engine** | Promotes validated local commits to Git. |
| **Schema Mapper** | Ensures deterministic serialization of content and metadata. |

Each store is reached only through ports, its engine never leaks into inner crates, and there are no cross-store queries or transactions. Engines are chosen per store, and each new store or engine change is recorded in the plan of the feature that introduces it.

**Data Flow**
1. Author modifies content in an admin client; the change is validated against its schema.
2. The validated change is serialized and committed to Git.
3. Commit pushed to remote repository.
4. Server or admin client consumes the latest Git state and updates its content index.

Changes produced by agents enter as change proposals: the core validates them, records them in the operational store, and — after approval — commits them to Git before they can be served.

## 5.7 Security and Policy Subsystem
**Summary:** Security spans all layers — policy enforcement, secret isolation, and sandboxing.

### **Core Components**
| Component | Description |
| --------- | ----------- |
| **Policy Engine** | Evaluates fine-grained, declarative authorization policies. |
| **Secrets Manager** | Manages encrypted secrets, keys, and tokens. Secrets are never handed to extension code. |
| **Sandbox Enforcer** | Mediates plugin and theme capability scope at the WebAssembly boundary. |
| **Model Gateway** | Mediates all model access for agents and denies it on the request path. |
| **Ingress Validator** | Verifies all external inputs before routing to themes. |

## 5.8 CLI Subsystem
**Summary:** The CLI provides automation and operational control over WhisperCMS instances.

| Component | Description |
| --------- | ----------- |
| **Command Interface** | Command definition and parsing for setup and maintenance tasks. |
| **Git Operations** | Clone, pull, commit, and sync actions. |
| **Content Scanner** | Parses raw files into structured data for the content index; `rebuild-index` recreates the index from Git. |
| **Plugin/Theme Manager** | Installs, upgrades, and validates extensions. |
| **Server Control** | Starts and stops web and ingress services. |

The operations view shows how CLI commands reach the rest of the server. The CLI is a binary — a composition root — so, unlike an adapter, it may depend on adapters directly. Setup and maintenance commands go through the domain and application services, which authorize them and then use the same outbound adapters as the server. Server control starts and stops the ingress controller and web server, and extension management goes to the extension host, which validates manifests and modules and checks capabilities with the policy engine. The CLI has no direct access to the stores or to Git.

![WhisperCMS Server Operations](../diagrams/structurizr-WhisperCMS-Component-Server-Operations.svg)
![WhisperCMS Server Operations Key](../diagrams/structurizr-WhisperCMS-Component-Server-Operations-key.svg)

## 5.9 Summary
**Summary:** The building block view defines WhisperCMS as a layered, event-driven, and sandboxed CMS engine.

- **Core Layer**: Domain logic, application services, and the extension host.
- **Server Layer**: Ingress, routing, and web delivery.
- **Admin Client Layer**: Local-first administration and authoring on desktop and mobile, with Git synchronization.
- **Extension Layer**: Plugins and themes isolated in WebAssembly sandboxes, some of them agentic.
- **Persistence Layer**: Git plus classified embedded stores ensuring traceability and speed.
- **Security Layer**: Policy engine, secrets management, sandbox enforcement, and the model gateway.

**Result:**
A modular system in which extension code, including agents, stays behind one isolation boundary, and the request/response cycle stays free of model interaction.
