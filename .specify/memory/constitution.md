# WhisperCMS Constitution

WhisperCMS is a content engine, not a framework or site builder: a system for modeling, storing,
and publishing structured content, and a safe runtime for extensions (plugins and themes). Its
mission is **to be the safest and fastest CMS, full stop.**

This constitution is distilled from the architecture documentation in `docs/arc42/`. Where this
document and arc42 disagree, this document governs and arc42 MUST be amended to match.

Each principle is a set of numbered rules. MUST rules are mandatory; SHOULD rules may be departed
from only with a justification recorded in the plan. Rules are cited as `<principle>.<rule>`,
e.g. `IV.3`. When principles pull in different directions, Principle VII decides.

## Core Principles

### I. Clean Architecture: One Crate per Circle, Ports at the Boundaries

1. The workspace MUST be layered as concentric circles, each a crate or group of crates:
   1. `domain`: entities, value objects, and domain rules. No I/O, no async runtime, no framework
      or storage-engine crates.
   2. `application`: use cases, plus the ports (traits) the use cases need from the outside
      world, e.g. `ContentRepository`, `IndexStore`, `Clock`.
   3. Adapters: one crate per external concern, e.g. `adapter-index`,
      `adapter-ops`, `adapter-git`, `adapter-http`, `adapter-models`. Each implements
      ports from `application`.
   4. Binaries (composition roots): the only place where concrete adapters are chosen and wired
      together.
   5. `testkit`: in-memory fakes of the port traits and their conformance suites (Principle XVI).
      It MAY depend on `domain` and `application`. Other crates MAY use it only as a
      dev-dependency; no crate's normal build depends on it.
2. Source-code dependencies MUST point inward only: an outer crate may depend on an inner one,
   never the reverse. `domain` MUST depend on no workspace crate; `application` MUST depend only
   on `domain`; adapters MUST NOT depend on each other. Dev-dependencies on `testkit` are the
   only exception.
3. Ports MUST follow hexagonal architecture: inner layers define the trait, outer layers implement
   it. Inner crates MUST NOT name an adapter type.
4. Ports and extension-facing interfaces MUST be strongly typed; string-keyed hooks MUST NOT be
   used where a typed contract suffices. Errors MUST be typed and contextual.

**Rationale:** Inward-only dependencies keep domain rules testable in isolation and let
infrastructure be replaced without touching the core.

**Enforcement:** A workspace dependency-graph test fails on any dependency edge not in the allowed
list, and on any I/O, async-runtime, framework, or storage-engine crate reachable from `domain` or
`application`.

### II. Static Dispatch by Default

1. Ports MUST be consumed through generic type parameters and trait bounds, resolved at compile
   time in the composition root. Async ports MUST use native `async fn` in traits.
2. `dyn Trait` and trait objects MUST NOT be used unless static dispatch is impossible: truly
   heterogeneous runtime collections, plugin/component instances loaded at runtime, or type
   erasure required by an external crate's API.
3. Every use of `dyn` MUST carry a comment stating why static dispatch is not possible, and the
   plan MUST list it. Avoiding verbose generics or long compile times is not a valid reason.

**Rationale:** Static dispatch is the zero-cost default (Principle VIII); dynamic dispatch is a
cost that must be earned.

**Enforcement:** CI fails on `dyn` in workspace code unless that line is on an allowlist file
reviewed in the pull request.

### III. Use Proven Crates; Don't Rewrite What Exists

1. Before writing infrastructure code (serialization, HTTP, async runtime, SQL access,
   migrations, hashing, git access, parsing, retries, logging), the plan MUST name an existing
   crate or justify writing it.
2. Crate selection MUST follow this preference order: de-facto standard crates (e.g. `serde`,
   `tokio`, `tracing`, `thiserror`) > widely used, actively maintained crates > writing our own.
3. A crate is healthily maintained only if it has: a release or meaningful commit in the last 24
   months; more than one maintainer or organisational backing; no unresolved RustSec advisories;
   documentation; and a licence on the allowlist.
4. Every new dependency MUST be recorded in the plan with the reason for choosing it. Abandoned or
   single-purpose micro-crates MUST receive explicit approval.

**Rationale:** Mature crates carry years of fixes we would otherwise have to rediscover, while a
deliberate selection bar limits supply-chain risk.

**Enforcement:** Dependency policy checks cover advisories, licences, bans, and duplicate versions;
the plan's dependency list is reviewed in the pull request.

### IV. Data Stores Are Classified as Derived or Authoritative

1. Every data store outside Git MUST be exactly one of:
   - **Derived:** fully rebuildable from the Git repository. A disposable cache, never backed up,
     and deletable whenever no running program uses it.
   - **Authoritative:** holds data that cannot be rebuilt. It MUST be backed up, and restores MUST
     be tested.
2. At minimum the system MUST have:
   - the **content index** (derived): site indexing and search. A `rebuild-index` command
     recreates it from Git.
   - the **operational store** (authoritative): what servers create (V.2), including the data of
     extensions, isolated per extension, what visitors send, visitor personal data, the audit log,
     and operational settings.
3. Data MUST NOT be written to a derived store unless it can be regenerated from Git. Data that
   can be derived from Git MUST NOT be stored as the source of truth in an authoritative store.
4. Each store MUST be owned by exactly one adapter crate and reached only through ports. The
   storage engine MUST NOT leak through the port; inner crates never name engine types.
   Cross-store queries and transactions MUST NOT be used.
5. Storage engines MUST be embedded (no separately operated database service) and selected per
   store under Principle III. Different stores MAY use different engines when their access
   patterns differ.
6. Authoritative stores MUST use versioned, forward-only schema migrations and crash-safe
   durability (e.g. write-ahead logging). A schema change to a derived store MAY be applied by
   rebuilding it from Git.
7. A new store, or a change of engine for an existing one, MUST have a plan entry stating its
   classification, engine and the reason for choosing it, owner crate, and backup or rebuild
   procedure.
8. Every authoritative store MUST state to whom its data belongs: to the **site**, in one
   environment (such as the audit log, visitor personal data, and the data of extensions), or to
   **one server** (such as its secrets and its notes of what it served and told last). Data of one
   server MUST NOT be kept in a store of the site.
9. How many servers a site runs on, where their stores are, how those are shared or replicated,
   and which servers run scheduled events and agent tasks is the operator's concern. The core MUST
   NOT prescribe any of it, and MUST NOT contain a primary server, forwarding between servers, or
   replication of stores.

**Rationale:** Knowing which data is disposable and which is irreplaceable makes backup, recovery,
and cache invalidation explicit, while leaving each engine choice to the plan that needs it.
Scaling out belongs to whoever runs the servers, with tools made for it; a scheme of our own would
decide for them and bring its own failures.

**Enforcement:** CI tests that a `rebuild-index` from Git matches the incrementally maintained
index; restore tests run against operational-store backups; the Principle I dependency test keeps
engine crates confined to their owning adapter; plan review checks store entries.

### V. The Server Creates Only Operational Data; Extensions Act Only as Approved

1. The core MUST contain no agents and no AI features of its own. Agents belong to extensions, run
   in the extension's sandbox, and receive no additional trust (Principle IX).
2. A server MUST NOT create or change content, configuration, policies, or extensions, and MUST NOT
   write to the remote of a site's Git repository. What a server creates and cannot derive from Git
   is **operational data**, such as what visitors send and what plugins record, and is held only in
   authoritative stores under Principle IV. A server needs neither a signing key nor the right to
   write to the repository.
3. On a server, extension code MUST have no direct access to a data store. It reads and changes only
   the operational data of its own extension, through host functions, with a capability that an
   administrator granted, within limits, and isolated from the data of other extensions.
4. There is always an approval: of the single step, by the person who takes it, or of the
   automation. Whatever extension code on a server changes by itself MUST be declared in its manifest
   as an **automation**, with its trigger and what it changes, and approved by an administrator in
   the signed policy. What is not declared or not approved MUST NOT run. What a new version adds to an
   automation MUST stay off until it is approved. Extensions MUST NOT approve automations, change
   policies, or widen their own permissions.
5. In an admin client, extension code, agents included, MAY prepare changes to content and
   configuration. The core MUST validate them against schema and policy and show them, with their
   origin, among the administrator's own uncommitted changes. They become durable only in a commit
   that the administrator makes and signs.
6. Every model request of an agent MUST go through the model gateway and requires a model
   capability declared per agent and explicitly granted by an administrator. A plugin MAY call an
   external service that is or uses a model through the outbound network service, when it requests
   the service's host and an administrator explicitly grants it. Model output is untrusted data.
7. Agent tasks MUST run under their own execution and model-usage budgets, and every task MUST
   record its trigger, model interactions, the changes it made or prepared, and its outcome.
8. A program outside WhisperCMS, such as a CI job or an AI tool, that creates or changes content MUST
   do so through Git, with an identity and a signing key of its own, under the same rules as a person
   (X.7).

**Rationale:** Extension code, and agents in particular, combine untrusted code with untrusted
input, and a server is the part that the internet reaches. A server that cannot change the site
gives whoever takes it over nothing to change either. Approving an automation once, for exactly what
it declares, keeps the site owner in control without a person approving every routine step.

**Enforcement:** The host interface offered to extensions on a server contains no operation that
changes content, configuration, or Git; the ports of a server for its repository have no push; tests
confirm that an automation that is not declared or not approved does not run, that an extension
cannot reach the data of another, and that what an extension prepares in an admin client is not
committed without the administrator.

### VI. No Model Calls in the Request Path

1. Serving a request MUST NOT wait on, call, or depend on an AI model, local or remote. The one
   exception is a plugin's endpoint, which MAY wait, within a strict time budget, for an external
   service that an administrator explicitly granted it to wait for. Page requests have no exception.
2. Model work of agents MUST run in the background. Its results become operational data, changes
   prepared for an administrator (Principle V), or precomputed artefacts that are approved before
   use.
3. The site MUST serve every request correctly with all model providers unavailable. No model is
   required to run WhisperCMS.
4. The model gateway MUST NOT be reachable from request-path extension handlers; such attempts are
   denied and logged.

**Rationale:** Model calls are the slowest, least predictable, and least deterministic work in the
system; keeping them out of delivery protects latency and correctness.

**Enforcement:** Request-path use cases in `application` take no model-gateway port, and the host
interface offers no model operation to request-path handlers, and no way to wait for an external
service to handlers of page requests, so the call cannot be expressed. An acceptance test runs the
full suite with model access disabled. Invariant tests confirm request-path handlers cannot reach
the gateway.

### VII. Priority Order: Safety → Performance → UX → DX (NON-NEGOTIABLE)

1. Every decision MUST be governed by four priorities in strict order, and a higher priority MUST
   NOT be traded for a lower one:
   1. **Safety:** protect data, access, and integrity above all else. Prefer designs that
      minimize attack surface, reduce implicit trust, and keep failure modes contained.
   2. **Performance:** responsive and efficient under realistic load without fragile shortcuts.
   3. **User Experience (UX):** clear and predictable for non-technical users: create, edit,
      preview, publish, manage.
   4. **Developer Experience (DX):** explicit, typed, and discoverable extension points over
      "magic."
2. When priorities collide, they MUST be applied top-down. A design that weakens Safety is
   rejected regardless of other benefits.
3. When two designs tie on the target priority, the one with less abstraction and fewer new trust
   assumptions SHOULD be chosen.

**Rationale:** Legacy CMSs traded safety for convenience; a strict order makes that trade
impossible by construction.

**Enforcement:** Every plan's constitution check states the priority served and its impact on
higher priorities; the review checklist rejects any Safety regression.

### VIII. Zero-Cost Abstractions

1. An abstraction MUST add no meaningful runtime, memory, or security cost compared to a direct,
   purpose-built implementation of the same behavior.
2. Optional features MUST impose near-zero overhead when unused (disabled modules add < 2 %
   runtime memory) and MUST be compiled conditionally.
3. An abstraction that obscures control flow or error handling MUST NOT be accepted.
4. Zero-cost claims MUST be backed by profiling or benchmarks and a basic security review.
5. When a general solution risks cost creep, a targeted, simpler path SHOULD be provided.
6. The following always fail: convenience layers that add global state or pervasive dynamic
   dispatch; string-keyed hooks where typed contracts suffice; features on by default and costly
   to disable; cross-cutting mechanisms that complicate error handling or rollback.

**Rationale:** Hidden cost accumulates silently; a standing rule keeps the engine fast and
auditable.

**Enforcement:** The benchmark suite runs in CI and blocks unexplained regressions; memory
profiling runs before releases; plans carry zero-cost evidence for new abstractions.

### IX. Extensions Are Untrusted; Privileged Actions Are Policy-Checked

1. All plugin and theme code MUST be treated as untrusted, regardless of source.
2. Every extension MUST execute as a WebAssembly module in a sandbox hosted by the core, with
   isolated, bounded memory and bounded execution time.
3. A module MUST have no ambient authority: no filesystem, network, environment, configuration, or
   model access without a capability declared in its manifest and explicitly granted.
   Capabilities MUST be validated at load time and logged for audit.
4. Secrets, including model and service credentials, MUST never be exposed to extension contexts.
5. Extensions MUST interact with the core only through typed events and commands on the event
   bus. Core code MUST NOT call untrusted code inline, including on the request path.
6. Themes own the site's page routes, request handling, and presentation; they MAY hand validated
   visitor input over to plugins. Plugins change behavior: they answer events with **response
   proposals**, which affect only the response being served and never persist, and MAY declare
   endpoint routes of their own (for example webhooks and callbacks) outside the theme's page routes.
   Plugins MUST NOT modify presentation: where a plugin offers whole pages, it gives their data and a
   plain form, and a theme decides how they look. What plugins keep follows V.3 and V.4.
7. A server MUST load extensions only at startup, with semantic-version compatibility checked
   against the host-interface version they require. Admin clients MAY reload extensions in their
   local preview sandbox when the administrator changes them. No native dynamic linking, runtime
   reflection, `eval`, or arbitrary template evaluation.
8. A sandbox fault or exhausted budget MUST end only that invocation and be logged, and the core
   keeps serving. The part that fails, such as one endpoint, route, or event handler, is quarantined;
   the whole extension only when several of its parts fail.
9. Every privileged action on a site, by a system, admin, or extension identity, MUST be authorized
   by the declarative policy engine before it takes effect on a server, and every commit and model
   interaction MUST be attributable to an identity. A command that changes only the user's own
   machine or working copy is not a privileged action; what it produces reaches a server only in a
   signed commit that the policy authorizes.
10. Extension packages MUST be signed by their publisher. The signature MUST be verified on install
    and on every load, and an unsigned or mismatched package MUST NOT be loaded.

**Rationale:** Third-party code is the primary source of CMS compromise; containment must not
depend on extension authors behaving well.

**Enforcement:** Load-time signature, capability, and version validation; sandbox fuzz and
penetration tests every release; policy-engine tests for each privileged action; manifest review
on install.

### X. Git Is the System of Record for Content and Configuration

1. Content, site configuration, and extension state MUST live in a Git repository per site. No
   change to them is durable until it is recorded in the corresponding Git branch.
2. Branches represent environments (e.g. `main`, `staging`, `preview`), or hold work that is merged
   into one of them and are never served. Commits MUST be atomic, signed, and attributable; the only
   exception is X.8.
3. Content and configuration MUST be stored in human-readable formats (Markdown, YAML, TOML, JSON,
   UTF-8) so they remain durable, portable, and diffable.
4. Front matter, content, and configuration MUST be schema-checked; invalid data is rejected before
   persistence. Content-model changes MUST go through explicit, versioned migrations.
5. Operational data that cannot live in Git is held only in authoritative stores under
   Principle IV.
6. What visitors send, such as comments and form entries, and visitor personal data (names, email
   addresses, IP addresses) MUST NOT be committed to Git. Both are held only in the operational
   store, so they can be erased.
7. A server MUST verify, before serving a commit, that every new commit is validly signed and that
   its signer is authorized by policy for the paths it changes. An unauthorized commit is refused
   and reported, and the server keeps serving the last verified commit.
8. A site's policy MAY permit merges made by its Git hosting service, which signs them with a key of
   its own or not at all. A server then accepts such a merge only if every commit that it brings in is
   validly signed and authorized under X.7, it changes only content and media, and each of its files
   comes unchanged from one of its parents. The service's own signature MUST NOT count as an
   authorization.

**Rationale:** Git provides immutability, auditability, rollback, and a deployment channel without
an extra runtime service.

**Enforcement:** Schema validation on ingest; Git integrity and signer checks at startup and on
every pull; property-based tests for deterministic serialization and commits; tests that what
visitors send reaches no commit.

### XI. Deterministic Startup and Delivery

1. Startup and request delivery MUST follow explicit, ordered sequences; all extensions are
   verified and registered before the first request.
2. A server MUST load configuration once, at startup. A pulled commit that changes only content MAY
   be applied to the running instance by re-ingesting it. A commit that changes configuration,
   extensions, or policies MUST be applied by starting a new instance on that commit and switching
   traffic to it only when it is ready (blue-green), so a running instance never changes its
   configuration.
3. Identical configuration and content MUST produce identical runtime state, and every request
   path MUST be reproducible from versioned configuration and content, and from the operational data
   that plugins show on it.
4. Event order MUST be deterministic; phase rules prevent re-entrant dispatch and feedback loops.
5. Global mutable state MUST NOT be used.

**Rationale:** Unordered initialization and unbounded hooks cause instability; determinism makes
the system testable and debuggable.

**Enforcement:** Integration tests verify that a configuration checksum maps to an identical
runtime-state hash, and that a configuration change is never applied to a running instance.

### XII. Local-First Administration

1. Administration and authoring MUST be local-first and offline-capable through native admin
   clients on every platform listed in Principle XVIII. The core is never administered online: there
   is no remote admin API for content, configuration, extensions, or policies, and admin clients and
   servers synchronize only through Git.
2. Every operation except synchronization MUST work without a network connection.
3. Capability grants, configuration changes, and extension updates MUST be presented for review
   and applied only after explicit confirmation.
4. Recoverable errors MUST produce actionable, human-readable messages.
5. The operational data of plugins, such as comments, MAY be administered online, in an area that a
   server offers for nothing else (the **online area**). It MUST be off by default, be reached only
   under a host name of its own and encrypted, and show the settings of an extension at most to read.
   The core, never an extension, MUST sign people in, without storing a password, and check each
   action against the policy.

**Rationale:** Web admin panels are a major attack surface; local-first operation removes it for all
that makes up the site, while keeping a familiar publish workflow. What visitors create exists only
on the server, so people have to work with it there.

**Enforcement:** Offline QA scenarios; automated UI tests for confirmation flows and error
messages; tests that no address of a server changes content, configuration, extensions, or policies,
and that the online area refuses whoever is not signed in or not permitted.

### XIII. Verified, Observable, and Contained

1. Every behavior MUST be covered by tests appropriate to its risk: contract, integration,
   property-based, sandbox fuzz/security, invariant, and benchmark tests, all written under
   Principles XVI and XVII.
2. Code MUST emit tracing spans correlated across ingress, event, extension, and persistence
   layers, plus structured logs and metrics for latency, event processing, sandbox invocations,
   agent tasks, and model usage.
3. External calls that a running server makes repeatedly (Git remotes, model endpoints, services
   of plugins) MUST use circuit breaking. A call made once for a command or a start MUST have a
   time limit instead. Transient I/O errors SHOULD use deterministic retry with backoff. Shutdown
   on interrupt MUST be graceful.
4. The ingress controller MUST validate every external request before it reaches routes.

**Rationale:** Claims of safety and speed are only as good as their verification.

**Enforcement:** CI runs all functional and performance tests as a merge gate, and the reference
tests run after every merge (see *Types of tests*); reviews reject untraced code paths.

### XIV. Safe Rust by Default

1. Workspace code MUST NOT use `unsafe` unless no safe alternative exists: a platform API that is
   reachable only through FFI, or a measured performance need (Principle VIII) that no safe
   construct or existing crate (Principle III) can meet. Convenience is never a valid reason.
2. `domain` and `application` MUST NOT contain `unsafe` under any circumstances.
3. Every crate MUST forbid `unsafe_code` unless it is on the reviewed unsafe allowlist. An
   allowlisted crate MUST confine `unsafe` to the smallest possible module behind a safe,
   documented API and MUST deny `unsafe_op_in_unsafe_fn`.
4. Every `unsafe` block MUST carry a `// SAFETY:` comment stating the invariants that make it
   sound, and every `unsafe fn` MUST document them in a `# Safety` section.
5. Every `unsafe` use MUST be listed in the plan and exercised under an undefined-behavior checker
   wherever the checker supports the code.
6. When two crates otherwise tie under Principle III, the one that forbids `unsafe` SHOULD be
   chosen.

**Rationale:** `unsafe` opts out of the compiler guarantees that are the reason Rust was chosen.

**Enforcement:** The workspace lint table forbids `unsafe_code`, overridden only for allowlisted
crates, and denies undocumented `unsafe` blocks and functions; CI checks allowlisted crates for
undefined behavior.

### XV. Idiomatic Rust and Functional Style

1. Code MUST follow the Rust API Guidelines and pass `clippy` with the `all` and `pedantic` groups
   denied. Any lint exception MUST be scoped to a single item and state its reason
   (`#[expect(lint, reason = "...")]`).
2. Domain and application logic MUST be pure functions: the same inputs give the same outputs,
   with no I/O and no hidden state. Side effects live only in adapters behind ports (functional
   core, imperative shell). Reading a monotonic clock to measure a duration or to limit a wait is
   allowed. Whatever depends on the date or time of day MUST be given the moment as an input.
3. Data MUST be immutable by default; mutation is confined to local scope. Shared mutable state
   and interior mutability MUST NOT appear in `domain` or `application`, and need a stated reason
   elsewhere. A value that is filled at most once and never changes afterwards, such as a
   `OnceLock`, is not shared mutable state.
4. Types MUST make illegal states unrepresentable: newtypes for identifiers and validated values,
   enums for alternatives, and parsing into validated types at the boundaries ("parse, don't
   validate").
5. Functions MUST be total over their input types. Failure is returned as `Result` or `Option`;
   `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, and unchecked indexing
   MUST NOT appear in non-test code. When a case cannot be proven impossible, restructure the
   types instead.
6. Iterator adapters and combinators SHOULD be preferred over manual index loops and mutable
   accumulators; borrowing SHOULD be preferred over cloning unless cloning is cheap or required.
7. Every public item MUST have rustdoc documentation stating its contract: behavior, errors, and
   effects.

**Rationale:** Pure, strongly typed code is easy to reason about locally, to test through its
contracts, and to keep deterministic (Principle XI).

**Enforcement:** The workspace lint table denies every construct that rules 1, 5, and 7 forbid; the
`source-rules` guardrail refuses locks, cells, and atomics in `domain` and `application`; reviews
check purity and type design.

### XVI. Tests Verify Contracts, Not Implementations

1. A contract is a public trait or a public function or method signature, together with its
   documented behavior: inputs, outputs, errors, and effects observable through ports. The
   contracts of a binary are its external interfaces: its CLI and HTTP interfaces and, for an
   admin client, the commands of its UI-to-backend bridge and the user-visible behavior of its UI,
   verified by automated UI tests.
2. Tests MUST exercise code only through contracts. A change that keeps every contract intact
   MUST NOT require changing any test.
3. Tests MUST NOT reference private items, inspect private state, or assert on internal call
   sequences, intermediate values, or log output unless the contract documents them.
4. Test doubles MUST be fakes that implement port traits and honor their contracts. They MUST NOT
   verify call counts or ordering unless the trait documents them.
5. Tests MUST live outside the implementation, in each crate's `tests/` directory or as doctests.
   `#[cfg(test)]` modules inside `src/` MUST NOT be used. Fakes and conformance suites shared
   between crates MUST live in `testkit` (Principle I).
6. Each port trait SHOULD have a reusable conformance suite that every implementation, including
   fakes, MUST pass. Laws such as round-trip serialization and idempotence SHOULD be expressed as
   property-based tests.

**Rationale:** Tests tied to implementation details break on every refactor and stop protecting
behavior; contract tests let implementations change freely while guaranteeing what callers rely
on.

**Enforcement:** CI fails on `#[cfg(test)]` in `src/`; integration test targets can see only the
public API; reviews reject tests that pin implementation details.

### XVII. Complete Coverage Through Contracts

1. Tests MUST cover 100 % of the lines, regions, and functions of workspace code.
2. Coverage MUST be achieved only through contract tests (Principle XVI). Code that no contract
   can reach is dead code and MUST be removed, not tested directly.
3. Coverage exclusions (exclusion attributes, ignore patterns, or excluded files) MUST NOT be used.
4. Platform-specific code MUST be covered on its own platform; coverage from the CI platform
   matrix is merged before the threshold is checked.
5. Every test MUST assert on observable contract behavior; tests that only execute code to raise
   coverage are not permitted.

**Rationale:** Full coverage through contracts proves that every line serves an observable
behavior and removes code nobody can reach.

**Enforcement:** CI merges coverage across the platform matrix and fails below 100 %; CI fails on
coverage-exclusion attributes and ignore patterns; mutation testing runs on a schedule to detect
tests that cover code without asserting on it.

### XVIII. Supported Platforms

1. The server runtime (the live CMS) MUST be supported on macOS, Windows, and Linux.
2. Administration and authoring MUST be supported on macOS, Windows, Linux, Android, iOS, and
   iPadOS, with the same local-first workflow on every platform (Principle XII). Android, iOS, and
   iPadOS MAY follow after the first public launch. The technology of the user interface MAY differ
   between platforms.
3. `domain` and `application` MUST be platform-independent: they compile for every supported
   target with no target-specific `cfg`. Platform-specific code MUST live in adapter crates or
   binaries.
4. Every component MUST respect the execution rules of each platform it runs on. In particular,
   the extension sandbox used by admin clients MUST NOT depend on JIT compilation on platforms
   that prohibit it (iOS, iPadOS). An admin client MUST work without its extension sandbox, so that
   the sandbox can be left out where a platform or its store does not permit it.
5. A platform counts as supported only when CI builds and tests every component that runs on it,
   on a device, emulator, or simulator for mobile platforms. Mobile testing applies from the
   feature that sets it up for the first admin client on phones or tablets; until then, crates used by admin clients
   MUST build for every mobile target.

**Rationale:** Site owners administer and write from wherever they work; consistent support
requires a portable core with platform differences confined to adapters.

**Enforcement:** The CI build and test matrix covers every supported platform for each component
that runs on it; the Principle I dependency test plus a check for target-specific `cfg` in
`domain` and `application`, and a build and test of the admin client without its extension sandbox.

## Technology, Scope, and Quality Standards

### Technology constraints

- **Language:** Rust, for memory and thread safety without garbage collection and predictable
  performance. PHP, Python, Java, and Go were evaluated and rejected (arc42 §04). Only the user
  interface of an admin client MAY be written in another language, if it does no more than show what
  the Rust core gives it and pass on input.
- **Extension runtime:** WebAssembly sandboxes with capability-based access.
- **Persistence:** Git for content and configuration; embedded data stores classified as derived
  (content index) or authoritative (operational store) per Principle IV. Engines are chosen per
  store in the plan, not fixed here.
- **I/O model:** async, non-blocking, streaming transformations.
- **Platforms:** server on macOS, Windows, and Linux; administration and authoring on those plus
  Android, iOS, and iPadOS (Principle XVIII).
- **Language subset:** safe Rust (Principle XIV), written in a functional style (Principle XV).
- **Toolchain:** one pinned stable Rust release; nightly only for verification tools.
- Dependencies are selected per Principle III, pinned, and continuously audited.

### Out of core scope

The following MUST NOT be built into the core; they may exist as extensions or external
integrations: commerce, membership, and marketing features; editorial workflow automation; digital
asset management; comments; advanced recommendation engines; business analytics and dashboards;
localization and multilingual workflows (the core is locale-neutral, UTF-8); end-user (visitor)
identity; SEO and social integrations; live/visual editors; AI-assisted authoring in the core;
external API aggregation or federation; cross-site or cross-tenant orchestration.

A specification that proposes core functionality in any of these areas MUST justify why it is a
primitive the core must provide rather than a capability for an extension.

### Quality targets

Specifications and plans MUST state which targets they affect and how they are verified.

| Area | Target |
| ---- | ------ |
| Extension isolation | 100 % of plugin actions run inside the sandbox; 0 privilege violations in penetration tests |
| Content integrity | All changes to content and configuration are signed Git commits (except merges under X.8); SHA validated per commit; integrity checked at startup |
| Determinism | Identical configuration checksum → identical runtime state |
| Model-free request path | 0 model requests from the core and from handlers of page requests; full suite passes with model access disabled |
| Agent containment | 100 % of agent-originated changes to content or configuration are committed by an administrator; on a server, agents change only operational data that an approved automation names |
| Index rebuild | `rebuild-index` output matches the incrementally maintained index |
| Startup | < 1 s for a medium site (< 1 000 posts) on the reference machine |
| Request latency | p95 < 50 ms with local cache on the reference machine, including while agent tasks run or the model endpoint is down |
| Idle footprint | < 50 MB memory, near-0 % CPU |
| Large rebuild | 10 000 pages in < 60 s on the reference machine |
| Optional features | Disabled modules add < 2 % runtime memory |
| Offline admin | All operations except synchronization work without a network |
| Error transparency | 100 % of recoverable errors produce actionable messages |
| Extension API | 0 runtime panics caused by extension API misuse |
| Feedback loop | `cargo test` completes in < 60 s on developer hardware |
| Agent traceability | 100 % of agent tasks record trigger, model interactions, changes, and outcome |
| Test coverage | 100 % of lines, regions, and functions, reached only through contract tests |
| Unsafe code | 0 `unsafe` outside allowlisted crates; every allowlisted use documented and checked for undefined behavior |
| Platform support | CI green on every supported platform for each component that runs on it |
| Accessibility | Admin clients and the default theme meet WCAG 2.2 AA |
| Admin localization | Admin client UI is fully translatable and supports right-to-left layouts |
| Privacy | 0 items of what visitors send, and of visitor personal data, in Git; erasure is complete in the store and names how long backups keep the data |

## Development Workflow and Quality Gates

### Spec-driven workflow

All work proceeds through Spec Kit: `/speckit-specify` → (`/speckit-clarify`) → `/speckit-plan` →
(`/speckit-checklist`) → `/speckit-tasks` → (`/speckit-analyze`) → `/speckit-implement`.
Specifications live in `specs/`; architecture rationale lives in `docs/arc42/`.

### Constitution check (required in every plan)

Each plan MUST record:

1. Which priority the change serves, and its impact on every higher priority (Principle VII).
2. Evidence that new abstractions are zero-cost (Principle VIII).
3. The crates it adds or changes and the circle each belongs to (Principle I).
4. Every new `dyn` use and why static dispatch is impossible (Principle II).
5. Every new dependency and the reason for choosing it, or the justification for writing the code
   ourselves (Principle III).
6. Every new data store or engine change with its classification, engine and rationale, owner
   crate, and backup or rebuild procedure (Principle IV).
7. Trust boundaries, capabilities, what extensions may change and the approvals that it needs, and
   request-path model exposure it touches (Principles V, VI, IX).
8. Every new `unsafe` use and why no safe alternative exists (Principle XIV).
9. The contracts it adds or changes and the contract tests that cover them (Principles XVI, XVII).
10. The platforms each changed component runs on and how each is built and tested
    (Principle XVIII).
11. Which quality targets it affects and how each is verified.

### Engineering standards

`docs/contributing/engineering-standards.md` names the tools, lints, configuration, and CI that enforce this
constitution. It changes through a reviewed pull request without an amendment, but a change MUST
NOT stop enforcing any MUST rule here. Where the two disagree, this constitution wins.

### Types of tests

**Functional tests** check behaviour. **Performance tests** check costs that do not depend on the
machine's speed, such as memory, disk space, and instructions. All of both pass before a merge.

**Reference tests** check costs that depend on the machine, such as clock time. They run on the
reference machine after every merge. Each failure is recorded as an issue, and no release ships
while one is open.

A test belongs to the first of these types that can check what it is for. None is moved to a later
type to get a change merged.

The **reference machine** is a small server of the kind that most operators run. The engineering
standards name its specifications. Replacing it with a stronger one needs the same approval as
raising a limit.

### Merge gates

Every gate applies from the first change that creates what it verifies. Until then, the plan's
constitution check names the gate as not yet applicable and the feature that will introduce it.

- `cargo fmt --check` clean, and `cargo clippy` clean under the workspace lint table
  (Principles XIV, XV).
- All functional tests pass on every supported platform, including: the dependency-graph test;
  invariant tests for the model-free request path; the model-disabled acceptance suite; the
  index-rebuild equivalence test. All performance tests pass.
- Merged coverage is 100 % with no exclusions, and no `#[cfg(test)]` module exists in `src/`
  (Principles XVI, XVII).
- `dyn` and `unsafe` checks pass against their reviewed allowlists; the undefined-behavior check
  passes on allowlisted `unsafe` crates.
- Dependency policy checks (advisories, licences, bans, duplicates) pass.
- No unexplained regression in the performance benchmark suite.
- Every defect fix is linked to a commit and a test that reproduces it.
- Architecture-affecting changes update the relevant `docs/arc42/` section in the same change.

### Risk gate

Risks are rated Critical (compromises safety or integrity: fix immediately, block release), High
(performance or reliability), Medium (UX or DX), or Low (cosmetic). No release ships unless every
open critical risk has been mitigated to Medium or below.

## Governance

- This constitution supersedes all other practices, templates, and conventions in this repository.
  Specs, plans, tasks, and reviews MUST verify compliance with it.
- Any deviation MUST be recorded in the plan's complexity tracking with the rule it departs from,
  why it is necessary, and why a compliant alternative was rejected. Deviations from Principle VII
  or IX are not permitted. Principle-specific exception processes (e.g. the `dyn` and
  `unsafe` allowlists, micro-crate approval) still require this record.
- Amendments are made through a pull request that updates this file (via `/speckit-constitution`),
  the affected `docs/arc42/` sections, and any dependent templates in the same change.
- Versioning follows semantic versioning: MAJOR for removing, renumbering, or redefining a
  principle; MINOR for adding a principle or materially expanding guidance; PATCH for
  clarifications and wording.
- Compliance is reviewed at every pull request and in a quarterly architectural risk audit.

**Version**: 8.1.0 | **Ratified**: 2026-12-14 | **Last Amended**: 2026-12-30
