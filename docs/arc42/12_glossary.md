# 12 Glossary
**Purpose:**
This glossary defines important terms and concepts used throughout WhisperCMS architecture, ensuring consistency and clarity for all contributors.

## 12.1 Core Concepts

| Term | Definition |
| ---- | ---------- |
| **WhisperCMS** | A modern, Rust-based content management engine designed with a *Safety → Performance → UX → DX* priority model. Its goal is to be the safest and fastest CMS by enforcing strong boundaries and deterministic behavior. |
| **Content Engine** | The foundational runtime that models, stores, and publishes structured content. It is not a framework or page builder but a composable architecture for content-driven systems. |
| **Core (Kernel)** | The trusted part of WhisperCMS: domain, application services, event bus, and extension host. It hosts extensions, including their agents, and contains no agents of its own. |
| **Zero-Cost Abstractions** | A design rule stating that abstractions are only acceptable if they add negligible runtime, memory, or security cost compared to a direct implementation. |
| **Priority Model** | The guiding hierarchy for all design decisions: **1) Safety → 2) Performance → 3) User Experience → 4) Developer Experience**. No lower priority may override a higher one. |
| **Hexagonal Architecture** | Also known as Ports & Adapters; separates domain logic from infrastructure and user interfaces, enabling safe, testable, and evolvable boundaries. |
| **Domain Layer** | The inner layer defining core business rules, content models, and policies, independent of delivery or infrastructure. |
| **Adapter Layer** | Interfaces connecting the domain to the outside world — includes web routes, CLI commands, plugins, and desktop UI interactions. |
| **Infrastructure Layer** | Provides persistence, network, filesystem, and runtime integrations (e.g., Git, SQLite, the WebAssembly runtime). |

## 12.2 Persistence and Data Terms

| Term | Definition |
| ---- | ---------- |
| **Git Repository** | Canonical system-of-record storing configuration, content, and extensions. Provides audit trails, branching, and rollback. |
| **SQLite / LibSQL** | Embedded transactional databases providing fast local caching and indexing for runtime operations. |
| **System-of-Record** | The authoritative data source — in WhisperCMS, always Git. No data is considered durable until committed. |
| **Runtime Cache** | The SQLite/LibSQL database a runtime builds from the Git repository. It can be rebuilt at any time and is never a system-of-record. |
| **Commit** | A verifiable change recorded in Git that captures a snapshot of content and configuration state. |
| **Branch** | A named timeline of commits (e.g., *main*, *staging*, *preview*) representing different environments or lifecycles. |
| **Configuration Files** | Human-readable files defining instance behavior and extension state: local instance settings and the site configuration. |

## 12.3 Execution and Runtime Concepts

| Term | Definition |
| ---- | ---------- |
| **Server Runtime** | The deployed instance that hosts the ingress controller, web server, and extension sandboxes to serve public content. |
| **Desktop Runtime** | The desktop admin application for local-first configuration, content management, and publishing via Git. |
| **CLI** | Command-line interface for administration, initialization, and maintenance tasks. |
| **Ingress Controller** | Edge layer validating HTTP requests before they reach the web server; enforces rate limits, allowed methods, and safety checks. |
| **Web Server** | HTTP server routing requests to Theme handlers and triggering event dispatch to Plugins. |
| **Startup Flow** | Deterministic initialization sequence: read configuration → clone Git repo → populate SQLite → register extensions → start server. |
| **Delivery Flow** | Request-handling lifecycle: ingress validation → theme route match → plugin events → template rendering → response streaming. |
| **Request/Response Cycle** | The response-time-sensitive handling of a single visitor request, from ingress to the completed response. No model interaction takes place within it. |
| **Request Path** | The code that executes within the request/response cycle, including the plugin and theme handlers invoked for a request. |
| **Sandbox** | Isolated execution context for untrusted plugin or theme code, provided by WebAssembly. |
| **WebAssembly (WASM)** | A portable binary format executed in a sandbox with isolated memory and no ambient access to the host. WhisperCMS uses it to isolate all extension code. |
| **WebAssembly Module** | The compiled unit containing an extension's executable logic. |
| **Host Interface** | A function the core exposes to extension modules across the sandbox boundary. Each is available only with the corresponding capability. |
| **Execution Budget** | Host-enforced limits on the memory and execution time of an extension invocation. |

## 12.4 Extensions and Event System

| Term | Definition |
| ---- | ---------- |
| **Extension** | External module extending or modifying system behavior — either a Plugin (logic) or Theme (presentation). Delivered as a WebAssembly module with a manifest. |
| **Plugin** | An extension that processes content or alters logic by subscribing to structured events through the Event Bus. Plugins propose changes; they do not write responses. |
| **Theme** | An extension controlling presentation, routing, and template rendering. Themes cannot change core logic. |
| **Extension Host** | The part of the core managing sandbox lifecycle, capability enforcement, communication with extensions, and agent hosting. |
| **Capability** | A declared permission allowing limited access (e.g., filesystem read, HTTP fetch, model access). Managed through manifest and sandbox policy. |
| **Manifest** | A metadata file describing extension type, capabilities, dependencies, version compatibility, event subscriptions or routes, and agents. |
| **Event Bus** | The central mechanism for communication between core and extensions, carrying typed events and commands. |
| **Event Type** | One of the standardized event categories: Request, Content, Response, or System. |
| **Handler** | Extension code invoked by the host for an event (plugins) or a route (themes). |
| **Proposal** | A change a plugin suggests for the response (status, header, or transform). The theme decides whether it is applied. |

## 12.5 Agents and Models

| Term | Definition |
| ---- | ---------- |
| **Agent** | Extension logic that carries out a task by interacting with a model and then acting through the capabilities granted to its extension. |
| **Agentic Extension** | An extension whose manifest declares one or more agents. It is subject to the same isolation and capability rules as any other extension. |
| **Agent Task** | A single execution of an agent, run by the core outside the request/response cycle. |
| **Agent Runtime** | The part of the extension host that schedules and supervises agent tasks. |
| **Model** | An AI model an agent interacts with. External to the core and optional. |
| **Model Gateway** | The only route from an agent to a model. It applies capability, policy, credential, and usage controls and is not available on the request path. |
| **Model-Free Request Path** | The invariant that no model interaction takes place within the request/response cycle. |

## 12.6 Security and Policy Concepts

| Term | Definition |
| ---- | ---------- |
| **Policy Engine** | Component providing declarative authorization evaluation (policy-as-code). |
| **Secrets Store** | Component handling encryption, key storage, and secret distribution to trusted components. |
| **Policy** | A declarative rule controlling what identities can perform which actions under which conditions. |
| **Identity** | A verified actor — admin user, system process, or extension instance. |
| **Authorization** | The process of verifying whether an identity may perform an action, enforced by the policy engine. |
| **Ingress Boundary** | Network layer boundary that filters and validates all external requests. |
| **Extension Boundary** | Sandbox boundary ensuring no untrusted code escapes its declared capability scope. |

## 12.7 User and Workflow Concepts

| Term | Definition |
| ---- | ---------- |
| **Administrator** | Trusted user managing configuration, themes, and plugins through the desktop admin console. |
| **Site Visitor** | End-user accessing published web content from the server. |
| **Admin Console** | Desktop UI providing configuration, plugin management, and theme control. |
| **Marketplace** | Optional external Git repository indexing publicly available extensions. |
| **Local-First** | Design approach prioritizing offline functionality with deferred Git synchronization. |
| **Preview Branch** | Temporary Git branch used to test configuration before publishing to main. |

## 12.8 Observability and Maintenance Terms

| Term | Definition |
| ---- | ---------- |
| **Tracing** | Structured logging and span tracking mechanism providing runtime observability. |
| **Span** | A timed unit of work recorded for performance or debugging analysis. |
| **Telemetry** | Aggregated metrics (requests, latency, extension duration, agent tasks) collected from tracing layers. |
| **Typed Error** | An error carrying its type and context, used for all error propagation. |
| **Circuit Breaker** | Mechanism that stops calls to a failing external dependency to prevent cascading failures. |
| **Audit Trail** | Historical record of all state changes via Git commits and logs. |

## 12.9 Architectural Boundaries

| Boundary | Description |
| -------- | ----------- |
| **Git Boundary** | Separates admin and server runtimes; all synchronization occurs through Git commits, never direct API calls. |
| **Ingress Boundary** | Separates external HTTP world from the trusted server runtime. |
| **Extension Boundary** | Isolates untrusted plugin and theme execution in WebAssembly sandboxes. |
| **Model Boundary** | Separates models from the system; crossed only by agent tasks through the model gateway. |
| **Desktop Boundary** | Enforces separation between the admin UI and the trusted backend. |
| **Secret Boundary** | Restricts sensitive data (keys, tokens) to trusted components only. |

## 12.10 Acronyms and Abbreviations

| Acronym | Meaning |
| ------- | ------- |
| **CMS** | Content Management System |
| **DX** | Developer Experience |
| **UX** | User Experience |
| **I18N / L10N** | Internationalization / Localization |
| **WASM** | WebAssembly |
| **AI** | Artificial Intelligence |
| **CLI** | Command-Line Interface |
| **API** | Application Programming Interface |
| **TOML** | Tom’s Obvious, Minimal Language (configuration format) |
| **YAML** | Yet Another Markup Language |
| **JSON** | JavaScript Object Notation |
| **HTTP** | HyperText Transfer Protocol |

## 12.11 Summary
**Summary:**
The glossary consolidates WhisperCMS terminology across architecture, implementation, and user domains.
Consistent use of these terms ensures clarity in design discussions, documentation, and code reviews.

**Result:**
A unified vocabulary that reinforces WhisperCMS’s identity as a *secure, deterministic, and extensible content engine* built around explicit boundaries and verifiable behavior.
