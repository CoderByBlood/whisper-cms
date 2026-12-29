# `[#337bb8]` Ship External Signed-Key AI Agent Workflow in v0.1, Redesign Embedded Agents Around `proposal/<id>` Branches, and Defer Custom Multi-Instance Replication (`Feature 65`)

| Field | Value |
| --- | --- |
| **ID** | `[#337bb8]` |
| **Slug** | `proposal-branch-agents-and-defer-custom-replication` |
| **Priority** | **P2 Strategic** |
| **Timing** | Two-Stage: Stage 1 Immediate (v0.1 External Agent Wedge via `[#30f6e4]`); Stage 2 Post-v0.2 (Features 58–59, 66–69 Redesigned; Feature 65 Deferred) |
| **Category** | Phase 5 & Scale Strategy — AI Agent Governance & Multi-Instance Architecture |
| **Affected Crates / Files** | `domain`, `application`, `whisper`, `docs/features.md` (Features 58, 59, 65, 66, 67, 68, 69; `AD-028`, `AD-033`, `R-18`, `R-34`, `R-50`, `R-51`, `TD-11`) |
| **Vendor Consensus** | **4-Vendor Harmonized Consensus** (All 4 vendors agreed Feature 65 custom replication is a multi-month distributed-DB trap to defer; Neon-Road & Claude identified policy-governed AI agents as WhisperCMS's sharpest 2026–2027 market differentiator; Claude, Codex & Grok proved v0.1 should ship core signed publishing first without waiting on the embedded Phase 5 runtime) |
| **Evidence Class** | `READ` (`.specify/memory/constitution.md` IV.8/V/VI/X.2, `docs/features.md` F58–59 & F65–69, `domain/src/policy/action.rs:168-174`), `INFERRED` (market timing & distributed-systems failure modes) |
| **Effort** | **S for Stage 1 (0 extra crates beyond `[#30f6e4]`); L for Stage 2 (~4 weeks in v0.3); Saves 3–6+ months by deferring Feature 65** |

Back to [Master Index](../README.md) · [Unfinished Roadmap Recommendations](../02-unfinished-roadmap-recommendations.md) · [Market Analysis](../03-market-analysis.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Resolving the Cross-Vendor Strategic Split on AI-Agent Timing
WhisperCMS's single strongest 2026–2027 market wedge is **cryptographically enforced AI-agent content governance** (*"Give an AI agent its own SSH key; it can write drafts or open proposals, and the serving layer cryptographically refuses unauthorized publication or config tampering, with zero LLM on the request path"*) (`READ` market research + Constitution Principles V & VI).
- Yet in the current roadmap, AI agents (`Features 67–69`) sit behind 26 unfinished features (`Features 41–66`).
- Conversely, pulling the full embedded Wasm Agent Runtime (`F67`), Model Gateway (`F68`), and Review Branch (`F59`) into v0.1 *before* proving editorial publishing, backups, and `adapter-ops` SQLite durability would delay v0.1 by months and entangle the public web server with hot Git write credentials (`R-50`) and `review`-branch push races (`R-18`).
- **Key realization**: Once [`[#30f6e4]`](30f6e4-item-level-commit-authorization-and-policy-guards.md) enforces item-level `contributor` and `author` roles in `judge.rs`, **external AI agents (Claude Code, Codex, Cursor, GitHub Actions bots, MCP workflows) gain full cryptographic draft-only / own-post Cedar enforcement on day one of v0.1 with zero new server attack surface!**

### 1.2 Single `review` Branch & Server Hot-Signing on `main` (`Features 58–59`) Invert Server Security & Cause Push Races
- `domain/src/policy/action.rs:168-174` (`READ`) restricts `Action::RepositoryChange` to `ADMIN`, while `judge.rs:58` (`READ`) accepts only `IdentityId::Admin` signers — directly conflicting with Constitution V.3 (*"Applied changes to content or configuration MUST become Git commits attributed to the extension identity"*).
- Having `whisper serve` hold a hot signing key and push concurrently with human editors onto `main` and a single shared `review` branch triggers constant non-fast-forward push/rebase races (`R-18`) and turns web-server compromise into immediate repository-tampering authority (`R-50`) (`INFERRED`).

### 1.3 Feature 65 (Custom Multi-Instance mTLS Forwarding, Replica Sync & Disconnected Submission Queueing) Reinvents a Distributed Database
Feature 65 (`docs/features.md:698-705`, `AD-033`, Constitution IV.8, `READ`) specifies custom internal mTLS write forwarding from replicas to a primary embedded store, custom read-replica synchronization, blue-green writer handoff, and replica-local durable submission queues during primary outages — while `AD-033` promises *"Background work runs exactly once"* and `R-51` already admits at-least-once duplicate delivery on crash (`READ`). Hand-rolling primary fencing, split-brain prevention, queue replay, and GDPR erasure propagation across disconnected replica queues inside a CMS violates Principle III (*"Don't Rewrite What Exists"*) and Principle VII.1 (*Safety*) (`INFERRED`).

---

## 2. Real-World Impact

- **Captures the 2026–2027 Agentic Publishing Market Immediately in v0.1 Without Delaying Launch**: Ships the cryptographic AI-agent guardrail demo in v0.1 via SSH keys + Cedar item roles, designs Phase 5 embedded agents cleanly for v0.3 without server `main` hot-signing, and saves 3–6+ months of fragile distributed-DB engineering by deferring Feature 65 (`INFERRED`).

---

## 3. Concrete Remediation Plan

### Stage 1 — Immediate v0.1 External AI-Agent Workflow (Zero Phase 5 Wait)
1. **Pair [`[#30f6e4]`](30f6e4-item-level-commit-authorization-and-policy-guards.md) with `whisper policy add-agent` CLI / `whisper admin` UX**:
   - Add a 1-command onboarding helper (`whisper init` / `whisper admin` role preset) that generates a dedicated Ed25519 SSH keypair for an external AI agent, registers `admin:<agent-name>` in `policy/identities.toml` with the `contributor` role (or a custom scoped role, e.g., draft-only on `content/docs/**` or `content/posts/**`), and prints the Git signing config.
   - Ship a reproducible public demo & template repo showing an AI agent with a valid SSH key attempting to flip `status: published` or edit `site.toml` — and `whisper serve` cryptographically refusing the commit while keeping the site live on the last verified commit!

### Stage 2 — Clean Embedded Automation & Agent Architecture (v0.3, Features 58–59, 66–69)
2. **Prove Scheduled System Events (`Feature 66`) & Local-First Agent Execution (`TD-11`) First**:
   - Resolve the open decision in `docs/features.md:899-901` (`TD-11`): allow agent extensions (`Feature 67`) and `adapter-models` (`Feature 68`) to run **locally via `whisper agent run` / `whisper admin`** (where the human reviews the diff + model trace and signs the resulting commit with their local key — requiring **zero** Git write token or signing key on `whisper serve`!) as well as on a dedicated background worker.
   - Audit `call-services` outbound grants (`Feature 28`, `R-34`) in `whisper policy validate` / `whisper health` to warn when an extension is granted direct outbound HTTP access to known LLM API domains (`api.openai.com`, `api.anthropic.com`, `generativelanguage.googleapis.com`, `openrouter.ai`) bypassing `adapter-models` budgets and traces.
3. **Replace the Single Shared `review` Branch With Dedicated `proposal/<id>` Branches + Explicit Proposal Provenance (`Features 58–59, 69`)**:
   - Never have `whisper serve` push directly to `main`.
   - When an optional background worker pushes an agent/extension content proposal for human review, push an isolated branch `refs/heads/proposal/<ulid>` (eliminating single-branch non-fast-forward `review` push races `R-18`!) signed by a dedicated, low-privilege `IdentityKind::System` / bot identity that Cedar **forbids** from ever authorizing `main` directly, carrying structured commit trailers (`Whisper-Proposal-Id`, `Whisper-Extension`, `Whisper-Base-Commit`, `Whisper-Trace-Digest`).
   - Human editors review the diff and model trace in `whisper admin` (`Feature 69`) or a GitHub/Forgejo PR ([`[#cda2d2]`](cda2d2-loopback-web-admin-git-push-and-tiered-forge-trust.md)) and merge/fast-forward to `main` under human/editor authorization.

### Stage 3 — Pragmatic Scale-Out Without Reinventing a Distributed Database (`Feature 65`)
4. **Defer Feature 65 Indefinitely; Support Read-Only Stateless Replicas Today**:
   - Document the supported high-traffic topology: 1 origin behind Cloudflare/Fastly/Caddy/Nginx (handling millions of daily views on a single Rust node once [`[#f3e8ba]`](f3e8ba-http-egress-room-and-slow-read-bounds.md) and [`[#0530fb]`](0530fb-streaming-media-cache-compression-and-asset-digests.md) land), or N independent read-only serving replicas syncing from Git via fallback remote polling ([`[#fdb292]`](fdb292-webhook-notice-isolation-and-fallback-sync.md)) with edge-terminated TLS.
   - If enterprise customers eventually pay for multi-writer HA operational data, add an optional `adapter-ops-postgres` implementation behind `OperationalStore` (via a narrow amendment to Principle IV.5) rather than building custom mTLS write forwarding, replica lag reconciliation, and disconnected submission queues inside WhisperCMS.

---

## 4. Verification & Contract Tests

1. **v0.1 External Agent Containment E2E Test**: provision an agent SSH key with `contributor` role; verify signed draft creation succeeds, while signed commits setting `status: published`, modifying another author's post, or touching `policy/*` / `extensions/*` / `site.toml` are deterministically refused by `whisper pull` / `whisper serve`.
2. **Model-Free Request Path & `R-34` Policy Lint Test**: verify request-path ports remain 100% free of `ModelGateway` dependencies and `whisper policy validate` warns on direct `call-services` grants to known LLM API hosts.
3. **Isolated `proposal/<id>` Branch Concurrency Test** (when F58–59 land): emit two concurrent agent proposals and verify each pushes cleanly to its own `proposal/<id>` ref with zero push-race retries and cannot fast-forward `main` without human `editor`/`administrator` signature verification.
