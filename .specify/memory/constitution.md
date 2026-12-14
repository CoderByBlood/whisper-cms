# WhisperCMS Constitution

WhisperCMS is a content engine, not a framework or site builder: a system for modeling, storing,
and publishing structured content, and a safe runtime for extensions (plugins and themes). Its
mission is **to be the safest and fastest CMS, full stop.**

This constitution is distilled from the architecture documentation in `docs/arc42/`. Where this
document and arc42 disagree, this document governs and arc42 MUST be amended to match.

## Core Principles

### I. Priority Order: Safety → Performance → UX → DX (NON-NEGOTIABLE)

Every decision is governed by four priorities in strict order. A higher priority MUST NOT be
traded for a lower one.

1. **Safety** — protect data, access, and integrity above all else. A proposal that improves
   anything else but weakens safety is rejected. Prefer designs that minimize attack surface,
   reduce implicit trust, and keep failure modes contained.
2. **Performance** — responsive and efficient under realistic load without fragile shortcuts.
   Make correct, fast behavior the default; measure and remove unnecessary work.
3. **User Experience (UX)** — clear and predictable for non-technical users: create, edit,
   preview, publish, manage. Optimize workflows without introducing hidden complexity or risk.
4. **Developer Experience (DX)** — pleasant to extend and maintain. Prefer explicit, typed, and
   discoverable extension points over "magic."

When priorities collide, apply them top-down. When two designs tie on the target priority, choose
the one with less abstraction and fewer new trust assumptions.

**Rationale:** Legacy CMSs traded safety for convenience; the strict order makes that trade
impossible by construction.

### II. Zero-Cost Abstractions

An abstraction is acceptable only if it adds no meaningful runtime, memory, or security cost
compared to a direct, purpose-built implementation of the same behavior.

- **Pay for what you use:** optional features MUST impose near-zero overhead when unused
  (disabled modules add < 2 % runtime memory).
- **No abstraction tax:** layers, indirection, or generality MUST NOT introduce measurable
  slowdowns, larger attack surfaces, or harder reasoning.
- **Local reasoning:** an abstraction that obscures control flow or error handling fails.
- **Measured, not claimed:** zero-cost claims MUST be backed by profiling or benchmarks and a
  basic security review.
- **Escape hatches:** when a general solution risks cost creep, provide a targeted, simpler path.

The following anti-patterns always fail: convenience layers that add global state or pervasive
dynamic dispatch; generic string-keyed hooks where typed, local contracts suffice; features that
are on by default and costly to disable; cross-cutting mechanisms that complicate error handling
or rollback.

**Rationale:** Hidden cost accumulates silently; making it a standing rule keeps the engine fast
and auditable.

### III. Extensions Are Untrusted and Sandboxed

All plugin and theme code is untrusted until proven safe, regardless of source.

- Every extension MUST execute as a WebAssembly module inside a sandbox hosted by the core, with
  isolated, bounded memory and bounded execution time.
- A module has no ambient authority: no filesystem, network, environment, configuration, or model
  access without a capability declared in its manifest and explicitly granted.
- Capabilities MUST be validated at load time and logged for audit. Secrets, including model
  credentials, MUST never be exposed to extension contexts.
- Extensions interact with the core only through typed events and commands on the event bus. Core
  code MUST NOT call untrusted code inline, including on the request path.
- **Plugins** change behavior and answer with proposals; **themes** own presentation and routing
  and answer with render and write commands. Plugins MUST NOT modify presentation; themes MUST NOT
  perform logic outside rendering.
- Extensions are loaded only at startup. No native dynamic linking, runtime reflection, `eval`,
  or arbitrary template evaluation. Activation and removal require a Git commit and restart.
- A sandbox fault or exhausted budget ends only that invocation; the failing extension is logged
  and quarantined and the core continues serving.

**Rationale:** Third-party code is the primary source of CMS compromise; containment must not
depend on extension authors behaving well.

### IV. Git Is the System of Record

- Configuration, content, and extension state live in a Git repository per site. No data mutation
  is durable until it is recorded in the corresponding Git branch.
- Branches represent environments (e.g., `main`, `staging`, `preview`); commits are atomic,
  signed, attributable state transitions.
- SQLite/LibSQL is a runtime cache and query engine scoped to an instance, never a system of
  record. It MUST be rebuildable from Git.
- Content and configuration are stored in human-readable formats (Markdown, YAML, TOML, JSON,
  UTF-8) so they remain durable, portable, diffable, and never trapped in WhisperCMS.
- All front matter, content, and configuration is schema-checked; invalid data is rejected before
  persistence. Schema changes happen only through explicit, versioned migrations.

**Rationale:** Git provides immutability, auditability, rollback, and a deployment channel without
an extra runtime service.

### V. Deterministic Startup and Delivery

- Startup and request-delivery follow explicit, ordered sequences. All extensions are verified and
  registered before the first request is served.
- Configuration is loaded once at startup; runtime changes require commit and restart. Identical
  configuration and content MUST produce identical runtime state.
- Every request-handling path MUST be reproducible from versioned configuration and content.
- Event order is deterministic; phase rules prevent re-entrant dispatch and feedback loops.
- No global mutable state.

**Rationale:** Unordered initialization and unbounded hooks are the root of instability in legacy
CMSs; determinism makes the system testable and debuggable.

### VI. Model-Free Request Path; Agents Are Hosted Extension Code

- The core contains no agents and no AI features of its own. Agents belong to extensions, run in
  the extension's sandbox, and receive no additional trust.
- No model interaction occurs inside the request/response cycle. Request-path handlers MUST NOT be
  able to reach the model gateway, and no request may wait on an agent task.
- Every model request goes through the core's model gateway and requires a model capability
  declared per agent and explicitly granted by an administrator.
- Model output is untrusted data. Agents act only by issuing typed commands that the core
  validates against schema and policy; durable results are Git commits attributed to the
  extension identity and follow normal branch and promotion rules.
- Agent tasks run under their own execution and model-usage budgets, and every task records its
  trigger, model interactions, commands, and outcome.
- No model is required to run WhisperCMS. Without one, delivery and administration work unchanged.

**Rationale:** Model interaction is the slowest, least predictable, and least trustworthy work in
the system; isolating it protects latency, determinism, and integrity.

### VII. Hexagonal Architecture with Typed Contracts

- Domain entities and application use cases are isolated from adapters (HTTP, CLI, desktop UI)
  and infrastructure (Git, SQLite, filesystem, network) through ports.
- Public and extension-facing interfaces are strongly typed and explicit; no stringly-typed hooks.
- Errors are typed and contextual. Extension compatibility is enforced by semantic versioning at
  load time, including the host-interface version a module requires.
- Authorization is declarative: the policy engine evaluates every privileged action, including
  model access, before it runs. Identities are system, admin, or extension; every commit and model
  interaction is attributable to one.

**Rationale:** Strict boundaries enable containment of untrusted code, infrastructure independence,
and testing in isolation.

### VIII. Local-First Administration

- Administration is local-first and offline-capable through a desktop client. There is no remote
  admin API; desktop and server synchronize exclusively through Git push/pull.
- Every operation except Git sync MUST work without a network connection.
- Capability grants, configuration changes, and extension updates are presented for review and
  applied only after explicit confirmation and a Git commit.
- Recoverable errors MUST produce actionable, human-readable messages.

**Rationale:** Web admin panels are a major attack surface; local-first operation removes it while
keeping a familiar publish workflow.

### IX. Verified, Observable, and Contained

- Every behavior is backed by tests appropriate to its risk: unit tests for domain logic and event
  semantics; integration tests for full startup and delivery flows; property-based tests for
  determinism of serialization and commits; fuzz and security tests for sandbox boundaries;
  invariant tests proving request-path handlers cannot reach the model gateway; benchmarks for
  zero-cost claims, including the sandbox boundary cost.
- Observability is built in via tracing: correlated spans across ingress, event, extension, and
  persistence layers; structured logs; metrics for latency, event processing, sandbox
  invocations, agent tasks, and model usage.
- Faults are contained: circuit breaking for external calls (Git remotes, model endpoints),
  deterministic retry with backoff for transient I/O, graceful shutdown on interrupt.
- The ingress controller validates every external request before it reaches routes.

**Rationale:** Claims of safety and speed are only as good as their verification.

## Technology, Scope, and Quality Standards

### Technology constraints

- **Language:** Rust, for memory and thread safety without garbage collection and predictable
  performance. PHP, Python, Java, and Go were evaluated and rejected (arc42 §04).
- **Extension runtime:** WebAssembly sandboxes with capability-based access.
- **Persistence:** Git (system of record) plus SQLite/LibSQL (runtime cache).
- **I/O model:** async, non-blocking, streaming transformations.
- Optional features are compiled conditionally. Dependencies are pinned and continuously audited.

### Out of core scope

The following MUST NOT be built into the core; they may exist as extensions or external
integrations: commerce, membership, and marketing features; editorial workflow automation; digital
asset management; advanced recommendation engines; business analytics and dashboards;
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
| Content integrity | All writes are signed Git commits; SHA validated per commit; integrity checked at startup |
| Determinism | Identical configuration checksum → identical runtime state |
| Model-free request path | 0 model requests from request-path handlers; 100 % of attempts denied |
| Startup | < 1 s for a medium site (< 1 000 posts) on a 2 GHz 4-core baseline |
| Request latency | p95 < 50 ms with local cache, including while agent tasks run or the model endpoint is down |
| Idle footprint | < 50 MB memory, near-0 % CPU |
| Large rebuild | 10 000 pages in < 60 s |
| Optional features | Disabled modules add < 2 % runtime memory |
| Offline admin | All operations except Git sync work without a network |
| Error transparency | 100 % of recoverable errors produce actionable messages |
| Extension API | 0 runtime panics caused by extension API misuse |
| Feedback loop | `cargo test` completes in < 60 s on developer hardware |
| Agent traceability | 100 % of agent tasks record trigger, model interactions, commands, and outcome |

## Development Workflow and Quality Gates

### Spec-driven workflow

All work proceeds through Spec Kit: `/speckit-specify` → (`/speckit-clarify`) → `/speckit-plan` →
(`/speckit-checklist`) → `/speckit-tasks` → (`/speckit-analyze`) → `/speckit-implement`.
Specifications live in `specs/`; architecture rationale lives in `docs/arc42/`.

### Constitution check (required in every plan)

Each plan MUST record:

1. Which priority the change serves.
2. Its impact on every higher priority (MUST be none, or clearly mitigated).
3. Evidence that new abstractions are zero-cost, or why the cost is negligible and contained.
4. Which trust boundaries, capabilities, or Git-persisted schemas it touches.
5. Which quality targets it affects and how each is verified.

Review checklist: Does this weaken safety in any way? (yes → reject.) Does it add runtime or
memory cost, or widen a trust boundary, compared to a direct approach? (yes → justify or
redesign.) If optional, is its overhead truly zero when unused? Is the behavior easy to reason
about and test?

### Merge gates

- `cargo fmt --check` and `cargo clippy` clean.
- All tests pass, including invariant tests for the model-free request path.
- `cargo-audit` and `cargo-deny` pass.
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
- Any deviation MUST be recorded in the plan's complexity tracking with the principle it departs
  from, why it is necessary, and why a compliant alternative was rejected. Deviations from
  Principle I or III are not permitted.
- Amendments are made through a pull request that updates this file (via `/speckit-constitution`),
  the affected `docs/arc42/` sections, and any dependent templates in the same change.
- Versioning follows semantic versioning: MAJOR for removing or redefining a principle, MINOR for
  adding a principle or materially expanding guidance, PATCH for clarifications and wording.
- Compliance is reviewed at every pull request and in a quarterly architectural risk audit.

**Version**: 1.0.0 | **Ratified**: 2026-12-14 | **Last Amended**: 2026-12-14
