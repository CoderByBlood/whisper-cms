# 08 Cross-Cutting Concepts
## 8.1 Overview
**Summary:** WhisperCMS applies explicit, system-wide concepts to ensure safety, performance, determinism, and extensibility.

Crosscutting concepts are consistent patterns implemented across all system layers — server, admin client, and extension environments.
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

- **Language Choice:** Safe Rust guarantees predictable performance without garbage collection.
- **Static Dispatch:** Ports are consumed through generics resolved at compile time; `dyn` is used only where static dispatch is impossible, and every use is on a reviewed allowlist.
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
**Summary:** Git provides immutability for content and configuration; classified embedded stores provide performance and operational state.

- **Layered Persistence Model:**
  - **Git:** canonical system-of-record for content, configuration, and extension state; audit trail and deployment channel.
  - **Derived stores:** fully rebuildable from Git, never backed up, deletable at any time. The content index is derived, and CI verifies that a `rebuild-index` from Git matches the incrementally maintained index.
  - **Authoritative stores:** hold data that cannot be rebuilt from Git. The operational store (proposals, approvals, audit log, operational settings) is authoritative, backed up, and restore-tested.

- **Store Rules:**
  - Each store is owned by one adapter crate and reached only through ports; its engine never leaks into inner crates.
  - Engines are embedded — never a separately operated database service — and chosen per store according to its access pattern.
  - No cross-store queries or transactions.
  - Authoritative stores use versioned, forward-only migrations and crash-safe durability; a derived store may apply a schema change by rebuilding from Git.
  - Data derivable from Git is never the source of truth in an authoritative store.

- **Synchronization:**
  - Admin commits changes locally → pushed to remote Git → server pulls and rebuilds cache.
  - No direct remote database writes.

- **Data Validation:**
  - Schema-checked parsing of front matter, content, and configuration.
  - Invalid data rejected before persistence.

- **Durability Guarantees:**
  - Git commits atomic and cryptographically signed.
  - Authoritative stores are crash-safe and backed up; derived stores are recoverable by rebuilding from Git.

- **Agent-Originated Changes:**
  - Arrive only as change proposals, validated by the core and recorded in the operational store.
  - Applied only after approval — human approval by default — and durable only once recorded in Git.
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
  - Agents act only by submitting change proposals, which the core validates against schema and policy and records in the operational store.
  - Every proposal requires human approval unless an explicit, narrowly scoped, human-created policy approves it automatically; such approvals are logged. Agents cannot approve proposals, change approval policy, or widen their own permissions.
  - Durable results are recorded in Git and reach the request path through normal ingestion.
- **Determinism:** Model output is not deterministic. Delivery stays deterministic because it depends only on committed state: an agent result affects the served site only after it has been recorded in Git.
- **Budgets:** Agent tasks run under their own limits on execution and model usage, separate from request-path budgets.
- **Optionality:** No model is required to run WhisperCMS. Without one, agent tasks cannot complete and everything else works unchanged.

## 8.9 Authentication, Authorization, and Identity
**Summary:** Layered identity model separates system, admin, and extension scopes.

| Identity Type | Description |
| ------------- | ----------- |
| **System Identity** | Internal processes (server, CLI) using local credentials. |
| **Admin Identity** | Admin client users on desktop or mobile, authenticated via local OS or device credentials or Git credentials. |
| **Extension Identity** | Capability-scoped, non-persistent identities within sandbox. Agents act under the identity of their extension. |

- **Authorization Engine:** The policy engine evaluates policies for every sensitive operation, including model access.
- **Attribution:** Every commit and every model interaction is attributable to an identity.

## 8.10 Observability, Logging, and Telemetry
**Summary:** Observability is built into the core runtime via tracing.

- **Tracing Layers:** Correlate spans across ingress, event, extension, and persistence layers.
- **Structured Logs:** Every operation emits structured logs for analysis.
- **Metrics:** Built-in counters for request latency, event processing time, sandbox invocations, agent tasks, and model usage.
- **Agent Traces:** Each agent task records its trigger, model interactions, proposals submitted, and outcome.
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
**Summary:** Tests verify contracts, not implementations, and cover 100 % of the code through those contracts.

- **Contracts:** A contract is a public trait or public function signature together with its documented behavior. The contracts of a binary are its CLI and HTTP interfaces. A refactor that keeps every contract intact never requires a test change.
- **Test Placement:** Tests live in each crate's `tests/` directory or in doctests; no test modules inside `src/`. Tests never reference private items or assert on internal call sequences.
- **Fakes and Conformance Suites:** Test doubles are fakes implementing port traits. Each port has a conformance suite that every implementation, including fakes, must pass.
- **Coverage:** 100 % of lines, regions, and functions, reached only through contract tests, merged across the platform matrix, with no exclusions. Code no contract can reach is removed. Scheduled mutation testing detects tests that cover code without asserting on it.
- **Contract Tests:** Validate domain logic and event semantics through public APIs.
- **Integration Tests:** Simulate full startup + delivery flows in isolated environments.
- **Property-Based Tests:** Verify determinism of content serialization and Git commits.
- **Security Tests:** Sandboxing boundaries fuzz-tested for isolation regressions.
- **Invariant Tests:** Verify that request-path handlers cannot reach the model gateway.
- **Benchmark Suites:** Ensure zero-cost abstraction claims hold under load, including the cost of the sandbox boundary.
- **Unsafe Verification:** The few allowlisted `unsafe` crates run under Miri.
- **Platform Matrix:** Every component is built and tested on each platform it runs on.

## 8.15 Code Conventions
**Summary:** WhisperCMS is written in safe, idiomatic, functional Rust.

- **Safe Rust:** `unsafe` is forbidden in every crate except a reviewed allowlist, and never permitted in `domain` or `application`. Each allowed use is minimal, documented with its safety invariants, and Miri-tested.
- **Functional Core, Imperative Shell:** Domain and application logic are pure functions over immutable data; side effects live in adapters behind ports.
- **Types as Guarantees:** Newtypes and enums make illegal states unrepresentable; input is parsed into validated types at the boundaries.
- **Total Functions:** Failure is returned as `Result` or `Option`. `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, and unchecked indexing are not used outside tests.
- **Idioms and Lints:** The Rust API Guidelines apply; Clippy's `all` and `pedantic` groups are denied, and every lint exception is scoped to one item with a stated reason.
- **Documentation:** Every public item documents its contract.
- **Proven Crates:** Infrastructure comes from de-facto standard or healthily maintained crates; each new dependency is justified in the feature plan.

## 8.16 Platform Portability
**Summary:** One portable core serves every supported platform.

- **Supported Platforms:** the server on macOS, Windows, and Linux; administration and authoring on macOS, Windows, Linux, Android, iOS, and iPadOS.
- **Portable Core:** `domain` and `application` compile for every target and contain no target-specific code. Platform differences live only in adapters and binaries.
- **Platform Rules:** Components honor each platform's execution rules; on iOS and iPadOS the extension sandbox runs without JIT compilation.
- **Verification:** A platform is supported only when CI builds and tests every component that runs on it, using devices, emulators, or simulators for mobile.

## 8.17 Crosscutting Concept Summary
| Concept | Core Mechanism |
| ------- | -------------- |
| **Safety** | WebAssembly sandbox + policy engine |
| **Performance** | Async I/O + zero-cost abstractions + model-free request path |
| **Persistence** | Git + classified embedded stores (derived content index, authoritative operational store) |
| **Eventing** | Typed event bus |
| **Extensibility** | Capability-based contracts, manifests, WebAssembly modules |
| **Agents** | Agent tasks outside the request path + model gateway |
| **Observability** | Tracing |
| **Error Handling** | Typed contextual errors |
| **Resilience** | Circuit breaking + retry |
| **Configuration** | Declarative, versioned in Git |
| **Security** | Secrets store + authorization policies |
| **Code** | Safe Rust, functional style, static dispatch |
| **Testing** | Contract tests with 100 % coverage |
| **Portability** | Platform-independent core + platform adapters |

## 8.18 Summary
**Summary:** Crosscutting concepts unify WhisperCMS’s architectural priorities through reproducible, type-safe mechanisms.

- Safety enforced at every layer.
- Performance ensured through zero-cost abstractions and a model-free request path.
- Extensibility achieved via sandboxed, event-driven design.
- Agent work hosted by the core and kept out of the request/response cycle.
- Determinism guaranteed by Git-based version control.
- Observability and resilience embedded in the runtime.
- Safe, functional Rust verified through contract tests with complete coverage.
- One portable core across server and admin platforms.

**Result:**
WhisperCMS behaves predictably, scales safely, and remains maintainable over time — a content engine engineered for integrity and longevity.
