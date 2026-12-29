# 04 Solution Strategy
## 4.1 Architectural Pattern and Core Philosophy
**Summary:** WhisperCMS applies Clean Architecture — one crate per concentric circle, with hexagonal ports at the boundaries — to isolate domain logic from delivery and infrastructure.

WhisperCMS is architected as a **content engine**, not a framework.
Its workspace is layered as concentric circles, each a crate or group of crates, with source-code dependencies pointing inward only:
- **`domain`** — entities, value objects, and domain rules; pure, with no I/O, async runtime, framework, or storage-engine crates.
- **`application`** — use cases, plus the ports (traits) they need from the outside world, such as `SiteRepository`, `IndexStore`, `Sandbox`, and `Metrics`.
- **Adapters** — one crate per external concern (for example `adapter-git`, `adapter-index`, `adapter-signing`, `adapter-wasm`, `adapter-sandbox`, `adapter-http`, `adapter-ops`, and later `adapter-models`, feature 68), each implementing ports from `application`. Adapters never depend on each other. Stateful runtime services — the extension host, the template engine, and the agent runtime — are **runtime adapters** implementing application ports; the model gateway (`adapter-models`) and the policy engine are outbound adapters. The event bus stays in the core: typed events, request phases, and dispatch order are pure rules in `domain`, and `EventBus` in `application` runs the handlers through the `Sandbox` port (AD-081).
- **Binaries** — composition roots, the only place where concrete adapters are chosen and wired together (server, admin clients, CLI).
- **`testkit`** — in-memory fakes of the ports and their conformance suites, used by other crates only as a dev-dependency (AD-035).

What this section says of parts that are not built yet is the plan for them; [5.1](05_building_block_view.md#planned-parts) lists them with their features.

This separation enables:
- Containment of untrusted extension code (plugins and themes),
- Parallel evolution of delivery platforms (server, admin clients, CLI),
- Infrastructure independence — replacing databases or web frameworks without core changes.

The guiding philosophy: *extensibility without risk, and power without compromise.*

## 4.2 Priority-Driven Design Strategy
**Summary:** System behavior and trade-offs follow non-negotiable priorities: Safety → Performance → UX → DX, enforced by zero-cost abstractions.

1. **Safety:** No feature may widen trust boundaries or compromise data integrity.
   - Extensions run in sandboxed contexts (WebAssembly).
   - Git commits form immutable audit trails.
   - No global mutable state or dynamic code injection.
   - Safe Rust only: `unsafe` is forbidden except where no safe alternative exists.

2. **Performance:** Responsiveness is achieved through zero-cost abstractions.
   - Rust’s ownership model and predictable memory layout guarantee low overhead.
   - Embedded data stores — a derived content index and an authoritative operational store — provide fast local reads and operational state; Git remains the canonical record for content and configuration.
   - Ports are consumed through static dispatch (generics), resolved at compile time.
   - Async I/O and streaming transformations prevent latency amplification.

3. **User Experience (UX):** Predictable, local-first workflows.
   - Native admin clients on macOS, Windows, Linux, Android, iOS, and iPadOS mirror WordPress familiarity without hidden coupling.
   - Workflows: configure → edit → preview → publish — no implicit network dependencies.

4. **Developer Experience (DX):** Explicit, typed APIs with safe extension points.
   - Proven crates over hand-written infrastructure.
   - Tests verify contracts (public traits and signatures), so implementations can be refactored freely.
   - Extension authors start from the extension SDK: typed handlers, a manifest generated from the code, and a local test harness, in Rust or AssemblyScript (AD-087).

> **Cross-cutting rule:** Zero-Cost Abstractions — no generalization or layer is accepted if it adds runtime, memory, or security cost beyond a direct implementation.

## 4.3 Technology Strategy
**Summary:** Rust and its ecosystem are chosen for type safety, performance, and isolation; all technologies adhere to the zero-cost constraint.

### Language Selection
WhisperCMS is implemented in **Rust** because it uniquely aligns with the system’s safety-first mandate and zero-cost abstraction constraint. Rust’s ownership and borrowing model enforces memory safety and eliminates entire classes of vulnerabilities such as buffer overflows and use-after-free, allowing WhisperCMS to fail closed without relying on garbage collectors or runtime checks. Its strong type system and trait-based generics enable expressive APIs that can be audited at compile time, ensuring extension authors cannot bypass sandbox boundaries. At the same time, Rust’s performance is on par with C and C++, giving predictable low-latency execution paths while still maintaining concurrency via async and actor models without data races. Rust’s ecosystem — with mature libraries for async runtimes, structured error handling, and supervision trees — provides the building blocks needed for safe, actorized concurrency without runtime overhead. Choosing Rust also improves developer experience by providing deterministic builds, strong compiler guarantees, and a rapidly growing ecosystem of crates, while aligning with long-term maintainability and cross-platform portability. In short, Rust allows WhisperCMS to honor Safety, Performance, DX, and UX simultaneously under the uncompromising constraint of Zero-Cost Abstractions.

Languages traditionally used in CMS ecosystems were explicitly evaluated and rejected because they could not meet WhisperCMS’s priorities under the Zero-Cost Abstraction constraint. **PHP**, while historically dominant in CMSs like WordPress, was excluded due to its weak type system, runtime error handling, and reliance on mutable global state, all of which violate the safety-first mandate and prevent strict sandboxing. **Python** was dismissed because its interpreter and garbage collector impose unavoidable runtime overhead and nondeterministic pauses, undermining predictable budgets and low-latency guarantees, even though it excels at developer ergonomics. **Java** was rejected despite its mature ecosystem because the JVM adds unavoidable runtime cost, garbage collection latencies, and deployment complexity; its object-oriented model encourages inheritance hierarchies that run counter to WhisperCMS’s preference for lightweight functional and actor-oriented designs. **Go** was considered more seriously, but ultimately fell short: while it delivers simplicity and strong concurrency primitives, its garbage collector and lack of generics until recently made it impossible to guarantee zero-cost abstractions and fine-grained resource budget enforcement. In contrast, **Rust uniquely offers memory safety without garbage collection, predictable performance without hidden runtime costs, and compile-time enforcement of invariants that align perfectly with WhisperCMS’s safety and sandboxing requirements**.

### How Rust Is Used
WhisperCMS uses a deliberate subset of Rust so that the language's guarantees hold everywhere:
- **Safe Rust:** `unsafe` code opts out of the guarantees that motivated the choice of Rust. It is forbidden in every crate except those on a reviewed allowlist, and never permitted in `domain` or `application`.
- **Functional style:** domain and application logic are pure functions over immutable data ("functional core, imperative shell"); side effects live in adapters. Types make illegal states unrepresentable, and functions are total — failure is a `Result`, never a panic.
- **Static dispatch:** ports are consumed through generics resolved at compile time; `dyn` is reserved for cases where static dispatch is impossible, such as extension instances loaded at runtime.
- **Proven crates:** infrastructure (serialization, HTTP, async runtime, storage engines, Git access, parsing, logging) comes from de-facto standard or well-maintained crates rather than being rewritten.

## Git: Distributed Version Control
WhisperCMS uses Git as its canonical source of truth for all configuration, content, and versioned state. Every site instance is backed by a dedicated Git repository that serves as the synchronization and audit boundary between administrators, extensions, and runtime components. Within this context, Git provides immutable version history, branch-based isolation (e.g., main for production, staging for pre-production review, preview for draft changes), and a uniform transport for configuration changes.

The system leverages Git not merely as a developer tool but as a distributed content ledger: each commit represents a deterministic snapshot of the system’s state, ensuring traceability, reversibility, and verifiability across environments. Git therefore defines the outer boundary of the system’s persistence domain—no data mutation is considered durable until it is persisted to and verifiably recorded in the corresponding Git branch.

## Embedded Data Stores: Local Performant Persistence
Alongside Git, WhisperCMS keeps embedded data stores — never a separately operated database service. Every store is classified as exactly one of:
- **Derived:** fully rebuildable from the Git repository; a disposable cache that is never backed up. The **content index**, used for site indexing, queries, and search, is derived, and a `rebuild-index` command recreates it from Git.
- **Authoritative:** holds data that cannot be rebuilt from Git and is therefore backed up, with tested restores. The **operational store**, held by servers and not by admin clients, holds change proposals, decisions, the audit log, visitor personal data, and operational settings. The **extension data store** holds host-provided per-extension data.

An authoritative store holds data of the site, in one environment, or of one server, never both (AD-175). How many servers a site has, and how their stores are shared or replicated, is the operator's concern (AD-174).

Each store is owned by one adapter crate and reached only through ports, so the storage engine never leaks into the domain. Engines are chosen per store, in the plan of the feature that introduces it, according to the store's access pattern — for example, a full-text search engine for the content index and an embedded transactional engine for the operational store. Data derivable from Git is never the source of truth in an authoritative store.

## Platform Strategy
- **Server (the live CMS):** macOS, Windows, and Linux.
- **Administration and authoring:** macOS, Windows, Linux, Android, iOS, and iPadOS, all with the same local-first workflow.

`domain` and `application` are platform-independent and compile for every target; platform-specific code lives only in adapters and binaries. Each component respects the execution rules of its platform — on iOS and iPadOS, which prohibit JIT compilation, the extension sandbox in the admin client runs without a JIT. The server uses the same interpreter, so an extension behaves alike everywhere, and no platform needs code that is made while it runs (AD-077).

## 4.4 Runtime Architecture and Interaction Strategy
**Summary:** Both server and admin client runtimes follow deterministic startup flows and strictly mediated communication paths.

### **Server Runtime**
1. Read local instance settings, then open or clone the Git repository, verify its integrity, and verify that every commit after the instance's trusted commit is validly signed by a signer its parent's policy authorizes for the paths it changes (AD-049).
2. Load and validate the site configuration (once; a running instance never changes its configuration).
3. Check every extension package, its publisher's signature first of all (AD-073), compile a theme's templates (AD-086), compare what it requests with what the policy grants, and try it once in the sandbox; one that fails is left out.
4. Ingest content into the content index, then register the plugins and themes that passed.
5. Mount theme page routes and plugin endpoint routes.
6. Start ingress controller and web server.
7. Serve requests through the delivery pipeline.

**Key property:** Plugins and themes interact only via the event bus — no direct access to core or filesystem.

**Updates:** a verified commit that changes only content is taken up by the running instance, as a whole and between two requests (AD-160, AD-161). One that changes configuration, extensions, or policies is applied by making a second instance of that commit in the same process, trying it, and exchanging it for the present one (blue-green; AD-167 to AD-172).

### **Admin Client Runtime**
1. Initialize or connect to a local Git repo.
2. Load or prompt for configuration.
3. Present administrative console.

Admin clients may reload their local preview sandbox when the administrator changes extensions or configuration; the startup-only rules govern servers.

Admin clients are **local-first** and offline-capable on every supported platform; Git provides synchronization and audit history.

## 4.5 Extensibility Strategy
**Summary:** Plugins and themes extend functionality within hard safety boundaries using event-driven contracts.

WhisperCMS supports two extension types:
- **Plugins** – change behavior: they answer events with response proposals and may declare endpoint routes of their own (for example webhooks and callbacks).
- **Themes** – own the site's page routes, request handling (including form submissions), and presentation.

Boundaries are strictly enforced:
- Plugins cannot modify presentation.
- No extension writes anything directly. A persistent change — from a plugin, a theme handling visitor input, or an agent — is a **change proposal** that the core decides through the policy engine: applied automatically, held for human approval, or rejected; a change proposal no policy covers waits for a human.
- Extensions communicate only via structured events and declared capabilities.
- Extension packages are signed by their publisher and verified on install and on every load.
- Capabilities such as outbound network access, per-extension data storage, and media providers are offered as host services behind explicit grants; features such as email and media handling are therefore extensions, not core functions.
- A theme's templates are written in a template language that the host owns and the manifest names (`jinja`), and rendered by the host's template engine, never by the theme's module (AD-084). Every output is escaped for its place in the HTML, and places where no escaping is safe are refused when the theme is checked (AD-085).

Authors enter through the **extension SDK**, one per language, Rust and AssemblyScript to begin with, with the same events and commands (AD-087):
- A plugin is ordinary functions with typed data, one for each event it handles, registered by name; no author handles memory addresses, event numbers, or JSON, and no handler can be registered for an event that does not exist.
- `whisper extension new`, `build`, and `test` start, build, and test a plugin in either language. The build writes the manifest from the code: its events from the handlers, its capabilities from the module's imports (AD-088). The harness runs the plugin through the server's own check, sandbox, invocation, and budgets, with test files that do not depend on the language (AD-089).
- The SDK runs inside the plugin's sandbox and gets no capability that the host interface does not give. The build never signs; a plugin built with the SDK is checked, signed, and granted like any other.
- Until the first release, the SDKs are used from the repository by its Git address (AD-090).

## 4.6 Data and Persistence Strategy
**Summary:** Git is the version-controlled system-of-record for content and configuration; classified embedded stores provide fast local reads and operational state.

- **Git:** Canonical source for configuration, content, and extension state.
  - Branches represent environments (e.g., `main`, `staging`, `preview`), plus a review branch for change-proposal review.
  - Visitor personal data never enters Git; it stays in the operational store, referenced by pseudonymous identifiers.
  - Commits provide traceability, rollback, and verification.
- **Content index (derived):** Local query and search engine, rebuildable from Git at any time.
- **Operational store (authoritative):** Change proposals, decisions, audit log, visitor personal data, and operational settings; held by servers, backed up and restore-tested.
- **Extension data store (authoritative):** Host-provided per-extension data, written only through change proposals decided by policy.
- **Review branch:** Carries pending change proposals and their decisions between servers and admin clients; never served.
- **Layered design:** Combines Git’s auditability with fast local stores — ensuring both global consistency and local determinism.

## 4.7 Security and Policy Strategy
**Summary:** Safety is enforced architecturally through sandboxing, policy engines, and cryptographic integrity.

- **Sandboxed Execution:** isolates plugin logic; extensions cannot access unsafe APIs.
- **Signed Inputs:** extension packages and Git commits are signature-verified before a server loads or serves them; an unauthorized commit is refused and the last verified commit keeps serving.
- **Authorization:** provides declarative, policy-based access control.
- **Secrets Management:** isolates credentials and environment secrets.
- **Integrity and Auditing:** Git’s commit graph ensures non-repudiation and deterministic recovery.
- **Event Isolation:** All plugin communication occurs via typed events. Untrusted code runs only inside the sandbox and is invoked through the event bus; core code never calls it inline, including on the request path.

## 4.8 Evolution and Sustainability Strategy
**Summary:** Domain and infrastructure are decoupled to allow future evolution without violating safety or performance.

Because of the layered crate structure:
- Domain logic remains independent of transport, storage, or UI layers.
- Components can evolve individually (e.g., replacing a data store's engine behind its port).
- New delivery channels (e.g., a headless API) can be added as adapters.
- Strong typing, static analysis, and contract tests covering 100 % of the code ensure long-term maintainability.

Rust’s stable ecosystem and compile-time guarantees provide sustainability for years to come.

## 4.9 Summary
WhisperCMS’s solution strategy integrates:
- A **Clean Architecture** of crates with hexagonal ports and strong isolation boundaries.
- A **priority hierarchy**: Safety → Performance → UX → DX.
- A **zero-cost abstraction** rule across all components.
- **Git-based immutability** and **safe, functional Rust** for determinism.
- **Cross-platform reach:** server on three desktop OSes, administration on six desktop and mobile OSes.
- **Sandboxed, event-driven extensions** for controlled extensibility.
- Deterministic flows and policies ensuring both trust and speed.

**Result:**
A modern CMS engine that is verifiable, extensible, and performant — without the compromises of legacy systems.
