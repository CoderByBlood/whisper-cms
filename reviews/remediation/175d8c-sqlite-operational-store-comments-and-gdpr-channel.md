# `[#175d8c]` Build `adapter-ops` on Process-Level SQLite WAL, Keep Comments & Visitor PII Out of Git, and Add Authenticated Operational Channel

| Field | Value |
| --- | --- |
| **ID** | `[#175d8c]` |
| **Slug** | `sqlite-operational-store-comments-and-gdpr-channel` |
| **Priority** | **P1 High Strategic** |
| **Timing** | Wave 2 — v0.2 Interactive & Operational Layer (Redesigns Features 57, 60, 61–64) |
| **Category** | Phase 4 Redesign — Operational Storage, Comments, Privacy & Server Threat Model |
| **Affected Crates / Files** | `adapter-ops`, `domain`, `application`, `whisper` (Features 57, 60, 61, 62, 63, 64; Constitution IV, V, X, XII) |
| **Vendor Consensus** | **4-Vendor Unanimous** (Neon-Road, Claude, Codex, and Grok all independently proved the GDPR/blind-moderation deadlock, the free-form comment-body PII trap, the 365k/yr Git comment commit churn, the counter-proposal overhead trap, and selected SQLite WAL for `adapter-ops`) |
| **Evidence Class** | `READ` (`.specify/memory/constitution.md` IV.4/V.2/X.2/X.6/XII.1, `docs/features.md` F57–64, `docs/arc42/07_deployment_view.md`), `INFERRED` (GDPR legal/dataflow deadlock & Git history scaling failure) |
| **Effort** | **L (Wave 2: ~3–5 weeks)** |

Back to [Master Index](../README.md) · [Unfinished Roadmap Recommendations](../02-unfinished-roadmap-recommendations.md)

---

## 1. Problem & Verbatim Evidence

Phase 4 as currently specified in [docs/features.md](../../docs/features.md) (`L622-L696`, `READ`) contains **four interlocking structural contradictions**:

1. **The GDPR Art. 15/17 & Blind Comment Moderation Deadlock (`Features 59, 63, 64` vs `Principles X.6 & XII.1`)**:
   - Visitor names, email addresses, and IP addresses live *only* on the server's `ops/` disk (`Principle X.6`: *"MUST NOT be committed to Git"*, `READ`: `.specify/memory/constitution.md:263-265`).
   - Admin clients have *no operational store* (`docs/arc42/07_deployment_view.md:109`, `READ`) and *no remote admin API* (`Principle XII.1`, `READ`: `.specify/memory/constitution.md:306-308`), reviewing pending proposals via the `review` Git branch *"without visitor personal data"* (`Feature 59`, `READ`).
   - Result (`INFERRED`): An admin client cannot look up `alice@example.com` to export or erase her records (`Feature 64`), cannot confirm erasure completed on the server, and moderates comments completely blind to sender email/IP/reputation (`Feature 63`).
2. **Free-Form Comment Text Routinely Contains Visitor PII — Making Git-Committed Comments (`Feature 62`) Violate Principle X.6 & GDPR Erasure**:
   - Feature 62 (`docs/features.md:675-678`, `READ`) commits approved comment bodies to Git (`main`) while Feature 59 pushes unmoderated submissions to the `review` Git branch, and Feature 64 promises *"erasure never rewrites Git history"* (`L693`, `READ`).
   - Visitors routinely type their own (or third parties') names, emails, phone numbers, employers, or medical/personal details inside comment text (`INFERRED`). Once committed to `review` or `main`, that PII is baked permanently into immutable Git history (`AD-048` refuses history rewrites).
3. **Git Commit Churn & Production Server Hot-Key Threat Inversion**:
   - One signed Git commit per approved comment (`Feature 62`) forces `whisper serve` to hold **both a hot Git commit-signing private key and a remote push token** — destroying WhisperCMS's best Phase 0–2 security invariant (*a compromised public web server cannot alter the Git repository*) while colliding with `judge.rs` (admin-only commit signers) and triggering full cross-item validation (`TD-69`), Tantivy writes, sitemap rebuilds (`TD-68`), and admin push races on every comment (`INFERRED`). At 1,000 comments/day, Git accumulates 365,000 commits/year, degrading cold-start history walks (`INFERRED`).
4. **Feature 60 Proposal-Per-Counter Overhead & Principle IV.4 Cross-Store Split-Brain**:
   - Feature 60 (`docs/features.md:654-660`, `READ`) routes high-frequency non-content operational writes (*"counters, subscriber lists, and form entries"*) through full Change Proposals + Cedar decisions + audit logs, while Principle IV.4 (`constitution.md:99-101`, `READ`) forbids cross-store transactions between `adapter-ops` and a separate extension-data adapter — creating crash inconsistency between audit records and extension data (`INFERRED`).

---

## 2. Real-World Impact

- **Prevents Shipping a Legally Broken Privacy Story and Compromising Server Read-Only Git Security**: Keeping visitor activity in SQLite and content/config in Git preserves both GDPR erasability and the read-only Git posture of `whisper serve` (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Standardize `adapter-ops` (`Feature 57`) on Embedded SQLite (`rusqlite` bundled, WAL mode) Owned by a Process-Level Service**:
   - Configure `PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;`, versioned forward-only SQL migrations, and online hot backups via SQLite's backup API / `VACUUM INTO` integrated into `whisper backup`.
   - Make `OperationalStore` a **long-lived process-level service** shared across in-process blue-green swaps (rather than closing/reopening or copying the SQLite database on every `site.toml` edit; activation simply switches which generation's extension/schedule definitions are active).
   - Migrate `ops/served.toml` and `ops/told.toml` cleanly into transactional SQLite tables (plus a durable outbound **outbox** table for replay-safe webhook/event deliveries).
2. **Keep All Visitor Submissions, Comment Bodies & Moderation State 100% in SQLite — NEVER in Git (`Features 61–64`)**:
   - Store visitor form submissions, **comment bodies**, commenter metadata, spam verdicts, and moderation status (`pending`, `approved`, `spam`, `trashed`) exclusively in `adapter-ops` SQLite, linked to content items via their durable `ItemUuid` ([`[#1b998b]`](1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)).
   - Render approved comments at delivery time from a fast indexed SQLite read query (cached in `adapter-cache` and invalidated instantaneously on moderation/erasure).
   - **GDPR Art. 15 & Art. 17 (`Feature 64`) become O(1) transactional SQL queries**: `SELECT` exports a complete JSON archive of all submissions/comments/audit references for an email or pseudonymous ID, and `DELETE` / tombstoning erases both metadata *and* comment text immediately with a cryptographic hash-only erasure audit entry — zero Git history rewrites, zero server Git signing key, zero 365k/yr commit bloat!
   - Discussion settings (comments enabled/disabled defaults, moderation policies) remain declarative in Git (`site.toml` / front matter).
3. **House Scoped Extension Operational Data (`Feature 60`) in Isolated SQLite Namespace Tables With Direct Quota-Bounded Capabilities**:
   - Store per-extension operational KV/table records inside `adapter-ops` (keyed by `(extension_id, collection, key)` with strict per-extension byte/row quotas and capability checks `storage.read` / `storage.write`), eliminating Principle IV.4 cross-DB crash split-brain!
   - Reserve **Change Proposals (`Feature 58`)** strictly for extensions/agents proposing mutations to **editorial content or configuration**, while allowing high-frequency extension operational state (page-view counters, rate state, form inboxes) to use direct budgeted, attributed operational transactions.
4. **Provide Server CLI (`whisper privacy`, `whisper moderate`) + Opt-In Authenticated Operational Channel**:
   - Ship `whisper privacy export/erase` and `whisper moderate` CLI commands first (usable locally or over SSH).
   - For remote non-SSH moderation in `whisper admin`, provide an **explicitly opt-in, off-by-default Operational API** bound to Unix socket / `127.0.0.1` (for SSH tunnel / Tailscale / WireGuard) or dedicated mTLS / Ed25519 challenge-response authenticated against `policy/identities.toml` + Cedar (`Action::ProposalDecide` / `Action::PrivacyManage`) — scoped **exclusively** to `adapter-ops` records and **never** permitting content, config, policy, or extension code writes!

---

## 4. Verification & Contract Tests

1. **Zero-PII-in-Git & GDPR Art. 17 complete erasure test**: submit 10 comments (including an email address and phone number typed directly inside the comment body), approve 5, run `whisper privacy export` and `whisper privacy erase` for that visitor, and assert:
   - `git log --all -p` contains **0 bytes** of the comment text or visitor metadata from submission through erasure.
   - Rendered post HTML and cached pages immediately drop/redact the erased comment, and SQLite retains zero recoverable PII (verified after `VACUUM INTO` backup).
2. **Blue-green swap SQLite continuity test**: execute concurrent visitor form/comment submissions across a live blue-green configuration swap and assert 0 dropped writes, 0 `SQLITE_BUSY` failures, and clean online backup restoration.
3. **Extension storage quota & isolation test**: assert Plugin A cannot read/write Plugin B's namespace and hits a clean typed quota refusal when exceeding its configured byte cap.
