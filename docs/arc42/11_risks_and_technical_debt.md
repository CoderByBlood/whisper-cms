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
| **R-12** | **Agent Steered by Model Output** | Model output or processed content leads an agent to submit harmful change proposals within its granted capabilities. | Unwanted or misleading content changes are committed. | Treat model output as untrusted; validate every change proposal against schema and policy; have the policy engine decide each one, holding uncovered change proposals for human approval; grant least-privilege capabilities; attribute commits to the extension identity; apply the same branch and promotion rules as any other change; roll back through Git. |
| **R-13** | **Content Disclosure to Model Endpoints** | An agent sends unpublished content or configuration to an external model. | Data leaves the site owner's control. | Model access only through the gateway with an explicitly granted capability; policy checks at the gateway; trace of every model interaction; option of a model endpoint on the same machine. |
| **R-14** | **Runaway Agent Tasks** | Agent tasks loop, pile up, or consume excessive model usage. | Resource exhaustion or unexpected model cost. | Agent budgets covering execution and model usage; concurrency limits in the agent runtime; usage limits at the gateway; circuit breaking for model endpoints. |
| **R-15** | **Operational Store Loss** | An authoritative store — the operational store or the extension data store — is corrupted or lost. | Pending change proposals, decisions, audit history, visitor display data, or extension data are lost. | Crash-safe durability; scheduled backups with tested restores; forward-only migrations; nothing derivable from Git is stored only there; pending change proposals that require human approval are also on the review branch. |
| **R-16** | **Overly Broad Auto-Apply Policies** | Policy decides routine change proposals so humans review only what policy requires; a policy that auto-applies too broadly lets harmful extension changes through without review. | Unwanted or harmful changes applied automatically. | Policies are declarative, versioned in Git, and changed only by humans; uncovered change proposals fail closed to human approval; every decision recorded with the policy that made it; policy validator and pre-flight checks (R-07); periodic audit of auto-applied changes; rollback through Git. |
| **R-17** | **Coverage Without Verification** | The 100 % coverage gate encourages tests that execute code without asserting on contracts, or slows the test suite. | False confidence; slower feedback. | Contract-only tests; scheduled mutation testing; removal of unreachable code; monitoring of the < 60 s feedback-loop target. |
| **R-18** | **Review-Branch Conflicts** | Several administrators, or a server and an administrator, commit to the review branch concurrently. | Delayed or conflicting change-proposal decisions. | Record decisions so that decisions on different change proposals never conflict; the server applies a change proposal only once and reports later conflicting decisions; conflicts surfaced in the admin client. |
| **R-19** | **Blue-Green Capacity** | Applying a configuration change starts a second instance alongside the running one. | Failed or delayed configuration rollouts on hosts without spare memory or ports. | Document the capacity requirement; the old instance keeps serving if the new one fails to become ready; idle-footprint target keeps a second instance small. |
| **R-20** | **Direct Push Bypassing Roles** | Someone with access to the Git remote pushes commits outside the admin client, bypassing its role checks. | Unauthorized content or configuration served. | Servers verify that every new commit is validly signed by a signer authorized by policy for the paths it changes; unauthorized commits are refused and reported, and the last verified commit keeps serving (AD-030). |
| **R-21** | **Signing Key Compromise** | A commit-signing key or an extension publisher's key is stolen or misused. | Forged commits or extension packages pass verification. | Signer authorization scoped to paths by policy; key rotation and revocation through versioned policy; extensions remain sandboxed and untrusted even when validly signed. |
| **R-22** | **Exfiltration Through Outbound Network** | An extension with an outbound network grant sends content or data to a third party. | Data leaves the site owner's control. | Outbound network is a separate capability granted only after review; requests are time-bounded, circuit-broken, and traced; no secrets or visitor personal data are exposed to extensions beyond their grants. |
| **R-23** | **App Store Rules on Downloaded Code** | iOS and Android admin clients run extension WebAssembly fetched from a site's Git repository. App store review rules restrict apps that download and run executable code. | The admin client is rejected from, or removed from, an app store. | Run extension code only in the interpreted sandbox, without native code generation (Principle XVIII.4); limit it to previewing the user's own site; review the current store rules before submission (feature 48, where extension code first runs in the admin client) and document alternative distribution where stores refuse. |
| **R-24** | **Mobile Coverage Tooling** | Collecting code coverage from tests run on Android emulators and iOS simulators may not be supported by Rust coverage tooling. | Platform-specific admin-client code cannot be shown to meet the 100 % coverage gate (Principle XVII.4). | Keep platform-specific code thin and in adapters; `domain` and `application` have none, so desktop coverage covers them; prove mobile coverage collection in feature 41 before the first admin client depends on it. |
| **R-25** | **One Process per Content Index** | `redb` lets only one process open a database file, so a second WhisperCMS process cannot read the content index while another has it open (AD-051). | `whisper rebuild-index` fails with exit status 75 while a server or another command uses the index; a server and the admin tools cannot share one site directory. | The refusal says to wait and try again; the server runtime (feature 18) rebuilds through its own handle, and each instance keeps its own site directory. |

## 11.3 Technical Debts (Accepted Trade-offs)

| ID | Technical Debt | Justification | Impact | Planned Resolution |
| --- | -------------- | ------------- | ------ | ------------------ |
| **TD-01** | **No Live Reloading of Server Extensions** | Safety-first design forbids changing a running server's extensions or configuration. | Slower iteration on a server. | Resolved by AD-027: configuration and extension changes are applied by a blue-green swap to a new instance, and admin clients may reload their preview sandbox for fast local iteration. |
| **TD-02** | **Sandbox Overhead** | Each WebAssembly sandbox initialization adds small startup cost. | Slightly longer plugin load times. | Pool and reuse sandbox instances per extension with scope reset. |
| **TD-03** | **Manual Merge Resolution** | Git remains human-managed for conflict resolution. | User training required. | Build guided merge UI in admin clients (future release). |
| **TD-04** | **Limited Real-Time Collaboration** | No API synchronization by design. | Users can’t co-edit simultaneously. | Optional extension layer for real-time preview (never core). |
| **TD-05** | **High Binary Size** | Static linking of Rust + dependencies (~50–70 MB). | Larger distribution footprint. | Optimize builds with LTO and feature gating per target. |
| **TD-06** | **No Multilingual Content Framework** | Locale independence prioritized; only the admin client UI and extension strings are localizable. | No built-in tooling for translating content. | Implement as optional extension after v1.0. |
| **TD-07** | **Partial Marketplace Integration** | Marketplace logic external to core. | Manual discovery for extensions. | Gradual integration through federated Git registries. |
| **TD-08** | **Limited Observability UI** | Tracing exposes telemetry but no dashboard. | Requires external log parsing. | Build optional “Tracing Explorer” admin client module. |
| **TD-09** | **Per-Instance Content Index** | Each instance builds its own derived content index from Git. | Duplicate computation across instances. | Investigate distributing a prebuilt index alongside the commit it was derived from. |
| **TD-10** | **Policy Authoring Complexity** | Policies require domain-specific syntax. | Learning curve for admins. | Provide UI-driven policy builder in admin clients. |
| **TD-11** | **Undecided Agent Task Placement** | Agent hosting was specified before deciding where agent tasks run. Server-side change proposals are now decided by policy and reviewed through the review branch (AD-026, AD-028). | Whether admin clients may run agent tasks is unspecified. On servers, agent tasks run only on the primary instance (AD-033). | Decide and record in section 09 (open points in 7.8). |
| **TD-12** | **Interpreted Sandbox on iOS/iPadOS** | iOS and iPadOS prohibit JIT compilation, so the admin client's extension sandbox runs without one there. | Slower extension previews on those platforms. | Measure preview performance; keep extension work small and host-side heavy work in the host. |
| **TD-13** | **Undecided Operational Store Placement** | Change proposals arise on servers (visitor submissions, server-side agents) but are approved in local-first admin clients with no remote admin API. | — | Resolved by AD-028: each server holds its own operational store and exchanges pending change proposals and decisions with admin clients on the review branch (see 7.8). |
| **TD-14** | **No TLS to Telemetry Collectors** | The OTLP exporter is built without TLS. rustls is now in the tree for Git over HTTPS (AD-048), so turning it on would cost little, but no remote collector needs it yet. | Telemetry to another host would cross the network unencrypted, so `https` is refused and remote collectors need an explicit opt-in. | Add TLS to OTLP export, with certificate verification, when remote collectors are needed; until then, run a collector on the host that forwards over TLS. |
| **TD-15** | **Cedar Not Yet Built for Mobile** | `cedar-policy` needs `stacker`, which compiles assembly with each target's C toolchain, so `adapter-policy` is left out of the `mobile` guardrail, which builds without platform SDKs. | An admin client on Android, iOS, or iPadOS could not evaluate policy locally. Nothing runs there before feature 41. | Feature 41 sets up mobile CI with the platform SDKs, adds `adapter-policy` to `admin-client-crates`, and fixes any build failure. |
| **TD-16** | **No Android Platform Key Store** | The Android keystore is reached through JNI with an application context, which only the admin client app (feature 41) provides, so `adapter-secrets` has no platform key source on Android. It still builds for Android. | An Android admin client must keep the secrets protection key in a key file, which is weaker than the platform store. Nothing runs there before feature 41. | Feature 41 adds the Android keystore as a platform key source; until then, use `secrets.key = "file"` on Android. |
| **TD-17** | **No SSH Git Remotes** | `gix` reaches SSH remotes only through the `ssh` program, which reads the user's SSH configuration and agent, so `whisper pull` refuses SSH addresses (AD-048). | Sites hosted only over SSH must offer HTTPS with a token. | A later feature adds SSH with a key from the secrets store and a pinned host key, without the user's SSH configuration. |
| **TD-18** | **Bitbucket Token User Name** | The token is sent as the password of `x-access-token`, which GitHub and GitLab accept; Bitbucket expects its own user name for access tokens. | A Bitbucket remote refuses the token. | Add a setting for the token's user name when a Bitbucket site needs it. |
| **TD-19** | **No RSA Signing Keys** | The pure-Rust `rsa` crate has an unfixed timing advisory (RUSTSEC-2023-0071), so it is left out of the tree and RSA keys are refused (AD-049). | Admins with only an RSA key must make an Ed25519 key to sign commits. | Accept RSA signatures when a verifier without the advisory is available. |
| **TD-20** | **No OpenPGP Signatures** | Only SSH signatures are verified (AD-049); OpenPGP and X.509 signatures are refused as unsupported. | Admins who sign with GnuPG must switch Git to SSH signing. | Add an OpenPGP verifier behind the `SignatureVerifier` port if sites need it. |
| **TD-21** | **Hosting-Service Merges Are Refused** | A merge or squash made with a hosting service's button is signed by the service, whose key belongs to no admin. | Pull requests must be merged on an admin's machine, signed, and pushed. | Decide with the change-proposal features whether a service key may merge commits that are each already accepted. |
| **TD-22** | **`arraydeque` Is Unmaintained** | `saphyr-parser`, which reads YAML front matter (AD-050), depends on `arraydeque`, a small fixed-capacity queue whose author no longer maintains it. No advisory is known. | A future advisory would have no upstream fix. | Watch `cargo deny` and `cargo audit`; replace it through `saphyr-parser` or a fork if an advisory appears. |
| **TD-23** | **`redb` Has One Principal Maintainer** | The content index's engine (AD-051) is developed mostly by one person, an approved exception to the dependency maintenance rule. | If it is abandoned, fixes and new platform support stop. | The engine is reached only through the `IndexStore` port and owned by `adapter-index`; the index is derived, so moving to another engine is a new adapter and one rebuild, with no data to migrate. |
| **TD-24** | **Live Updates Must Recompute Descendants' Visibility** | A page's `visible_from` folds in every page above it (AD-052), computed by a full rebuild. | When live content updates (feature 39) change one page, its descendants keep a stale `visible_from` unless they are rewritten too. | Feature 39 recomputes the subtree of each changed page in the same write transaction, and the index equivalence gate compares its result with a full rebuild. |
| **TD-25** | **Live Updates Must Re-Expand Archive Entries** | Each item's terms are stored expanded to their ancestors (AD-053), computed by a full rebuild. | When live content updates (feature 39) move or remove a term, or change an item's terms, archive entries and counts go stale unless every affected item is rewritten. | Feature 39 rewrites the entries and counts of every item under a changed term in the same write transaction, and the index equivalence gate compares its result with a full rebuild. |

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
Its mitigations — sandboxing, signed extensions and signer-verified commits, version control, declarative policies that decide every change proposal, deterministic flows, and gateway-mediated model access — ensure that no single fault can compromise system safety.

**Result:**
The architecture remains resilient against untrusted code, including agents, synchronization drift, and scaling challenges while explicitly tracking known debts for structured resolution.
