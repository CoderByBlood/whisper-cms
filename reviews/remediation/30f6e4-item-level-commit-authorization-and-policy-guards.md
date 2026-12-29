# `[#30f6e4]` Enforce Item-Level Author/Editor/Contributor Roles on Git Commits & Harden Policy Boundaries

| Field | Value |
| --- | --- |
| **ID** | `[#30f6e4]` |
| **Slug** | `item-level-commit-authorization-and-policy-guards` |
| **Priority** | **P0 Critical** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Trust Boundary — Commit Authorization & Cedar Policy |
| **Affected Crates / Files** | `domain`, `application` (`crates/application/src/repository/{judge,verify,pull}.rs`, `crates/application/src/policy/defaults.rs`, `crates/domain/src/policy/set.rs`) |
| **Vendor Consensus** | **3-Vendor Convergence** (Claude Opus xhigh caught unenforced item-level roles in `judge.rs` & policy self-lockout; Neon-Sec + Claude caught cross-env `hidden` pooling; Grok 4.7 xhigh caught damaged `verified` record skipping `reversed_merge`) |
| **Evidence Class** | `READ` (all cited functions verified directly), `RAN` (confirmed single production call to `authorize` via codebase search) |
| **Effort** | **M (3–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md) · [Market Analysis](../03-market-analysis.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Author, Editor, and Contributor item-level permissions are NEVER evaluated on Git commits
`application::policy::defaults` defines WordPress-equivalent item-level roles (`contributor`, `author`, `editor`, `administrator`) with fine-grained grants (`ContentCreate`, `ContentEdit`, `ContentPublish`, `ContentUnpublish`, `ContentDelete`, `own = true`, `statuses = [Status::Draft]`) (`READ`: [crates/application/src/policy/defaults.rs](../../crates/application/src/policy/defaults.rs), `L33-L99`). Furthermore, [docs/arc42/08_crosscutting_concepts.md](../../docs/arc42/08_crosscutting_concepts.md) (`L26`) explicitly claims that *"a direct push to the remote cannot bypass roles"* (`READ`).

In reality, `judge.rs` — the **only** production caller of `authorize()` in the entire workspace — checks **only** `Action::RepositoryChange` against `Resource::Path(path)` (`READ`: [crates/application/src/repository/judge.rs](../../crates/application/src/repository/judge.rs), `L86-L97`):

```rust
// crates/application/src/repository/judge.rs:86-97
    valid.into_iter().find_map(|path| {
        let question = Question {
            identity: identity.clone(),
            action: Action::RepositoryChange,
            resource: Resource::Path(path.to_owned()),
        };
        let decision = authorize(engine, metrics, policy, question);
        (!decision.allowed()).then(|| RefusalReason::NotAuthorized {
            path: path.to_owned(),
            rule: decision.reason().rule().cloned(),
        })
    })
```

None of `ContentCreate`, `ContentEdit`, `ContentPublish`, `ContentUnpublish`, `ContentDelete`, `TaxonomyManage`, `MediaUpload`, `MediaDelete`, `own = true`, or `Status::Draft` are ever evaluated when a commit is verified (`READ`). If an administrator adds a `SignerRule` permitting a `contributor` or `author` (or an AI coding agent!) to touch `content/posts/**`, that contributor can **directly publish drafts, overwrite other authors' published posts, forge `author:` front matter, or delete the entire `content/posts/` directory** (`INFERRED`).

### 1.2 Policy self-lockout check ignores `SignerRule` and signing keys
`PolicySet::has_administrator` checks only whether an enabled admin's role grants `Action::PolicyChange` (`READ`: [crates/domain/src/policy/set.rs](../../crates/domain/src/policy/set.rs), `L419-L426`):

```rust
// crates/domain/src/policy/set.rs:419-L426
    fn has_administrator(&self) -> bool {
        self.admins.values().any(|admin| {
            !admin.disabled()
                && self
                    .grants_of(admin.roles())
                    .iter()
                    .any(|(_, grant)| grant.action() == Action::PolicyChange)
        })
    }
```

Because `judge()` checks `Action::RepositoryChange` (via `SignerRule`) and requires a matching SSH key (`!admin.keys().is_empty()`), an operator can commit a valid `PolicySet` where the remaining administrator has zero signing keys or no `SignerRule` covering `policy/*` — permanently locking the repository out of all future policy updates (`INFERRED`).

### 1.3 Cross-environment `hidden()` pools verified commits across looser and stricter branches
`pull::hidden` unions the recorded verified tips of **every** environment branch into a single trusted-ancestor list (`READ`: [crates/application/src/repository/pull.rs](../../crates/application/src/repository/pull.rs), `L283-L289`, `L355-L357`):

```rust
// crates/application/src/repository/pull.rs:283-289
fn hidden(trusted: &CommitId, record: &VerifiedRecord) -> Vec<CommitId> {
    std::iter::once(trusted)
        .chain(record.iter().map(|(_, commit)| commit))
        .cloned()
        .collect()
}
```

If `staging` has a looser policy than `production` (`main`), a commit `S1` verified on `staging` enters `hidden`. If a new environment branch or a reset branch points to `S1`, `repository.commits(hidden, head)` returns empty and accepts `S1` without re-judging `S1` under the target branch's policy (`INFERRED`).

### 1.4 Damaged `.git/whisper/verified` silently skips the `reversed_merge` guard
When `.git/whisper/verified` is missing or damaged, `recorded()` returns `VerifiedRecord::default()`, so `base` is `None` and `startup_course` skips `reversed_merge` (`READ`: [crates/application/src/repository/pull.rs](../../crates/application/src/repository/pull.rs), `L246-L261`, `L345-L347`):

```rust
// crates/application/src/repository/pull.rs:345-347
    let Some(base) = base else {
        return Ok(Course::Follow(head.clone()));
    };
```

A revoked signer who still has Git remote push access (combined with a missing/corrupted `.git/whisper/verified` or fresh clone from an old `trusted_commit`) can push a merge commit whose *first parent* is an old historical commit before their key was revoked and whose *second parent* is the current tip; `judge()` evaluates the commit against its old first parent's policy (`INFERRED`).

---

## 2. Real-World Impact

- **Broken Role Promise & Blocked AI-Agent Wedge**: WhisperCMS's single strongest 2026–2027 product story (*"Give an AI agent or guest writer their own SSH key with `contributor` role — they can push draft commits and the server cryptographically refuses publication or edits to other authors' posts"*) does not work until `judge.rs` evaluates item-level actions (`READ` / `INFERRED`).
- **Irrecoverable Policy Self-Lockout & Cross-Branch Promotion**: Operators can accidentally brick `policy/*` governance or promote `staging`-verified commits without `production` policy checks (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Evaluate item-level Cedar questions during commit verification** (`crates/application/src/repository/{verify,judge}.rs`):
   - For every changed path under `content/**`, `media/**`, `policy/**`, `extensions/**`, `settings/**`, and `site.toml`, inspect `(parent_blob, child_blob)` in `verify.rs` and derive the concrete domain `(Action, Resource)` pairs in addition to path-level `SignerRule` (`Action::RepositoryChange`):
     - `content/<kind>/<path>.md`: parse front matter of `before` (if present) and `after` (if present) to derive:
       - New file (`status: draft`) → `Action::ContentCreate` (`own: after.author == signer`, `status: Draft`); if created directly as `published`/`scheduled`/`private`, also require `Action::ContentPublish`.
       - Modified file → `Action::ContentEdit` on `before` (`own: before.author == signer && after.author == signer`; changing `author` to someone else requires `own: false` / Editor+). Status transition from non-public to `published`/`scheduled` additionally requires `Action::ContentPublish`; public to draft requires `Action::ContentUnpublish`.
       - Deleted file → `Action::ContentDelete` on `before` (`own: before.author == signer`, `before.status`).
     - `media/**`: added → `Action::MediaUpload`; modified/deleted → `Action::MediaDelete`.
     - `site.toml` / `settings/**` → `Action::ConfigurationChange` (and `TaxonomyManage` if only taxonomy term sections changed, or `ConfigurationChange`).
     - `extensions/**` → `Action::ExtensionManage`.
     - `policy/identities.toml` → `Action::IdentityManage` + `Action::PolicyChange`; other `policy/**` → `Action::PolicyChange`.
   - Allow `SignerRule` in `policy/signers.toml` to grant `content/**` (and `media/**`) to `contributor`, `author`, and `editor` roles by default in `default_signers()`, relying on the item-level Cedar evaluation to enforce draft-only and own-item boundaries!
2. **Prevent policy self-lockout** (`crates/domain/src/policy/set.rs`):
   - Strengthen `has_administrator()` (or add `has_policy_signer()`) to require at least one enabled `AdminIdentity` who holds **at least one `SigningKey`**, has `Action::PolicyChange` + `Action::IdentityManage`, **and** matches a `SignerRule` covering `policy/signers.toml`, `policy/identities.toml`, and `policy/roles.toml`.
3. **Scope `hidden()` per branch** (`crates/application/src/repository/pull.rs`):
   - Replace the cross-branch union in `hidden(trusted, record)` with per-branch verified ancestry `[trusted] + record.get(branch)` so every branch's commits are verified along that branch's own lineage (and document updating `trusted_commit` after revoking an admin key).
4. **Enforce `reversed_merge` against `trusted` when `base` is absent/damaged** (`crates/application/src/repository/pull.rs`):
   - In `pull_course` and `startup_course`, fall back to `base.unwrap_or(verification.trusted)` for `reversed_merge` checks whenever `record.get(branch)` is missing or `.git/whisper/verified` was damaged, ensuring `trusted_commit` must always lie on the first-parent spine of the branch.

---

## 4. Verification & Contract Tests

1. **Contributor / Author / Editor Git-commit role matrix test** in `crates/application/tests/it/`:
   - `contributor` key pushes a new `draft` post authored by themselves → **Accepted**.
   - `contributor` key pushes a `published` post, flips `draft` → `published`, or edits another author's draft → **Refused (`NotAuthorized`)**.
   - `author` key publishes/edits/deletes their own post and uploads new media → **Accepted**; edits/deletes another author's post or edits `site.toml` → **Refused**.
   - `editor` key publishes/edits any author's post/page → **Accepted**; edits `policy/*` or `extensions/*` → **Refused**.
2. **Policy self-lockout test**: verify `PolicySet` validation rejects removing the last signing key or `policy/*` signer rule from the last enabled administrator.
3. **Cross-branch isolation & damaged `verified` record tests**: verify a commit authorized only on `staging` is refused when fast-forwarded onto `main`, and verify corrupting `.git/whisper/verified` still refuses a reversed merge whose first parent predates a key revocation after `trusted_commit`.
