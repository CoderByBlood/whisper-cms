# 08 Cross-Cutting Concepts
## 8.1 Overview
**Summary:** WhisperCMS applies explicit, system-wide concepts to ensure safety, performance, determinism, and extensibility.

Crosscutting concepts are consistent patterns implemented across all system layers — server, desktop, and extension environments.
They reinforce WhisperCMS’s priorities: **Safety → Performance → UX → DX**, governed by the **Zero-Cost Abstractions** rule.

Concepts are described by mechanism. Technology selections are recorded in sections 04 and 09.

## 8.2 Safety and Isolation
**Summary:** Safety is enforced through process, capability, and trust boundaries.

- **Sandboxed Extensions:**
  - All plugins and themes execute as WebAssembly modules inside sandboxes hosted by the core.
  - A module has no ambient authority: no filesystem, network, or environment access without a declared and granted capability.
  - Each instance has isolated, bounded memory and a bounded execution time.
  - Capabilities validated at load time and logged for audit.

- **Model Isolation:**
  - Models are reached only through the model gateway, only by agent tasks.
  - The request/response cycle has no access to the model gateway.
  - Model output is untrusted data.

- **Ingress Safety:**
  - The ingress controller validates every external request (method, headers, CORS, rate limits).
  - Rejects unsafe input before it reaches web server routes.

- **Policy Enforcement:**
  - The policy engine evaluates authorization policies declaratively before any privileged action.
  - Fine-grained roles for admin, system, and extension identities.

- **Secret Management:**
  - Encrypted secret storage, isolated per environment.
  - Secrets never exposed to extension contexts, including model credentials.

- **Deterministic Execution:**
  - No native dynamic linking or runtime reflection; extension modules are loaded only at startup.
  - All request-handling paths reproducible from versioned configuration and content.

## 8.3 Performance and Zero-Cost Abstractions
**Summary:** Every abstraction must add negligible runtime, memory, or security overhead.

- **Language Choice:** Rust guarantees predictable performance without garbage collection.
- **Async and Streaming I/O:** Non-blocking request handling and streaming transformations.
- **Pay-for-What-You-Use:** Optional features compiled conditionally; unused modules incur no cost. With no agentic extension installed, the agent runtime and model gateway impose near-zero overhead.
- **Sandbox Boundary Cost:**
  - Modules are validated and prepared at startup, so per-request work is limited to running handlers.
  - Extensions exchange small typed values and descriptors with the host; bulk and streaming work stays in the host.
  - The cost of crossing the boundary is measured against the latency targets in section 10.
- **Model-Free Request Path:** Model interaction is the slowest and least predictable work in the system, so it is kept out of the request/response cycle entirely.
- **Local Reasoning:** Functions and abstractions are small, explicit, and testable in isolation.
- **Benchmark Verification:** Profiling and load tests confirm near-zero abstraction tax before merges.

## 8.4 Configuration and Environment
**Summary:** Configuration is explicit, versioned, and human-readable.

- **Primary Config Files:** local instance settings and a site configuration per site instance, in human-readable formats.
- **Version Control:** Site configuration stored and versioned via Git.
- **Hierarchical Overrides:** Local overrides validated and merged deterministically.
- **Immutable Startup:** Configurations loaded once on startup; runtime changes require commit + restart.
- **Cross-Environment Consistency:** Git branches separate staging, preview, and production states.

## 8.5 Persistence and Data Integrity
**Summary:** Git provides immutability, SQLite provides performance.

- **Dual Persistence Model:**
  - **Git:** canonical system-of-record, audit trail, and deployment channel.
  - **SQLite / LibSQL:** runtime transactional cache for reads and queries.

- **Synchronization:**
  - Admin commits changes locally → pushed to remote Git → server pulls and rebuilds cache.
  - No direct remote database writes.

- **Data Validation:**
  - Schema-checked parsing of front matter, content, and configuration.
  - Invalid data rejected before persistence.

- **Durability Guarantees:**
  - Git commits atomic and cryptographically signed.
  - SQLite transactions ACID-compliant.

- **Agent-Originated Changes:**
  - Validated by the core like any other change, and durable only once recorded in Git.
  - Attributed to the extension identity that produced them.

## 8.6 Eventing and Messaging
**Summary:** Event-driven communication decouples core, plugins, and themes.

- **Event Bus:** Routes typed events and commands between the core and extensions.
- **Event Types:** request, content, response, and system events.
- **Dispatch Model:**
  - Core emits typed events.
  - Extensions declare their subscriptions in their manifests; subscriptions are registered at startup.
  - The extension host invokes each subscribed handler inside its sandbox.
  - Plugins answer with proposals; themes answer with render and write commands.
- **Two Execution Contexts:**
  - Request, content, and response events dispatched for a visitor request are handled on the request path.
  - Agent tasks are triggered by events and commands outside the request path.
- **Safety:**
  - Handler timeouts and resource limits enforced by the host.
  - Event order deterministic; phase rules prevent re-entrant dispatch and feedback loops.
- **Transparency:**
  - All events logged for observability via tracing.

## 8.7 Extensibility and Plugins/Themes
**Summary:** Extensibility is strictly bounded and declarative.

- **Extension Types:**
  - **Plugins:** augment behavior, workflows, or content transformations.
  - **Themes:** define presentation and routing.

- **Packaging:** Each extension is a package containing a manifest, a WebAssembly module, and, for themes, templates and static assets.

- **Manifest-Driven:** Each extension declares:
  - Capabilities (filesystem, network, config access, model access).
  - Version compatibility and required host interfaces.
  - Configuration schema.
  - Event subscriptions or routes.
  - Agents, if any.

- **Lifecycle:**
  1. Installed via Git or marketplace.
  2. Verified and loaded at startup.
  3. Executed through event subscriptions and, for agents, agent tasks.
  4. Disabled or removed via Git commit.

- **Hot-Reload Isolation:** Restart required for activation; prevents live-mutation of running code.

## 8.8 Agents and Model Interaction
**Summary:** The core hosts agents that belong to extensions. Model interaction is confined to agent tasks and never enters the request/response cycle.

- **Agentic Extensions:** An extension that declares agents. Agents are extension code: same module, same sandbox, same capability rules, no additional trust.
- **Hosting, Not Intelligence:** The core schedules agent tasks, mediates model access, and enforces limits. It contains no agents and no AI features of its own.
- **Model-Free Request Path:**
  - Request-path handlers cannot reach the model gateway.
  - No request waits for an agent task.
- **Model Access:**
  - Only through the model gateway.
  - Requires a model capability, declared per agent and granted explicitly.
  - Subject to policy, usage limits, and credentials the extension never sees.
- **Results:**
  - Agents act only by issuing typed commands, which the core validates against schema and policy.
  - Durable results are recorded in Git and reach the request path through normal ingestion.
- **Determinism:** Model output is not deterministic. Delivery stays deterministic because it depends only on committed state: an agent result affects the served site only after it has been recorded in Git.
- **Budgets:** Agent tasks run under their own limits on execution and model usage, separate from request-path budgets.
- **Optionality:** No model is required to run WhisperCMS. Without one, agent tasks cannot complete and everything else works unchanged.

## 8.9 Authentication, Authorization, and Identity
**Summary:** Layered identity model separates system, admin, and extension scopes.

| Identity Type | Description |
| ------------- | ----------- |
| **System Identity** | Internal processes (server, CLI) using local credentials. |
| **Admin Identity** | Desktop users authenticated via local OS or Git credentials. |
| **Extension Identity** | Capability-scoped, non-persistent identities within sandbox. Agents act under the identity of their extension. |

- **Authorization Engine:** The policy engine evaluates policies for every sensitive operation, including model access.
- **Attribution:** Every commit and every model interaction is attributable to an identity.

## 8.10 Observability, Logging, and Telemetry
**Summary:** Observability is built into the core runtime via tracing.

- **Tracing Layers:** Correlate spans across ingress, event, extension, and persistence layers.
- **Structured Logs:** Every operation emits structured logs for analysis.
- **Metrics:** Built-in counters for request latency, event processing time, sandbox invocations, agent tasks, and model usage.
- **Agent Traces:** Each agent task records its trigger, model interactions, commands issued, and outcome.
- **Debug Mode:** Extended instrumentation with source-linked spans for developers.
- **Crash Safety:** Uncaught errors converted to structured error reports and stored in logs.

## 8.11 Error Handling and Resilience
**Summary:** Faults are isolated and contained to preserve uptime.

- **Error Typing:** Typed, contextual errors.
- **Circuit Breaking:** Protects external calls, including Git remotes and model endpoints.
- **Retry Policies:** deterministic retry with exponential backoff for transient Git or I/O errors.
- **Containment:** Extension failures logged and quarantined; core continues unaffected. A sandbox fault or exhausted budget ends only that invocation.
- **Agent Failures:** A failed or slow agent task, or an unavailable model, has no effect on content delivery.
- **Graceful Shutdown:** Interrupt signals cause controlled teardown and sync before exit.

## 8.12 Versioning and Evolution
**Summary:** All change is explicit and traceable through Git.

- **Git Commits:** Represent atomic state transitions.
- **Schema Stability:** Content models versioned through migrations, never implicit changes.
- **Extension Compatibility:** Semantic versioning enforced at load time, including the version of the host interfaces a module requires.
- **Upgrade Path:** CLI tools validate and upgrade configuration schemas safely.
- **Backward Compatibility:** Maintained at the host interface boundary; adapters bridge older extension versions.

## 8.13 Internationalization (L10N/I18N)
**Summary:** WhisperCMS is locale-neutral at its core.

- **Core Independence:** No built-in multilingual assumption.
- **Optional Support:** Provided through themes or extensions.
- **Storage:** Content stored in UTF-8, no locale-specific transformations.
- **Future Consideration:** Internationalization handled as a higher-level plugin capability.

## 8.14 Testing and Verification
**Summary:** Determinism allows exhaustive testing and reproducibility.

- **Unit Tests:** Validate domain logic and event semantics.
- **Integration Tests:** Simulate full startup + delivery flows in isolated environments.
- **Property-Based Tests:** Verify determinism of content serialization and Git commits.
- **Security Tests:** Sandboxing boundaries fuzz-tested for isolation regressions.
- **Invariant Tests:** Verify that request-path handlers cannot reach the model gateway.
- **Benchmark Suites:** Ensure zero-cost abstraction claims hold under load, including the cost of the sandbox boundary.

## 8.15 Crosscutting Concept Summary
| Concept | Core Mechanism |
| ------- | -------------- |
| **Safety** | WebAssembly sandbox + policy engine |
| **Performance** | Async I/O + zero-cost abstractions + model-free request path |
| **Persistence** | Git + SQLite/LibSQL |
| **Eventing** | Typed event bus |
| **Extensibility** | Capability-based contracts, manifests, WebAssembly modules |
| **Agents** | Agent tasks outside the request path + model gateway |
| **Observability** | Tracing |
| **Error Handling** | Typed contextual errors |
| **Resilience** | Circuit breaking + retry |
| **Configuration** | Declarative, versioned in Git |
| **Security** | Secrets store + authorization policies |

## 8.16 Summary
**Summary:** Crosscutting concepts unify WhisperCMS’s architectural priorities through reproducible, type-safe mechanisms.

- Safety enforced at every layer.
- Performance ensured through zero-cost abstractions and a model-free request path.
- Extensibility achieved via sandboxed, event-driven design.
- Agent work hosted by the core and kept out of the request/response cycle.
- Determinism guaranteed by Git-based version control.
- Observability and resilience embedded in the runtime.

**Result:**
WhisperCMS behaves predictably, scales safely, and remains maintainable over time — a content engine engineered for integrity and longevity.
