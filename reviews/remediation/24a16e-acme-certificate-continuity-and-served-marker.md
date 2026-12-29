# `[#24a16e]` Preserve Active ACME Certificates Across Hostname Changes & Fix Premature `served.toml` Marking

| Field | Value |
| --- | --- |
| **ID** | `[#24a16e]` |
| **Slug** | `acme-certificate-continuity-and-served-marker` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Reliability — Automatic HTTPS & Startup Recovery (`domain`, `application`, `whisper`) |
| **Affected Crates / Files** | `domain`, `application`, `whisper` (`crates/domain/src/{certificate,serving_way}.rs`, `crates/application/src/certificates/automatic.rs`, `crates/whisper/src/serve.rs`) |
| **Vendor Consensus** | **2-Vendor Consensus** (Claude Opus xhigh and Codex Astra xhigh independently identified both the certificate-destruction hazard and premature `served.toml` advancement) |
| **Evidence Class** | `READ` (exact code verified), `INFERRED` (DNS propagation / CA outage HTTPS loss) |
| **Effort** | **S (1–2 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Adding or reordering hostnames immediately destroys the working TLS certificate before replacement succeeds
When `AutomaticCertificate` loads persisted certificate state from `secrets/store`, `for_settings` compares `self.names == names` as an ordered `Vec<String>` and discards `self.pair` (`pair: None`) whenever they differ (`READ`: [crates/domain/src/certificate.rs](../../crates/domain/src/certificate.rs), `L310-L319`; `crates/application/src/certificates/automatic.rs:140, 265-277`):

```rust
// crates/domain/src/certificate.rs:310-319
    pub fn for_settings(self, authority: &str, names: Vec<String>) -> Self {
        let known = self.authority == authority;
        if known && self.names == names {
            self
        } else {
            Self {
                account: self.account.filter(|_| known),
                ..Self::new(authority, names)
            }
        }
    }
```

And `automatic.rs:265` immediately persists that cleared state (`self.store(now)?`) **before** `self.authority.obtain(...)` (`L277`) validates the new ACME order (`READ`).

Failure scenario (`INFERRED` from `READ`):
1. A live production site on `example.com` adds `additional_hosts = ["www.example.com"]` and restarts before `www.example.com` DNS has finished propagating (or during a transient Let's Encrypt outage).
2. `for_settings` wipes `pair: None` and writes it to `secrets/store` before contacting ACME.
3. Validation for `www.example.com` fails — knocking the **already working primary domain `example.com` completely off HTTPS**!
4. Even reverting `site.toml` back to `example.com` cannot restore the deleted certificate without issuing a brand-new ACME order (which also fails if Let's Encrypt is rate-limiting or unreachable).
5. Even reordering `additional_hosts = ["a.example.com", "b.example.com"]` triggers unnecessary certificate destruction and re-issuance because `self.names == names` is order-sensitive (`serving_way.rs:232-233`, `READ`).

### 1.2 `note_served` records `served.toml` before the server actually has a usable HTTPS certificate
During startup, `serve.rs` marks the commit as successfully served in `ops/served.toml` *before* waiting for initial certificate acquisition (`READ`: `crates/whisper/src/serve.rs:367-375`):

```rust
// crates/whisper/src/serve.rs:367-375
    note_served(&workshop, &instances.site());
    ...
    let waiting = if let Some(facts) = &first.in_use {
        ...
    };
    ...
    announcement.wait();
```

If a commit introduces an unobtainable hostname and the server restarts while waiting for a certificate that never arrives, `served.toml` has already been overwritten with the broken commit — destroying automatic rollback to the previous working commit (`INFERRED`).

---

## 2. Real-World Impact

- **Self-Inflicted Total HTTPS Outage During Routine Domain Additions**: Adding `www` or a secondary alias before DNS settles takes down the primary production site (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Canonicalize SAN hostname sets and retain the active `pair` until replacement issuance succeeds** (`crates/domain/src/certificate.rs`, `crates/application/src/certificates/automatic.rs`, `crates/adapter-http/src/tls.rs`):
   - Canonicalize `names` (lowercase, deduplicated, primary `base_address` host first followed by sorted `additional_hosts`) so alias reordering is a no-op.
   - Separate `active_pair: Option<CertificatePair>` (with its covered SANs and expiry) from `desired_names: Vec<String>` and `attempts: Attempts` inside `KeptCertificate`.
   - When `desired_names != active_pair.names` (and `active_pair` has not expired), **keep serving `active_pair` in `Shown::in_use`** for all covered hostnames while `Keeper` attempts to obtain the expanded certificate in the background! Replace `active_pair` in `secrets/store` **only after** `authority.obtain()` returns a valid new `CertificatePair`.
2. **Write `served.toml` only after TLS readiness succeeds** (`crates/whisper/src/serve.rs`):
   - Defer `note_served(&workshop, &instances.site())` until *after* `first.in_use` is populated (or initial certificate wait succeeds) and ports are actively serving traffic.

---

## 4. Verification & Contract Tests

1. **Failed SAN expansion preserves primary HTTPS test** (`crates/application/tests/it/` & `crates/whisper/tests/it/`):
   - Issue a valid automatic cert for `example.test`, then reconfigure `additional_hosts = ["unresolvable.example.test"]` with a fake ACME authority that refuses `unresolvable.example.test`.
   - Assert `example.test` continues serving HTTPS uninterrupted using the retained certificate pair, and reverting `additional_hosts` requires zero fresh ACME issuance.
2. **Alias reorder no-op test**: reorder `["b.example.test", "a.example.test"]` → `["a.example.test", "b.example.test"]` and assert 0 new ACME orders.
3. **`served.toml` readiness ordering test**: start on a fresh hostname whose first ACME order fails before readiness and assert `ops/served.toml` retains the prior known-good commit.
