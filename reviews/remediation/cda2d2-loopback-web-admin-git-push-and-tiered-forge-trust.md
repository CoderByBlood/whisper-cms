# `[#cda2d2]` Deliver Phase 3 via `whisper admin` Loopback Web UI, System-`git` Push Adapter & Opt-In Tiered Forge PR Trust

| Field | Value |
| --- | --- |
| **ID** | `[#cda2d2]` |
| **Slug** | `loopback-web-admin-git-push-and-tiered-forge-trust` |
| **Priority** | **P1 High Strategic** |
| **Timing** | Wave 1 — v0.1 Editorial Core (Replaces 6-Platform Native Phase 3 Sequence) |
| **Category** | Phase 3 Redesign — Local-First Admin, Git Push & Collaboration (`whisper`, `application`, `adapter-git`) |
| **Affected Crates / Files** | `whisper`, `application`, `adapter-git`, `domain` (Features 42, 45, 46–48, 50–51, 55; `TD-17`, `TD-21`) |
| **Vendor Consensus** | **4-Vendor Unanimous** on loopback Web UI (+ optional desktop Tauri shell) replacing 6 native apps for v0.1; **Claude (`RAN`)** discovered `gix 0.91.0` lacks `push`; **Neon-Road + Claude** converged on opt-in tiered forge PR merge trust (`TD-21`) |
| **Evidence Class** | `RAN` (inspected `gix-0.91.0/src/remote/` — zero push client), `READ` (`Cargo.toml:144`, `docs/features.md` F41–56, `TD-15`/`TD-16`/`TD-21`/`R-23`), `INFERRED` (implementation effort & UX impact) |
| **Effort** | **L (Wave 1 MVP: ~4–6 weeks vs 12–18+ months for 6 native UIs)** |

Back to [Master Index](../README.md) · [Unfinished Roadmap Recommendations](../02-unfinished-roadmap-recommendations.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 `gix 0.91.0` has NO Git push implementation — blocking Features 45, 49, and 59
Direct inspection of the pinned `gix 0.91.0` crate source (`RAN`: listed every file under `gix-0.91.0/src/remote/` in the Cargo registry) confirmed it contains `fetch` (`receive_pack.rs`, `ref_map.rs`, `update_refs/`) and **zero `push` / `send-pack` implementation** (`RAN`). Feature 45 (*"Committing and synchronizing changes: Add the write side of `adapter-git`: create signed, attributed commits, and synchronize with the remote (pull, merge, and push)"*, `READ`: [docs/features.md](../../docs/features.md), `L520-L526`) cannot push to HTTPS or SSH remotes using `gix` alone (`INFERRED`).

### 1.2 Six native platform UIs (`Features 41–44`) block the core editorial loop behind mobile toolchains & App Store rejection
- `Cargo.toml:144` (`READ`) excludes both `adapter-git` and `adapter-policy` from `admin-client-crates`, and `adapter-secrets` has no Android Keystore (`TD-16`, `READ`).
- Executing downloaded theme/plugin Wasm previews on iOS/iPadOS (`Feature 48`) triggers Apple App Store Guideline 2.5.2 / 4.7 rejection risk (`R-23`, `READ`).
- Building and testing 6 native UIs before shipping a single desktop editor multiplies UI surface area 6× before validating editorial UX (`INFERRED`).

### 1.3 `TD-21` refuses GitHub/GitLab/Forgejo pull-request merge buttons, blocking standard team & mobile web edits
`judge.rs` requires every commit on `main` to carry an SSH signature from an enabled `AdminIdentity` in `policy/identities.toml` (`READ`: [crates/application/src/repository/judge.rs](../../crates/application/src/repository/judge.rs), `L40-L58`). Standard GitHub/GitLab/Forgejo web UI PR merges are signed by the hosting forge's own GPG/SSH web-flow key (or unsigned), so `TD-21` ([docs/arc42/11_risks_and_technical_debt.md](../../docs/arc42/11_risks_and_technical_debt.md)) forces every PR to be merged locally on an admin CLI machine (`READ`).

---

## 2. Real-World Impact

- **Unlocks Usable Non-CLI Publishing in Weeks Instead of Years**: A single loopback Web UI inside `whisper admin` + system-`git` push + auto-provisioned OS-keystore Ed25519 keys lets non-technical editors create, preview, and publish signed content on macOS, Windows, and Linux immediately, while opt-in tiered forge trust unlocks GitHub PR approvals and mobile hotfixes (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Build `whisper admin` as a Loopback-Only (`127.0.0.1`) Local Web Application over the Shared Rust Core** (Redesigned Features 42, 46, 47, 48, 50, 51, 55):
   - Embed `whisper admin` directly in the `whisper` binary (never mounted on `whisper serve`!):
     - Binds strictly to `127.0.0.1:<ephemeral-port>` (refusing non-loopback binds at type level).
     - Generates a 256-bit CSPRNG per-launch bootstrap token exchanged once for an `HttpOnly; SameSite=Strict` session cookie, enforces `Host` (`127.0.0.1:<port>`) and `Origin` header validation on every request (preventing DNS-rebinding and cross-site request forgery), and sets `Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; object-src 'none'`.
   - Reuses the **exact in-process rendering + `wasmi` sandbox pipeline** of `whisper serve` for 100%-faithful zero-latency local draft previews (`Feature 48`), and reuses the **exact headless Chromium + `axe-core` test pipeline** (`AD-134`) for WCAG 2.2 AA verification across macOS, Windows, and Linux.
   - *Optional post-v0.1 desktop packaging*: Wrap the exact same frontend + Rust command bridge in **Tauri v2** for double-clickable `.app`/`.msi`/`.AppImage` installers with zero UI duplication.
2. **Implement Write/Push via `gix`/Pure-Rust Object Creation + Isolated System `git` Transport Behind `SiteRepositoryWriter`** (`crates/application/src/repository`, `crates/adapter-git`, Feature 45):
   - Create trees, commits, and in-process SSH signatures (`ssh-key` + `adapter-secrets` OS Keychain auto-generated Ed25519 signing keys, so non-technical authors never touch `ssh-keygen`!) purely in Rust.
   - For network `push` (and SSH remote support, `TD-17`), invoke an isolated `git` subprocess (`GIT_CONFIG_NOSYSTEM=1`, `GIT_TERMINAL_PROMPT=0`, `-c core.hooksPath=/dev/null`, passing HTTPS credentials via stdin credential-helper protocol rather than CLI args/env) behind the `SiteRepositoryWriter` port until `gix` ships native push, checking `git --version` cleanly in `whisper doctor`/`whisper admin` setup.
   - Default local synchronization to rebase-on-pull + plain-language document-field conflict resolution UI.
3. **Add Opt-In Tiered Forge Trust for `content/**` and `media/**` PR Merges (`TD-21`)** (`crates/domain/src/policy`, `crates/application/src/repository/{verify,judge}.rs`):
   - **Never weaken privileged paths**: commits touching `policy/**`, `extensions/**`, `settings/**`, or `site.toml` **always** require a direct cryptographic SSH signature from an authorized `AdminIdentity`.
   - **Opt-in content merge mode**: allow a site's `policy/signers.toml` to optionally configure a pinned forge merge public key (e.g., GitHub's published `web-flow` key or self-hosted Forgejo/GitLab signing key) permitted **only** on merge commits whose diff against first parent touches solely `content/**` and `media/**` **and** whose merged second-parent commits are individually signed and authorized under `judge.rs` (or, for solo/low-ceremony content teams that explicitly configure `allow_forge_signed_content = true`, authorized for `content/**`). This immediately unlocks GitHub PR merge buttons, GitHub Mobile typo fixes, and branch-protected PR review!

---

## 4. Verification & Contract Tests

1. **Loopback security boundary tests** (`crates/whisper/tests/it/`):
   - Assert `whisper admin` rejects requests missing the session cookie, requests with mismatched `Origin: https://evil.example`, and requests with `Host: rebind.attacker.example` (DNS-rebinding defense).
   - Assert `whisper serve` exposes zero `/admin` or mutation routes under any configuration.
2. **End-to-end signed authoring & push test**: initialize a site with an auto-generated `adapter-secrets` Ed25519 key, create/edit/preview a post through the `whisper admin` command bridge, commit + sign + push to a bare/HTTP test remote, and verify `whisper serve` pulls, verifies the signature and item-level role, and serves the published post.
3. **Tiered forge merge tests**:
   - Forge-signed merge commit touching only `content/posts/hello.md` (with signed branch commit) → **Accepted** when opted in, **Refused** by default.
   - Forge-signed merge commit touching `policy/signers.toml`, `extensions/`, or `site.toml` → **Unconditionally Refused** even when forge content merges are enabled.
