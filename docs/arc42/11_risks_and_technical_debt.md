# 11 Risks and Technical Debt
## 11.1 Overview
**Summary:**
WhisperCMS is intentionally designed to minimize systemic risk through deterministic, sandboxed, and version-controlled architecture.
However, any evolving system faces implementation, integration, and ecosystem risks that must be explicitly managed.

This section outlines:
- Architectural risks (strategic, systemic, or technological),
- Technical debts (known trade-offs accepted for progress),
- Mitigation and monitoring strategies.

## 11.2 Architectural Risks

| ID | Risk | Description | Potential Impact | Mitigation |
| --- | ---- | ----------- | ---------------- | ---------- |
| **R-01** | **Sandbox Escape** | Untrusted plugin gains access outside its declared capabilities. | Compromised system integrity or data leak. | Enforce WebAssembly capability controls; fuzz and penetration test every release; integrate static sandbox verifier. |
| **R-02** | **Git Synchronization Conflict** | Concurrent admin commits create merge conflicts or inconsistent server state. | Site may serve outdated content or require manual resolution. | Enforce branch-based workflow (`staging`, `preview`, `main`); detect conflicts on server pull; auto-rollback to last known valid commit. |
| **R-03** | **Event Bus Overload** | Too many concurrent plugin events cause delays. | Latency spikes or blocked requests. | Asynchronous event execution; per-plugin timeouts; load metrics and backpressure using bounded channels. |
| **R-04** | **Performance Degradation in Large Sites** | Content-index or Git commit overhead grows with site size. | Slow startup or high CPU under load. | Incremental content ingestion; background reindexing; choose the content-index engine for measured access patterns; benchmark large-site scenarios in CI. |
| **R-05** | **Configuration Drift** | Admin modifies local settings without committing to Git. | Unsynchronized or unreproducible environments. | Enforce commit-before-restart; auto-detect local changes; warn user before unsynced shutdown. |
| **R-06** | **Dependency Supply Chain Vulnerabilities** | Crate ecosystem dependency introduces security flaw. | System compromise or crash. | Continuous `cargo-audit` and `cargo-deny` scans; pinned crate versions; maintenance, licence, and advisory bar for every new crate (AD-020); prefer crates that forbid `unsafe`; vendor critical crates when necessary. |
| **R-07** | **Policy Misconfiguration** | Incorrect authorization policy blocks or permits unintended access. | Security breach or loss of service. | Ship policy validator CLI; provide sample templates and pre-flight checks. |
| **R-08** | **Git Repository Corruption** | Unexpected OS or filesystem failures corrupt local Git repo. | Startup failure or data loss. | Daily backup; verify repo integrity on startup; rebuild from remote origin if checksum mismatch. |
| **R-09** | **Admin Client / Server Divergence** | Differences in version or schema between admin and server. | Incompatible commits or failed syncs. | Version negotiation via manifest; pre-push validation; schema migration scripts. |
| **R-10** | **Complexity of Cross-Platform Builds** | Maintaining the server on macOS, Windows, and Linux, and admin clients on those plus Android, iOS, and iPadOS, including app-store distribution. | Release delays or inconsistent behavior across platforms. | Platform-independent `domain` and `application`; platform code confined to adapters; CI build and test matrix with devices, emulators, or simulators; nightly cross-platform testing. |
| **R-11** | **Model Interaction on the Request Path** | A defect lets request handling perform or wait for a model interaction. | Unpredictable latency; delivery depends on an external model. | Model gateway unavailable to request-path handlers; invariant tests in CI; latency benchmarks with agent tasks running. |
| **R-12** | **Agent Steered by Model Output** | Model output or processed content leads an agent to issue harmful commands within its granted capabilities. | Unwanted or misleading content changes are committed. | Treat model output as untrusted; validate every command against schema and policy; grant least-privilege capabilities; attribute commits to the extension identity; apply the same branch and promotion rules as any other change; roll back through Git. |
| **R-13** | **Content Disclosure to Model Endpoints** | An agent sends unpublished content or configuration to an external model. | Data leaves the site owner's control. | Model access only through the gateway with an explicitly granted capability; policy checks at the gateway; trace of every model interaction; option of a model endpoint on the same machine. |
| **R-14** | **Runaway Agent Tasks** | Agent tasks loop, pile up, or consume excessive model usage. | Resource exhaustion or unexpected model cost. | Agent budgets covering execution and model usage; concurrency limits in the agent runtime; usage limits at the gateway; circuit breaking for model endpoints. |
| **R-15** | **Operational Store Loss** | The authoritative operational store is corrupted or lost. | Pending proposals, approvals, and audit history are lost. | Crash-safe durability; scheduled backups with tested restores; forward-only migrations; nothing derivable from Git is stored only there. |
| **R-16** | **Approval Fatigue** | Human approval by default produces a backlog, or approvals become rubber stamps. | Slow publishing, or unwanted changes approved without real review. | Clear proposal diffs, reasoning, and traces in admin clients; narrowly scoped, logged auto-approval policies for low-risk cases; audit of approval patterns. |
| **R-17** | **Coverage Without Verification** | The 100 % coverage gate encourages tests that execute code without asserting on contracts, or slows the test suite. | False confidence; slower feedback. | Contract-only tests; scheduled mutation testing; removal of unreachable code; monitoring of the < 60 s feedback-loop target. |

## 11.3 Technical Debts (Accepted Trade-offs)

| ID | Technical Debt | Justification | Impact | Planned Resolution |
| --- | -------------- | ------------- | ------ | ------------------ |
| **TD-01** | **Limited Hot-Reloading of Extensions** | Safety-first design forbids dynamic loading post-startup. | Slower developer iteration. | Future safe reload protocol using precompiled sandbox cache. |
| **TD-02** | **Sandbox Overhead** | Each WebAssembly sandbox initialization adds small startup cost. | Slightly longer plugin load times. | Pool and reuse sandbox instances per extension with scope reset. |
| **TD-03** | **Manual Merge Resolution** | Git remains human-managed for conflict resolution. | User training required. | Build guided merge UI in admin clients (future release). |
| **TD-04** | **Limited Real-Time Collaboration** | No API synchronization by design. | Users can’t co-edit simultaneously. | Optional extension layer for real-time preview (never core). |
| **TD-05** | **High Binary Size** | Static linking of Rust + dependencies (~50–70 MB). | Larger distribution footprint. | Optimize builds with LTO and feature gating per target. |
| **TD-06** | **Lack of Full i18n Framework** | Locale independence prioritized. | No built-in translation tooling. | Implement as optional extension after v1.0. |
| **TD-07** | **Partial Marketplace Integration** | Marketplace logic external to core. | Manual discovery for extensions. | Gradual integration through federated Git registries. |
| **TD-08** | **Limited Observability UI** | Tracing exposes telemetry but no dashboard. | Requires external log parsing. | Build optional “Tracing Explorer” admin client module. |
| **TD-09** | **Per-Instance Content Index** | Each instance builds its own derived content index from Git. | Duplicate computation across instances. | Investigate distributing a prebuilt index alongside the commit it was derived from. |
| **TD-10** | **Policy Authoring Complexity** | Policies require domain-specific syntax. | Learning curve for admins. | Provide UI-driven policy builder in admin clients. |
| **TD-11** | **Undecided Agent Task Placement** | Agent hosting was specified before deciding which runtime may commit agent results. | Server-side agent results and multi-instance coordination are unspecified; agent tasks could run redundantly. | Decide and record in section 09 (open points in section 07). |
| **TD-12** | **Interpreted Sandbox on iOS/iPadOS** | iOS and iPadOS prohibit JIT compilation, so the admin client's extension sandbox runs without one there. | Slower extension previews on those platforms. | Measure preview performance; keep extension work small and host-side heavy work in the host. |
| **TD-13** | **Undecided Operational Store Placement** | Proposals arise on servers (visitor submissions, server-side agents) but are approved in local-first admin clients with no remote admin API. | Server-side proposal workflows are unspecified. | Decide and record in section 09 (open points in section 07). |

## 11.4 Strategic Risks
**Summary:** Broader systemic or organizational risks.

| Risk | Description | Mitigation |
| ---- | ----------- | ---------- |
| **Ecosystem Maturity** | Rust CMS ecosystem smaller than PHP/JS equivalents. | Contribute core crates to open source; document APIs extensively. |
| **Adoption Barrier** | Rust toolchain unfamiliar to web developers. | Provide precompiled binaries and extension templates. |
| **Market Perception** | “Developer-centric” positioning may deter non-technical users. | Maintain WordPress-parity UX while emphasizing safety. |
| **Long-Term Maintenance** | Limited contributors could slow updates. | Modular architecture enables community extension development. |

## 11.5 Monitoring and Review
**Summary:** WhisperCMS maintains a proactive risk management cycle.

- **Risk Review Cadence:** quarterly architectural risk audit.
- **CI Checks:** security scanning (`cargo-audit`, `cargo-deny`), 100 % merged contract-test coverage, the platform build and test matrix, `dyn`/`unsafe` allowlist checks and Miri, performance regression benchmarks, invariant tests for the model-free request path.
- **Release Gate:** no new release unless all critical risks rated ≤ Medium.
- **Incident Logging:** structured event telemetry sent to optional remote endpoint.
- **Recovery Procedures:** documented Git rollback and cache rebuild steps for every deployment.

## 11.6 Risk Severity Matrix

| Severity | Description | Response Strategy |
| -------- | ----------- | ----------------- |
| **Critical** | Compromises safety or integrity. | Immediate fix; block release. |
| **High** | Affects performance or reliability. | Fix in next sprint; monitor. |
| **Medium** | Impacts UX or DX but not safety. | Schedule remediation. |
| **Low** | Cosmetic or documentation issue. | Backlog improvement item. |

## 11.7 Summary
**Summary:**
WhisperCMS’s major risks stem from its security-first isolation model, its distributed synchronization design, and its hosting of agents.
Its mitigations — sandboxing, version control, declarative policies, deterministic flows, and core-mediated model access — ensure that no single fault can compromise system safety.

**Result:**
The architecture remains resilient against untrusted code, including agents, synchronization drift, and scaling challenges while explicitly tracking known debts for structured resolution.
