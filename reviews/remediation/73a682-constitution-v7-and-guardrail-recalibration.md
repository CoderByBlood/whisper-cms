# `[#73a682]` Amend Constitution to v7.0.0 & Recalibrate Non-Safety Velocity Guardrails Before Feature 41

| Field | Value |
| --- | --- |
| **ID** | `[#73a682]` |
| **Slug** | `constitution-v7-and-guardrail-recalibration` |
| **Priority** | **P0 Critical Strategic** |
| **Timing** | Before Feature 41 (Wave 0 — Pre-Phase 3 Gate) |
| **Category** | Governance, Constitutional Architecture & CI Guardrails |
| **Affected Crates / Files** | `.specify/memory/constitution.md`, `docs/arc42/`, `docs/features.md`, `crates/xtask` (`crates/xtask/src/{coverage,source_rules,allowlist}.rs`, `crates/xtask/tests/it/doc_engine.rs`, `crates/whisper/src/{cli,swap}.rs`) |
| **Vendor Consensus** | **4-Vendor Unanimous** (Neon-Road, Claude, Codex, and Grok all independently concluded that starting Feature 41 under the current v6.0.0 6-platform + 100%-UI-coverage + zero-operational-channel rules will stall launch for 12–36 months) |
| **Evidence Class** | `READ` (`.specify/memory/constitution.md`, `ci.yml`, `xtask`, `swap.rs:134-138`, `lists.rs:3-5`), `INFERRED` (Phase 3–6 schedule & coverage distortion impact) |
| **Effort** | **S–M (2 days)** |

Back to [Master Index](../README.md) · [Unfinished Roadmap Recommendations](../02-unfinished-roadmap-recommendations.md)

---

## 1. Problem & Verbatim Evidence

WhisperCMS's Constitution v6.0.0 (`.specify/memory/constitution.md`, `READ`) enforced remarkable architectural clarity across Phases 0–2, **except** where four rigid rules now directly collide with Phases 3–6 and are already distorting production code:

### 1.1 Principles XII.1 & XVIII.2/5 mandate 6 native admin apps + mobile simulator CI before anyone can edit a post
- Principle XII.1 (`L306-308`, `READ`): *"Administration and authoring MUST be local-first and offline-capable through native admin clients on every platform listed in Principle XVIII. There is no remote admin API; admin clients and servers synchronize content, configuration, and change-proposal review through Git."*
- Principle XVIII.2 & XVIII.5 (`L439-L450`, `READ`) + [docs/features.md](../../docs/features.md) (`L509-L511`, `READ`): *"Administration and authoring MUST be supported on macOS, Windows, Linux, Android, iOS, and iPadOS... Every later admin feature ships on all six platforms."*
- Meanwhile:
  - `Cargo.toml:144` (`READ`) excludes **both `adapter-policy` (`TD-15`) and `adapter-git`** from `admin-client-crates`, and `adapter-secrets` has no Android Keystore (`TD-16`).
  - Running downloaded Git/marketplace Wasm modules inside an iOS/iPadOS app (`Feature 48`) collides directly with Apple App Store Review Guidelines 2.5.2 and 4.7 (`R-23`, `READ`).
  - `.github/workflows/ci.yml:26-48` (`READ`) already consumes GitHub Actions' 5-macOS concurrency cap on desktop tests alone.

### 1.2 Principles X.6 & XII.1 create an unsolvable GDPR / moderation deadlock
- Principle X.6 (`L263-265`, `READ`): *"Visitor personal data (names, email addresses, IP addresses) MUST NOT be committed to Git."*
- Principle XII.1 (`L306-308`, `READ`): *"There is no remote admin API; admin clients and servers synchronize content, configuration, and change-proposal review through Git."*
- An offline admin client with no operational store and no operational network channel **cannot** look up `alice@example.com` on the server, export her data (GDPR Art. 15), confirm erasure (GDPR Art. 17), or inspect sender identity during spam moderation (`Feature 63–64`) (`INFERRED`).

### 1.3 Principle IV.1 describes live `mmap`'d derived stores as *"deletable at any time"*
- Principle IV.1 (`L84-86`, `READ`) states a derived store is *"deletable at any time"*. Deleting or truncating active `MmapDirectory` files underneath a running `whisper serve` process kills the server immediately with uncatchable `SIGBUS` (`R-37`, `READ`).

### 1.4 Zero-exclusion 100% LLVM region coverage & brittle `xtask` rules are already distorting production code
- Principle XVII.1–3 (`L421-L424`, `READ`): *"Tests MUST cover 100 % of the lines, regions, and functions of workspace code... Coverage exclusions MUST NOT be used."*
- Direct evidence of production distortion (`READ`):
  - `crates/whisper/src/cli.rs:110, 505` and `crates/whisper/src/swap.rs:134-138` ship a hidden `whisper self-test --swap` fault-injection command inside the production binary solely to hit a defensive thread-panic branch!
  - `crates/adapter-index/src/lists.rs:3-5`: `//! No error here can be caused by a test... So the steps are chained, which leaves no region that only a failure reaches.`
  - `crates/application/src/secrets/use_cases.rs:294, 372`: `// Combinators rather than '?', so every error path shares the success path's regions.`
- Meanwhile:
  - `crates/xtask/tests/it/doc_engine.rs` (`L1-L81`, `READ`) fails CI if the 4-letter name of the retired KV index engine appears anywhere in any new doc/comparison (blocking honest architectural comparisons in Feature 57).
  - `crates/xtask/src/source_rules.rs:413-595` (`READ`) scrapes `.rs` and `.ts` source files using fragile whitespace/delimiter substrings instead of testing a machine-readable ABI schema.
  - `TD-60` (`docs/contributing/engineering-standards.md:45-52`, `READ`) requires a single human owner's offline SSH key to re-sign `default-theme` on every SDK/theme PR.

---

## 2. Real-World Impact

- **Existential Velocity & Launch Blockade**: Left unamended, Phase 3 forces 6× UI engineering, unmeasurable iOS/Android GUI region coverage, and an App Store rejection wall before a single non-Git user can write or import a blog post (`INFERRED`).

---

## 3. Concrete Remediation Plan (Constitution v7.0.0 PR Blueprint)

Submit a dedicated governance + guardrail PR updating `.specify/memory/constitution.md` to **v7.0.0** (alongside `docs/arc42/07_deployment_view.md`, `09_architecture_decisions.md`, `10_quality_requirements.md`, `11_risks_and_technical_debt.md`, and `docs/features.md`):

1. **Amend Principle XII & XVIII (Local-First Editorial Admin vs Phased Platform Delivery)**:
   - Permit `whisper admin` — a **loopback-only (`127.0.0.1`) local Web UI** (and optional desktop Tauri v2 shell on macOS/Windows/Linux) backed by the shared Rust `domain` + `application` core — while strictly preserving **zero public web admin surface on `whisper serve`**.
   - Separate **Editorial Administration** (content, templates, extensions, `site.toml`, `policy/*` — 100% offline-capable and synchronized solely through signed Git) from **Operational Administration** (server-resident visitor PII, comment moderation, GDPR Art. 15/17 export/erasure, live health — operated via server CLI or an opt-in, off-by-default authenticated operational channel, never via Git).
   - Change mobile native clients (Android/iOS/iPadOS, Features 41 & 43) from a mandatory v0.1 parity gate on every feature to an explicitly post-v1.0 optional target conditioned on App Store distribution clearance.
2. **Amend Principle X.2 & X.6 (No Visitor Content or Server Hot-Signing on `main`)**:
   - Keep visitor-submitted text (including comment bodies, which routinely contain free-form PII) in the authoritative operational store (`adapter-ops`), never committed to Git.
   - Keep `whisper serve` strictly read-only on `main` (no hot admin/content commit-signing key required on the internet-facing server; background/agent proposals target isolated `proposal/<id>` branches or operational records).
3. **Clarify Principle IV.1 (Derived-Store Live `mmap` Ownership)**:
   - State explicitly that derived stores are logically disposable and unbacked-up, but **must not be truncated or deleted externally while mapped by a running process** (replaced only via generation swap or while stopped).
4. **Recalibrate Principles II, III.3, XVI.5 & XVII (Risk-Tiered Guardrails With Zero Safety Loss)**:
   - **XVII (Coverage)**: Maintain **100% contract coverage** on `domain`, `application::policy`, `application::repository`, `adapter-policy`, `adapter-signing`, `adapter-secrets`, `adapter-templates`, `adapter-markup`, `adapter-wasm`, and `adapter-sandbox`, while introducing an audited `[[coverage_exclusion]]` table in `allowlist.toml` (for unreachable OS/hardware fault arms — allowing removal of `whisper self-test --swap` from the production binary!) and setting pragmatic **≥85–90% integration/E2E thresholds** on UI shells, CLI entrypoints, and I/O adapters.
   - **II (`dyn`)**: Enforce the `dyn` allowlist on request hot-path and core crates; permit idiomatic `dyn Trait` in cold-path CLI/admin UI/model-provider wiring (or use associated-type port bundles per [`[#1b998b]`](1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)).
   - **XVI.5 (`#[cfg(test)]`)**: Keep contract tests in `tests/` and `testkit` conformance suites primary, while permitting small pure-algorithm unit tests in `src/` (e.g., parsers, 3-way merge helpers, WXR edge cases) with port mocks still banned.
   - **III.3 (`deny.toml`)**: Keep `cargo-audit`, license checks, and `yanked = "deny"` blocking; downgrade `multiple-versions` to `"warn"` (except lockstep `wasmi`/`wasmparser` pinning).
5. **Clean up `xtask` & `TD-60` friction**:
   - Delete `crates/xtask/tests/it/doc_engine.rs`.
   - Replace raw whitespace-sensitive `.rs`/`.ts` scraping in `crates/xtask/src/source_rules.rs` with a single declarative JSON/TOML host-ABI spec + generated constants/contract tests.
   - Resolve `TD-60` by using an ephemeral/CI test signing key for `default-theme` in development PRs and reserving offline release-key signing for tagged releases.

---

## 4. Verification & Contract Tests

1. `cargo xtask check` passes with `whisper self-test --swap` removed from the production CLI (`cli.rs`, `swap.rs`), replaced by an explicit audited `allowlist.toml` fault-arm entry.
2. `doc_links` integration test passes across updated `.specify/memory/constitution.md`, `docs/arc42/*.md`, and `docs/features.md`.
3. Machine-readable ABI schema test in `xtask` catches deliberate Rust/AS constant mismatches while tolerating `rustfmt` / comment / formatting changes in `sdk/`.
