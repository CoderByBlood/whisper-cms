# 02 — Audit & Redesign Recommendations for Unfinished Features (41–80)

Back to [Master Executive Index](README.md) · Previous: [01 — Architecture & Implementation Evaluation](01-architecture-and-implementation-eval.md) · Next: [03 — Market Analysis](03-market-analysis.md)

**Executive Assessment (`INFERRED` from `READ` + `RAN`)**:
WhisperCMS is ~50% through its feature list (41 features implemented: `01–40` + `81`; 40 features planned: `41–80`, `READ`: [docs/features.md](../docs/features.md)). **Executing Features 41–80 in their written order under Constitution v6.0.0 is the single largest threat to the project.** All four independent model families converged unanimously that Phases 3–6 contain **hard architectural contradictions** that cannot be coded through without either violating the constitution, inverting the server's security model, failing GDPR erasure, or burning 18–36 months on six native apps before a single non-Git user can publish or import a site.

---

## 1. Structural Contradictions That MUST Be Resolved Before Starting Phase 3

### 1.1 The 6-Platform Native Admin + 100% Zero-Exclusion Coverage + iOS App Store Trap (`Features 41–56`)
*Remediation PRs: [`[#73a682]`](remediation/73a682-constitution-v7-and-guardrail-recalibration.md), [`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md) · Consensus: 4/4 Unanimous.*

- **What is mandated (`READ`)**:
  - [.specify/memory/constitution.md](../.specify/memory/constitution.md) Principles XII.1 (`L306-308`), XVII.1–4 (`L421-426`), and XVIII.2/5 (`L439-450`), plus [docs/features.md](../docs/features.md) Feature 43 (`L509-511`): native offline admin clients on **macOS, Windows, Linux, Android, iOS, and iPadOS** (*"Every later admin feature ships on all six platforms"*), with **100% zero-exclusion line/region/function coverage** merged across desktop and mobile emulator/simulator CI (`Feature 41`).
- **Why it breaks on contact (`READ` + `INFERRED`)**:
  1. **Apple App Store Review Guidelines 2.5.2 & 4.7 rejection (`R-23`)**: Feature 48 (`docs/features.md:548-551`, `READ`) downloads third-party `.wasm` themes and plugins from Git repositories (or a marketplace, Feature 79) and executes them inside the iOS/iPadOS app via `wasmi`. Using an interpreter avoids iOS's W^X JIT kernel restriction, **not** App Store Guideline 2.5.2 (banning downloaded executable/interpreted code outside WebKit/JSC that alters app behavior, `READ` external research). Outside the EU, no viable alternative iOS distribution exists (`INFERRED`).
  2. **Core admin crates do not even build for mobile (`READ`)**: [Cargo.toml](../Cargo.toml) (`L144`) defines `admin-client-crates` **without `adapter-policy`** (`TD-15`: `cedar-policy` pulls `stacker` C/assembly) and **without `adapter-git`** (`gix` + `reqwest` + `aws-lc-rs`), while `crates/adapter-secrets/src/keys.rs:16-28` routes Android to `unsupported.rs` (`TD-16`). An admin client that can neither read/write Git nor evaluate Cedar policy cannot function (`INFERRED`).
  3. **CI macOS cap & unmeasurable GUI coverage (`R-24`, `READ`)**: [.github/workflows/ci.yml](../.github/workflows/ci.yml) (`L26-48`) already uses GitHub Actions' 5-macOS concurrency cap on desktop jobs alone, and `R-24` admits mobile emulator LLVM profraw merging is unproven. Enforcing 100.00% region coverage over 6 native GUI toolkits, OS file/photo dialogs, and touch/RTL layouts will stall every editorial feature 5× (`INFERRED`).

### 1.2 The GDPR Art. 15/17 & Blind Comment Moderation Deadlock (`Features 59, 61–64`)
*Remediation PRs: [`[#73a682]`](remediation/73a682-constitution-v7-and-guardrail-recalibration.md), [`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md) · Consensus: 4/4 Unanimous.*

- **What is mandated (`READ`)**:
  - Principle X.6 (`constitution.md:263-265`): *"Visitor personal data (names, email addresses, IP addresses) MUST NOT be committed to Git. It is held only in the operational store..."*
  - Principle XII.1 (`constitution.md:306-308`) & [docs/arc42/07_deployment_view.md](../docs/arc42/07_deployment_view.md) (`L109`): *"There is no remote admin API; admin clients and servers synchronize content, configuration, and change-proposal review through Git."* *"Admin clients hold no operational store."*
  - Feature 59 (`docs/features.md:645`): pushes pending proposals *"without visitor personal data, to the review branch"*; Feature 62 (`L675-678`) commits approved comment text to `main`; Feature 63 (`L683-687`) moderates comments in the admin client via `review`; Feature 64 (`L692-695`) exports and erases visitor personal data *"without rewriting Git history"*.
- **Why it is mathematically deadlocked (`INFERRED` from `READ`)**:
  1. **Impossible offline GDPR export/erasure**: When `alice@example.com` requests GDPR Art. 15 export or Art. 17 erasure, her email exists *only* on the server's `ops/` disk. The admin client has no operational store and no remote API to resolve `alice@example.com` → pseudonymous ID, cannot commit `erase alice@example.com` to Git without violating Principle X.6, cannot receive the exported PII archive back over Git without violating Principle X.6, and cannot confirm erasure completed offline.
  2. **Blind moderation**: Moderating comments on `review` without sender name, email, or IP strips the primary anti-spam/impersonation signals and makes *"approve trusted commenters automatically"* (`Feature 63`) impossible to express in Git-versioned `policy/` without storing PII in Git.
  3. **Free-form comment bodies contain PII**: Visitors routinely write names, emails, phone numbers, employers, and personal facts inside the comment text itself. Pushing unmoderated comment bodies to `review` (`F59`) or approved comment bodies to `main` (`F62`) bakes visitor PII permanently into immutable Git history where `AD-048` forbids history rewrites!

### 1.3 Production Server Threat-Model Inversion, `judge.rs` Conflict & Missing `gix` Push (`Features 45, 49, 58–59, 62`)
*Remediation PRs: [`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md), [`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md), [`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md) · Consensus: 4/4 Unanimous (`gix` push verified `RAN`).*

1. **Threat-model inversion (`R-50`, `READ` / `INFERRED`)**: In Phases 0–2, `whisper serve` is **Git-read-only** — compromising the public web process cannot alter the repository. Phase 4 (`Features 58, 59, 62`) requires `whisper serve` to hold **both a hot commit-signing private key and a write-capable Git remote token** to commit and push to `review` and `main`.
2. **Direct code conflict with `judge.rs` and `Action::allowed_kinds` (`READ`)**:
   - `crates/domain/src/policy/action.rs:168-174` restricts `Action::RepositoryChange` exclusively to `ADMIN` (`ProposalSubmit` → `EXTENSION`; `ProposalRecord | ProposalApply` → `SYSTEM`).
   - `crates/application/src/repository/judge.rs:51-58` and `domain/src/policy/set.rs:262` verify commit signatures **only** against `AdminIdentity` keys — neither `system:server` nor `extension:*` can sign valid Git commits today, colliding with Constitution V.3 (*"Applied changes to content or configuration MUST become Git commits attributed to the extension identity"*).
3. **`main` / `review` push races & `TD-21` forge merge refusal (`READ` / `INFERRED`)**: Having the server daemon and human editors concurrently push fast-forward-only (`AD-048`) commits onto `main` and a single shared `review` branch guarantees chronic non-fast-forward conflicts (`R-18`), while `TD-21` currently refuses standard GitHub/GitLab/Forgejo PR merge commits.
4. **`gix 0.91.0` cannot push (`RAN`)**: Direct inspection of `gix-0.91.0/src/remote/` confirmed zero `push` implementation, blocking Features 45, 49, and 59 unless bridged via an isolated `git` push adapter behind a port ([`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md)).

### 1.4 Comment Commit Churn (`F62`), Proposal-Per-Counter Overhead (`F60` vs. `IV.4`), Missing Durable `ContentId`, SHA-1 Lock-In & Custom Distributed DB (`F65`)
*Remediation PRs: [`[#1b998b]`](remediation/1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md), [`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md), [`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md).*

- **365k/year comment commit churn (`F62`, `INFERRED`)**: Committing each approved comment to `main` triggers webhook fetch, full cross-item site validation (`TD-69`), Tantivy indexing, sitemap rewrites (`TD-68`), and linear degradation of startup history walks (`TD-34`).
- **Counter/form proposal overhead & `IV.4` cross-store non-atomicity (`F60`, `READ` / `INFERRED`)**: Note that `docs/arc42/05_building_block_view.md:355` (`READ`) clarifies approved extension-store writes are applied by the host to the extension store rather than creating Git commits; however, routing every page-view counter increment through durable proposal + Cedar + audit tables violates Principle VIII (Zero-Cost Abstractions), and splitting `adapter-ops` audit commits from a separate extension-data store without cross-store transactions (`Principle IV.4`) creates crash split-brain.
- **Path-only `ContentId` & 20-byte SHA-1 `ObjectId` (`READ`)**: `crates/domain/src/content/id.rs:94-98` (`kind + path`) breaks revisions, comments, and imports across move+edit or path reuse, and `crates/domain/src/repository/id.rs:9-28` hardcodes 20-byte SHA-1 ahead of Git 3.0's Spring 2027 SHA-256 default ([`[#1b998b]`](remediation/1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)).
- **Reinventing a distributed database in Feature 65 (`READ` / `INFERRED`)**: Custom mTLS write forwarding, embedded read-replica sync, primary failover/fencing, and disconnected replica submission queues (`AD-033`, `R-51`) constitute a multi-month distributed database project unnecessary for 99% of single-origin + CDN deployments ([`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md)).

### 1.5 Process & Guardrail Bottlenecks Already Distorting Code
*Remediation PR: [`[#73a682]`](remediation/73a682-constitution-v7-and-guardrail-recalibration.md).*
- `100%` zero-exclusion LLVM region coverage has already forced a hidden `whisper self-test --swap` CLI flag into the production binary (`crates/whisper/src/swap.rs:134-138`, `READ`) and combinator chaining specifically written to collapse error regions (`crates/adapter-index/src/lists.rs:3-5`, `crates/application/src/secrets/use_cases.rs:294, 372`, `READ`).
- `crates/xtask/tests/it/doc_engine.rs` bans naming the retired KV index engine in comparisons (`READ`), `crates/xtask/src/source_rules.rs:413-595` scrapes `.rs`/`.ts` formatting delimiters (`READ`), and `TD-60` blocks SDK/theme PRs on one human's offline signing key (`READ`).

---

## 2. Proposed Constitutional Amendments (v7.0.0 Summary)

Full PR blueprint in [`[#73a682]`](remediation/73a682-constitution-v7-and-guardrail-recalibration.md). None of these amendments weaken **Principle VII (Safety first)** or **Principle IX (Untrusted sandboxed extensions)**:

| Principle | Current Rule (v6.0.0, `READ`) | Recommended v7.0.0 Amendment (`INFERRED`) |
| --- | --- | --- |
| **IV.1 & IV.4** | Derived store *"deletable at any time"*; separate extension-data adapter with no cross-store transactions. | Clarify derived stores must not be truncated/deleted while `mmap`'d by a live server; house scoped per-extension operational tables inside `adapter-ops` SQLite for atomic audit + write transactions. |
| **V.2 & X.2 / X.6** | All extension data writes go through proposals; comments committed to Git; server pushes `review` & `main`. | Reserve Change Proposals for content/config mutations; provide direct quota-bounded capability writes for extension operational data; keep **all** visitor submissions & comment bodies in `adapter-ops` SQLite (never Git); keep `whisper serve` read-only on `main` and use isolated `proposal/<id>` branches for automated proposals. |
| **XII.1 & XVIII.2/5** | 6 native apps mandatory for every feature; zero remote operational channel. | Permit `whisper admin` loopback Web UI (`127.0.0.1` + session token + `Host`/`Origin` checks) and optional desktop Tauri v2 shell; separate Git-only **Editorial Admin** from server CLI / opt-in mTLS/Ed25519 **Operational Admin** (for PII/moderation/GDPR); make mobile apps post-v1.0 optional targets. |
| **II, XVI.5, XVII** | Workspace-wide `dyn` ban, `#[cfg(test)]` ban, and 100% zero-exclusion coverage across all UI/CLI/I/O code. | Keep 100% contract coverage on `domain`, policy/git/security core, and sandboxes; add audited `allowlist.toml` coverage exclusions for unreachable OS faults (removing `self-test --swap`); set 85–90% E2E/integration gates on UI/CLI/I/O shells; scope `dyn` ban to request hot paths; allow pure internal algorithm unit tests. |

---

## 3. Recommended Wave-by-Wave Re-Sequencing (Months Instead of Years)

### Wave 0 — Pre-Phase 3 Hardening & Foundations (~2–3 Weeks)
1. Merge P0/P1 Phase 0–2 security, DoS, and recovery PRs: [`[#a996ee]`](remediation/a996ee-template-guard-and-page-csp-hardening.md), [`[#f3e8ba]`](remediation/f3e8ba-http-egress-room-and-slow-read-bounds.md), [`[#fdb292]`](remediation/fdb292-webhook-notice-isolation-and-fallback-sync.md), [`[#32ca35]`](remediation/32ca35-proxy-visitor-fail-closed-and-ingress-hardening.md), [`[#30f6e4]`](remediation/30f6e4-item-level-commit-authorization-and-policy-guards.md), [`[#7d90b9]`](remediation/7d90b9-extension-quarantine-isolation-and-wasm-eager-prep.md), [`[#f35845]`](remediation/f35845-outbound-proxy-egress-and-async-dns-isolation.md), [`[#c3d120]`](remediation/c3d120-secrets-atomic-locking-and-platform-key-hygiene.md), [`[#84f095]`](remediation/84f095-git-transport-timeouts-redirect-auth-and-checkout-safety.md), [`[#12615a]`](remediation/12615a-markup-comment-scanner-and-sanitizer-index-versioning.md), [`[#ae2d58]`](remediation/ae2d58-publishing-freeze-prevention-and-pull-recovery.md), [`[#24a16e]`](remediation/24a16e-acme-certificate-continuity-and-served-marker.md), [`[#4ee6cb]`](remediation/4ee6cb-swap-lifecycle-cancellation-and-graceful-shutdown.md), [`[#0530fb]`](remediation/0530fb-streaming-media-cache-compression-and-asset-digests.md), [`[#b5795b]`](remediation/b5795b-tantivy-index-io-container-perms-and-compaction.md), [`[#ff93af]`](remediation/ff93af-observability-allocator-sdk-and-release-packaging.md).
2. Ratify Constitution v7.0.0 ([`[#73a682]`](remediation/73a682-constitution-v7-and-guardrail-recalibration.md)) and land durable `ContentId`, SHA-256-capable `ObjectId`, content-backed author profiles, code-less themes, and `RuntimePorts` bundling ([`[#1b998b]`](remediation/1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)).

### Wave 1 — **v0.1 Launch**: Complete Local-First Publishing + External AI-Agent Guardrails + WordPress Migration (~6–8 Weeks)
- **Editorial Admin & Push ([`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md))**: `whisper admin` loopback Web UI (`F42` redesigned), system-`git` push + OS-keystore auto-provisioned Ed25519 keys + guided conflict UI (`F45`), opt-in tiered forge PR merge trust (`TD-21`), content lists (`F46`), schema-driven Markdown editor (`F47`), live in-process preview (`F48`), revisions/restore (`F50`), local media library (`F51`), essential site settings (`F55`), and `whisper health` diagnostics (`F76`).
- **External AI-Agent Safe Publishing Wedge ([`[#30f6e4]`](remediation/30f6e4-item-level-commit-authorization-and-policy-guards.md) + [`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md) Stage 1)**: `contributor`/`author`/`editor` item-level commit verification + 1-command agent key onboarding (*"Give Claude/Codex its own SSH key — it can write drafts and cannot publish"*).
- **Migration & Zero-Lock-In Escape Hatches ([`[#f3a7b6]`](remediation/f3a7b6-wordpress-wxr-import-migration-report-and-static-export.md))**: WordPress WXR content & menu import + legacy `/?p=123` redirects + honest migration readiness report (`F70`, `F71` menus), portable export (`F72`), static HTML snapshot (`F73`), and `whisper config upgrade` (`F77`).

### Wave 2 — **v0.2**: SQLite Operational Store, Privacy-Safe Comments/Forms & Extension Admin (~5–7 Weeks)
- **SQLite `adapter-ops` & Privacy-Clean Interactive Features ([`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md))**: Process-level SQLite WAL store + durable outbox (`F57`), scoped extension operational tables (`F60`), visitor submissions (`F61`), SQLite-stored comments & moderation (`F62–63` redesigned — zero comment PII in Git, zero server `main` signing key!), WXR comment import (`F71` remainder), and `whisper privacy export/erase` + opt-in authenticated Operational Channel (`F64`).
- **Team & Extension Management**: Environment promotion UI (`F49`), extension install/grant UI (`F52`), theme switcher/customizer (`F54`), admin user/role UI (`F56`), signed update checks (`F78`), and read-only Headless JSON API (`F74`).

### Wave 3 — **v0.3**: Scheduled Automation & Policy-Governed Embedded Agents (~4–6 Weeks)
- **Automation & Agents ([`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md) Stage 2)**: Scheduled system events (`F66`), Change Proposals (`F58`), isolated `proposal/<id>` branches (`F59` redesigned), local + worker Agent Runtime (`F67`), `adapter-models` Model Gateway (`F68`), Agent Work Review UI with full traces (`F69`), and precomputed oEmbeds (`F75`), plus optional Tauri v2 desktop packaging and Admin L10N/RTL (`F44`).

### Deferred Post-PMF / Cut From Core Scope
- **Features 41 & 43** (Android/iOS/iPadOS native apps + mobile simulator coverage gate) — revisit only after desktop PMF, as a thin companion or PR-review client without downloaded Wasm execution.
- **Feature 53** (Declarative admin UI DSL for plugins) — wait until real third-party plugins exceed manifest JSON Schema settings (`F29`).
- **Feature 65** (Custom multi-instance mTLS forwarding, embedded replica sync & disconnected queues) — scale reads via CDN / stateless read-only Git-polling replicas; use a Postgres adapter behind `OperationalStore` if multi-writer HA is ever funded by enterprise customers.
- **Features 79 & 80** (Extension marketplace & multi-site single-process hosting) — defer until single-site adoption and third-party extensions exist; containers/systemd isolate multi-site hosts cleanly today.

---

## 4. Complete Feature-by-Feature Disposition Matrix (Features 41–80)

| Feature | Current Phase | Recommended Wave | Disposition & Required Redesign |
| --- | --- | --- | --- |
| **41** Mobile build & test pipeline | Phase 3 | **Defer Post-v1.0** | Remove from v0.1 critical path (`R-23`, `R-24`, `TD-15`, `TD-16`); see [`[#73a682]`](remediation/73a682-constitution-v7-and-guardrail-recalibration.md). |
| **42** Admin client shell on desktop | Phase 3 | **Wave 1 (v0.1)** | Redesign as `whisper admin` loopback Web UI (`127.0.0.1` + optional Tauri v2 shell later); see [`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md). |
| **43** Admin client on mobile | Phase 3 | **Defer Post-v1.0** | Drop 6-platform parity mandate; phones can use GitHub/Forgejo web PRs via opt-in tiered forge trust ([`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md)). |
| **44** Admin client localization | Phase 3 | **Wave 3 (v0.3)** | Keep i18n-ready string keys in `whisper admin` HTML/CSS logical properties from Wave 1; ship full translation/RTL pack in v0.3. |
| **45** Committing & synchronizing | Phase 3 | **Wave 1 (v0.1)** | Build first in Wave 1: pure-Rust commit/SSH-sign + isolated system-`git` push adapter + OS-keystore key auto-gen; see [`[#cda2d2]`](remediation/cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md). |
| **46** Content lists | Phase 3 | **Wave 1 (v0.1)** | Ship in `whisper admin`, backed by durable `ItemUuid` ([`[#1b998b]`](remediation/1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)). |
| **47** Content editor | Phase 3 | **Wave 1 (v0.1)** | Core MVP schema-driven front-matter + Markdown editor + local autosave in `whisper admin`. |
| **48** Local preview | Phase 3 | **Wave 1 (v0.1)** | Reuse `whisper serve` rendering + `wasmi` sandbox directly inside `whisper admin` on desktop. |
| **49** Environment promotion | Phase 3 | **Wave 2 (v0.2)** | Build after single-branch publishing is proven and branch-aware Cedar context lands. |
| **50** Revisions and history | Phase 3 | **Wave 1 (v0.1)** | Ship basic file/UUID revision diff & restore-as-new-commit in `whisper admin`. |
| **51** Media management | Phase 3 | **Wave 1 (v0.1)** | Local repository media upload/picker + alt-text enforcement first; external media-provider UI later. |
| **52** Extension management | Phase 3 | **Wave 2 (v0.2)** | CLI `whisper extension install` suffices for v0.1; add visual capability-grant review screen in v0.2. |
| **53** Declarative extension admin UI | Phase 3 | **Defer (v1.1+)** | Manifest config schema forms (`F29`) cover early plugins without inventing a custom UI DSL. |
| **54** Theme switching & customizer | Phase 3 | **Wave 2 (v0.2)** | Ship in v0.2 alongside code-less standalone theme support ([`[#1b998b]`](remediation/1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)). |
| **55** Site settings | Phase 3 | **Wave 1 (v0.1)** | Essential settings form (title, tagline, permalinks, front page, menus) in `whisper admin`. |
| **56** Admin user & role management | Phase 3 | **Wave 2 (v0.2)** | Ship CLI `whisper policy` helpers in v0.1 ([`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md)) and visual role screen in v0.2. |
| **57** Operational store | Phase 4 | **Wave 2 (v0.2)** | Embedded SQLite WAL (`rusqlite` bundled), long-lived process-level service + durable outbox; see [`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md). |
| **58** Change proposals & decisions | Phase 4 | **Wave 3 (v0.3)** | Scope strictly to content/config proposals (not counters/comments); keep `whisper serve` read-only on `main`. |
| **59** Review branch & approval | Phase 4 | **Wave 3 (v0.3)** | Redesign around per-proposal `proposal/<id>` branches/PRs instead of one racing `review` branch; see [`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md). |
| **60** Extension data storage | Phase 4 | **Wave 2 (v0.2)** | Direct quota-bounded, capability-gated scoped SQLite tables inside `adapter-ops`; see [`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md). |
| **61** Visitor submissions | Phase 4 | **Wave 2 (v0.2)** | Persist directly in `adapter-ops` SQLite with rate limits & plugin spam verdicts; zero Git commits. |
| **62** Comments | Phase 4 | **Wave 2 (v0.2)** | Redesign: store comment bodies & metadata 100% in SQLite (never Git!) so free-form PII is erasable; see [`[#175d8c]`](remediation/175d8c-sqlite-operational-store-comments-and-gdpr-channel.md). |
| **63** Comment moderation | Phase 4 | **Wave 2 (v0.2)** | Redesign: moderate with full sender context via server CLI or opt-in authenticated Operational Channel. |
| **64** Privacy tools | Phase 4 | **Wave 2 (v0.2)** | Transactional SQLite GDPR Art. 15 export & Art. 17 erasure via `whisper privacy` + Operational Channel. |
| **65** Multi-instance deployments | Phase 4 | **Defer / Cut** | Do **not** build custom distributed DB replication; use CDN / stateless read-only Git replicas ([`[#337bb8]`](remediation/337bb8-proposal-branch-agents-and-defer-custom-replication.md)). |
| **66** Scheduled system events | Phase 5 | **Wave 3 (v0.3)** | Single-writer scheduled background triggers with budgets & durable outbox. |
| **67** Agent runtime | Phase 5 | **Wave 3 (v0.3)** | Support both local `whisper agent run` and background worker execution (`TD-11`); external SSH-key agents ship in **Wave 1**! |
| **68** Model gateway | Phase 5 | **Wave 3 (v0.3)** | `adapter-models` with per-agent budgets, secret isolation & `R-34` direct-LLM `call-services` audit warning. |
| **69** Agent work review | Phase 5 | **Wave 3 (v0.3)** | Inspect trigger, model prompts/outputs, token spend, and `proposal/<id>` diff in `whisper admin`. |
| **70** WordPress import: content | Phase 6 | **Wave 1 (v0.1)** | **Pull forward!** WXR content/authors/media + `/?p=123` legacy redirects + readiness report ([`[#f3a7b6]`](remediation/f3a7b6-wordpress-wxr-import-migration-report-and-static-export.md)). |
| **71** WordPress import: menus/comments | Phase 6 | **Split W1 / W2** | Import menus in Wave 1 (`F70`); import WXR comments into SQLite `adapter-ops` in Wave 2 (`F62`). |
| **72** Content export | Phase 6 | **Wave 1 (v0.1)** | **Pull forward!** Portable files/WXR export removes lock-in fear for early design partners. |
| **73** Static snapshot | Phase 6 | **Wave 1 (v0.1)** | **Pull forward!** `whisper snapshot` gives an instant static-CDN deploy option & disaster fallback ([`[#f3a7b6]`](remediation/f3a7b6-wordpress-wxr-import-migration-report-and-static-export.md)). |
| **74** Headless read API | Phase 6 | **Wave 2 (v0.2)** | Low-risk read-only JSON API over indexed published content. |
| **75** Embeds | Phase 6 | **Wave 3 (v0.3)** | Off-request-path oEmbed artifact resolution once scheduled/background tasks (`F66`) exist. |
| **76** Site health & diagnostics | Phase 6 | **Wave 1 (v0.1)** | **Pull forward!** `whisper health` reporting served/checked-out/verified commits, index generations, disk headroom & quarantines. |
| **77** Config versioning & migration | Phase 6 | **Wave 1 (v0.1)** | **Pull forward!** Explicit `schema_version` in `site.toml` + `whisper config upgrade` before external pilots. |
| **78** Updates | Phase 6 | **Wave 2 (v0.2)** | Document binary upgrade/rollback in Wave 1 ([`[#ff93af]`](remediation/ff93af-observability-allocator-sdk-and-release-packaging.md)); add extension update UI in Wave 2. |
| **79** Extension marketplace | Phase 6 | **Defer Post-v1.0** | Premature before a first-party gallery of 5–10 useful extensions exists in Git. |
| **80** Multiple sites per server | Phase 6 | **Defer Post-v1.0** | Separate processes/containers behind Caddy/Nginx isolate sites with smaller blast radius today. |
