<!--
Sync Impact Report
==================
Version change: 1.0.0 → 2.0.0 (MAJOR: principles renumbered and redefined; Git-only persistence
rule redefined to admit an authoritative operational database)

Added principles:
- I. Clean Architecture: One Crate per Circle, Ports at the Boundaries
- II. Static Dispatch by Default
- III. Use Proven Crates; Don't Rewrite What Exists
- IV. SQLite Databases Are Classified as Derived or Authoritative
- V. Agents Propose; the Core Decides; Humans Approve by Default
- VI. No Model Calls in the Request Path

Modified / renumbered principles:
- I. Priority Order → VII. Priority Order (unchanged in substance)
- II. Zero-Cost Abstractions → VIII. Zero-Cost Abstractions (unchanged in substance)
- III. Extensions Are Untrusted and Sandboxed → IX. Extensions Are Untrusted; Privileged Actions Are
  Policy-Checked (absorbs authorization, identity, and extension-versioning rules from old VII)
- IV. Git Is the System of Record → X. Git Is the System of Record for Content and Configuration
  (redefined: SQLite is no longer "never a system of record"; ops.db is authoritative per IV)
- V. Deterministic Startup and Delivery → XI. (unchanged in substance)
- VIII. Local-First Administration → XII. (unchanged in substance)
- IX. Verified, Observable, and Contained → XIII. (unchanged in substance)
- All principles rewritten as numbered MUST/SHOULD rules with Rationale and Enforcement lines.

Removed principles (content merged, not dropped):
- VI. Model-Free Request Path; Agents Are Hosted Extension Code → split into V and VI
- VII. Hexagonal Architecture with Typed Contracts → merged into I and IX

Sections changed:
- Technology constraints: persistence updated (Git + derived/authoritative SQLite).
- Quality targets: added index-rebuild equivalence and model-disabled operation.
- Constitution check and merge gates: added dependency-graph test, `dyn` allowlist, dependency
  justification, database classification, model-disabled acceptance suite.
- Governance: non-deviable principles renumbered (I, III → VII, IX).

Templates requiring updates:
- ✅ .specify/templates/plan-template.md — reads the constitution at runtime; no change required
- ✅ .specify/templates/spec-template.md — no change required
- ✅ .specify/templates/tasks-template.md — no change required

Follow-up TODOs:
- docs/arc42 §04, §05, §08, §09 describe Git as the only durable store and a different building-block
  split; amend them to match Principles I and IV (required by Governance).
-->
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
      or database crates.
   2. `application`: use cases, plus the ports (traits) the use cases need from the outside
      world, e.g. `ContentRepository`, `IndexStore`, `ProposalQueue`, `Clock`.
   3. Adapters: one crate per external concern, e.g. `adapter-sqlite-index`,
      `adapter-sqlite-ops`, `adapter-git`, `adapter-http`, `adapter-models`. Each implements
      ports from `application`.
   4. Binaries (composition roots): the only place where concrete adapters are chosen and wired
      together.
2. Source-code dependencies MUST point inward only: an outer crate may depend on an inner one,
   never the reverse. `domain` MUST depend on no workspace crate; `application` MUST depend only
   on `domain`; adapters MUST NOT depend on each other.
3. Ports MUST follow hexagonal architecture: inner layers define the trait, outer layers implement
   it. Inner crates MUST NOT name an adapter type.
4. Ports and extension-facing interfaces MUST be strongly typed; string-keyed hooks MUST NOT be
   used where a typed contract suffices. Errors MUST be typed and contextual.

**Rationale:** Inward-only dependencies keep domain rules testable in isolation and let
infrastructure be replaced without touching the core.

**Enforcement:** A workspace test reads `cargo metadata` and fails on any dependency edge not in
the allowed list. `cargo-deny` bans I/O and framework crates from `domain`.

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

**Enforcement:** `cargo-deny` checks advisories, licences, bans, and duplicate versions; the plan's
dependency list is reviewed in the pull request.

### IV. SQLite Databases Are Classified as Derived or Authoritative

1. Every database MUST be exactly one of:
   - **Derived:** fully rebuildable from the Git repository. A disposable cache, never backed up,
     and deletable at any time.
   - **Authoritative:** holds data that cannot be rebuilt. It MUST be backed up, and restores MUST
     be tested.
2. At minimum the system MUST have:
   - `index.db` (derived): site indexing. A `rebuild-index` command recreates it from Git.
   - `ops.db` (authoritative): operational data, including proposals, approvals, audit log, and
     operational settings.
3. Data MUST NOT be written to a derived database unless it can be regenerated from Git. Data that
   can be derived from Git MUST NOT be stored as the source of truth in an authoritative database.
4. Each database MUST be owned by exactly one adapter crate and reached only through ports. Cross-
   database joins and transactions MUST NOT be used.
5. Schema changes MUST be versioned, forward-only migrations. WAL mode MUST be on.
6. A new database MUST have a plan entry stating its classification, owner crate, and backup or
   rebuild procedure.

**Rationale:** Knowing which data is disposable and which is irreplaceable makes backup,
recovery, and cache invalidation explicit instead of accidental.

**Enforcement:** CI tests that a `rebuild-index` from Git matches the incrementally maintained
index; restore tests run against `ops.db` backups; plan review checks database entries.

### V. Agents Propose; the Core Decides; Humans Approve by Default

1. The core MUST contain no agents and no AI features of its own. Agents belong to extensions, run
   in the extension's sandbox, and receive no additional trust (Principle IX).
2. Agents MUST have no write access to content, configuration, databases, or Git. The only action
   that changes anything is submitting a proposal to the core.
3. The core MUST validate each proposal against schema and policy, record it with its author and
   reasoning in `ops.db`, and apply it only after approval. Applied changes to content or
   configuration MUST become Git commits attributed to the extension identity.
4. By default every proposal MUST require human approval. Automatic approval is allowed only
   through an explicit, narrowly scoped policy that a human created, and every automatically
   approved proposal MUST be logged as such.
5. Agents MUST NOT approve proposals, change approval policy, or widen their own permissions.
6. Every model request MUST go through the core's model gateway and requires a model capability
   declared per agent and explicitly granted by an administrator. Model output is untrusted data.
7. Agent tasks MUST run under their own execution and model-usage budgets, and every task MUST
   record its trigger, model interactions, proposals submitted, and outcome.

**Rationale:** An agent combines untrusted code with untrusted model output; routing every change
through validation and human approval keeps the site owner in control.

**Enforcement:** The capability interface exposed to agents contains no write operation other than
proposal submission, and tests confirm every other write path rejects agent identities.

### VI. No Model Calls in the Request Path

1. Serving a request MUST NOT wait on, call, or depend on an AI model, local or remote.
2. Model work MUST run in the background. Its results become proposals (Principle V) or
   precomputed artefacts that are approved before use.
3. The site MUST serve every request correctly with all model providers unavailable. No model is
   required to run WhisperCMS.
4. The model gateway MUST NOT be reachable from request-path extension handlers; such attempts are
   denied and logged.

**Rationale:** Model calls are the slowest, least predictable, and least deterministic work in the
system; keeping them out of delivery protects latency and correctness.

**Enforcement:** The dependency rule in Principle I forbids request-path crates from depending on
`adapter-models`. An acceptance test runs the full suite with model access disabled. Invariant
tests confirm request-path handlers cannot reach the gateway.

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
2. When priorities collide, they MUST be applied top-down. A proposal that weakens Safety is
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
4. Secrets, including model credentials, MUST never be exposed to extension contexts.
5. Extensions MUST interact with the core only through typed events and commands on the event
   bus. Core code MUST NOT call untrusted code inline, including on the request path.
6. Plugins change behavior and answer with proposals; themes own presentation and routing. Plugins
   MUST NOT modify presentation; themes MUST NOT perform logic outside rendering.
7. Extensions MUST be loaded only at startup, with semantic-version compatibility checked against
   the host-interface version they require. No native dynamic linking, runtime reflection,
   `eval`, or arbitrary template evaluation.
8. A sandbox fault or exhausted budget MUST end only that invocation; the extension is logged and
   quarantined and the core keeps serving.
9. Every privileged action, by a system, admin, or extension identity, MUST be authorized by the
   declarative policy engine before it runs, and every commit and model interaction MUST be
   attributable to an identity.

**Rationale:** Third-party code is the primary source of CMS compromise; containment must not
depend on extension authors behaving well.

**Enforcement:** Load-time capability and version validation; sandbox fuzz and penetration tests
every release; policy-engine tests for each privileged action; manifest review on install.

### X. Git Is the System of Record for Content and Configuration

1. Content, site configuration, and extension state MUST live in a Git repository per site. No
   change to them is durable until it is recorded in the corresponding Git branch.
2. Branches represent environments (e.g. `main`, `staging`, `preview`); commits MUST be atomic,
   signed, and attributable.
3. Content and configuration MUST be stored in human-readable formats (Markdown, YAML, TOML, JSON,
   UTF-8) so they remain durable, portable, and diffable.
4. Front matter, content, and configuration MUST be schema-checked; invalid data is rejected before
   persistence. Content-model changes MUST go through explicit, versioned migrations.
5. Operational data that cannot live in Git is held only in authoritative databases under
   Principle IV.

**Rationale:** Git provides immutability, auditability, rollback, and a deployment channel without
an extra runtime service.

**Enforcement:** Schema validation on ingest; Git integrity check at startup; property-based tests
for deterministic serialization and commits.

### XI. Deterministic Startup and Delivery

1. Startup and request delivery MUST follow explicit, ordered sequences; all extensions are
   verified and registered before the first request.
2. Configuration MUST be loaded once at startup; changes require commit and restart.
3. Identical configuration and content MUST produce identical runtime state, and every request
   path MUST be reproducible from versioned configuration and content.
4. Event order MUST be deterministic; phase rules prevent re-entrant dispatch and feedback loops.
5. Global mutable state MUST NOT be used.

**Rationale:** Unordered initialization and unbounded hooks cause instability; determinism makes
the system testable and debuggable.

**Enforcement:** Integration tests verify that a configuration checksum maps to an identical
runtime-state hash.

### XII. Local-First Administration

1. Administration MUST be local-first and offline-capable through a desktop client. There is no
   remote admin API; desktop and server synchronize content and configuration through Git.
2. Every operation except synchronization MUST work without a network connection.
3. Capability grants, configuration changes, and extension updates MUST be presented for review
   and applied only after explicit confirmation.
4. Recoverable errors MUST produce actionable, human-readable messages.

**Rationale:** Web admin panels are a major attack surface; local-first operation removes it while
keeping a familiar publish workflow.

**Enforcement:** Offline QA scenarios; automated UI tests for confirmation flows and error
messages.

### XIII. Verified, Observable, and Contained

1. Every behavior MUST be covered by tests appropriate to its risk: unit, integration,
   property-based, sandbox fuzz/security, invariant, and benchmark tests.
2. Code MUST emit tracing spans correlated across ingress, event, extension, and persistence
   layers, plus structured logs and metrics for latency, event processing, sandbox invocations,
   agent tasks, and model usage.
3. External calls (Git remotes, model endpoints) MUST use circuit breaking; transient I/O errors
   SHOULD use deterministic retry with backoff. Shutdown on interrupt MUST be graceful.
4. The ingress controller MUST validate every external request before it reaches routes.

**Rationale:** Claims of safety and speed are only as good as their verification.

**Enforcement:** CI runs the full test suite as a merge gate; reviews reject untraced code paths.

## Technology, Scope, and Quality Standards

### Technology constraints

- **Language:** Rust, for memory and thread safety without garbage collection and predictable
  performance. PHP, Python, Java, and Go were evaluated and rejected (arc42 §04).
- **Extension runtime:** WebAssembly sandboxes with capability-based access.
- **Persistence:** Git for content and configuration; SQLite databases classified as derived
  (`index.db`) or authoritative (`ops.db`) per Principle IV.
- **I/O model:** async, non-blocking, streaming transformations.
- Dependencies are selected per Principle III, pinned, and continuously audited.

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
| Model-free request path | 0 model requests from request-path handlers; full suite passes with model access disabled |
| Agent containment | 100 % of agent-originated changes arrive as proposals recorded in `ops.db` |
| Index rebuild | `rebuild-index` output matches the incrementally maintained index |
| Startup | < 1 s for a medium site (< 1 000 posts) on a 2 GHz 4-core baseline |
| Request latency | p95 < 50 ms with local cache, including while agent tasks run or the model endpoint is down |
| Idle footprint | < 50 MB memory, near-0 % CPU |
| Large rebuild | 10 000 pages in < 60 s |
| Optional features | Disabled modules add < 2 % runtime memory |
| Offline admin | All operations except synchronization work without a network |
| Error transparency | 100 % of recoverable errors produce actionable messages |
| Extension API | 0 runtime panics caused by extension API misuse |
| Feedback loop | `cargo test` completes in < 60 s on developer hardware |
| Agent traceability | 100 % of agent tasks record trigger, model interactions, proposals, and outcome |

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
6. Every new database with its classification, owner crate, and backup or rebuild procedure
   (Principle IV).
7. Trust boundaries, capabilities, agent write paths, and request-path model exposure it touches
   (Principles V, VI, IX).
8. Which quality targets it affects and how each is verified.

### Merge gates

- `cargo fmt --check` and `cargo clippy` clean.
- All tests pass, including: the `cargo metadata` dependency-graph test; invariant tests for the
  model-free request path; the model-disabled acceptance suite; the index-rebuild equivalence test.
- `dyn` check passes against the reviewed allowlist.
- `cargo-deny` (advisories, licences, bans, duplicates) and `cargo-audit` pass.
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
  or IX are not permitted. Principle-specific exception processes (e.g. the `dyn` allowlist,
  micro-crate approval) still require this record.
- Amendments are made through a pull request that updates this file (via `/speckit-constitution`),
  the affected `docs/arc42/` sections, and any dependent templates in the same change.
- Versioning follows semantic versioning: MAJOR for removing, renumbering, or redefining a
  principle; MINOR for adding a principle or materially expanding guidance; PATCH for
  clarifications and wording.
- Compliance is reviewed at every pull request and in a quarterly architectural risk audit.

**Version**: 2.0.0 | **Ratified**: 2026-12-14 | **Last Amended**: 2026-12-14
