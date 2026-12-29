# `[#ae2d58]` Prevent Publishing Freezes From New Environments, Ordinary Merges & Broken Drafts, and Unblock `whisper pull` Recovery

| Field | Value |
| --- | --- |
| **ID** | `[#ae2d58]` |
| **Slug** | `publishing-freeze-prevention-and-pull-recovery` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Correctness — Git Publishing Workflow & Recovery (`whisper`, `application`, `adapter-git`) |
| **Affected Crates / Files** | `whisper`, `application`, `adapter-git` (`crates/whisper/src/{fetch,repository}.rs`, `crates/application/src/serving/start.rs`, `crates/application/src/repository/pull.rs`, `crates/application/src/content/check.rs`, `crates/application/src/live/look.rs`) |
| **Vendor Consensus** | **2-Vendor Consensus** (Claude Opus xhigh and Codex Astra xhigh independently converged on the `staging` environment bricking bug, publishing freeze mechanics, and recovery traps) |
| **Evidence Class** | `READ` (all cited source files & existing `serve.rs` integration tests verified), `INFERRED` (operator workflow failure sequences) |
| **Effort** | **M (3–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

Four day-to-day editorial actions freeze live publishing or prevent recovery without manual Git surgery on the server:

### 1.1 Adding a new environment (`staging`) to `site.toml` freezes live swaps and bricks the next production restart
`Remote::follow` fetches **only** the branches listed in the *currently running* instance's `site.environments()` (`READ`: [crates/whisper/src/fetch.rs](../../crates/whisper/src/fetch.rs), `L170`; [crates/adapter-git/src/verify.rs](../../crates/adapter-git/src/verify.rs), `L40-L45`; [crates/application/src/serving/start.rs](../../crates/application/src/serving/start.rs), `L290-L298`, `L725-L735`):

```rust
// crates/adapter-git/src/verify.rs:40-45
    for head in &heads {
        match &head.commit {
            None => problems.push(IntegrityProblem::MissingBranch {
                environment: head.environment.clone(),
                branch: head.branch.clone(),
            }),
```

```rust
// crates/application/src/serving/start.rs:725-735
fn sound(mut report: IntegrityReport, branches: Branches) -> Result<(), StartError> {
    if branches == Branches::Followed {
        let is_new =
            |one: &IntegrityProblem| matches!(one, IntegrityProblem::UnverifiedBranch { .. });
        report.problems.retain(|problem| !is_new(problem));
    }
    if report.is_sound() {
        Ok(())
    } else {
        Err(StartError::Damaged(report))
    }
}
```

When an admin adds `staging = "staging"` to `site.toml` and pushes:
1. The webhook fetch asks only for `main`, so `staging` is absent locally (`READ`).
2. The background blue-green swap evaluates the new commit's `site.toml`, sees `IntegrityProblem::MissingBranch` for `staging`, fails with `StartError::Damaged`, retries 6 times, and gives up — freezing all subsequent commits (`INFERRED`).
3. Worse, if the production server restarts, `StartError::Damaged` does **not** fall back to `served.toml` (`start.rs:290, 298`), so **production refuses to start at all** even though `main` is completely valid (`INFERRED`)!

### 1.2 A bad `site.toml` in the working copy blocks `whisper pull` from fetching the repair commit
`whisper pull` updates the working copy even when a validly signed commit contains a broken `site.toml` (`crates/whisper/tests/it/serve.rs:294-296`, `READ`). On the *next* `whisper pull`, `repository.rs` loads `site.toml` from the working copy *before* fetching (`READ`: `crates/whisper/src/repository.rs:111-153`), failing immediately with exit status `78` (`ExitStatus::InvalidConfiguration`) and refusing to pull the author's repair commit (`INFERRED`).

### 1.3 One invalid unpublished draft blocks all publishing and urgent legal takedowns
`content::check` sets `CheckedContent.invalid` if *any* content item — including an unpublished `status: draft` file — has a validation error (missing image `alt` text, unknown author, date-only timestamp) (`READ`: [crates/application/src/content/check.rs](../../crates/application/src/content/check.rs), `L421`; [crates/application/src/live/look.rs](../../crates/application/src/live/look.rs), `L347`):

```rust
// crates/application/src/live/look.rs:347
        Err(RebuildError::Invalid(invalid)) => Ok((None, Some((commit, Why::Invalid(invalid))))),
```

A single typo in an unfinished draft blocks the entire commit **and every later commit behind it**, including urgent corrections or legal takedowns, while `/_whisper/notice` still returns `202` and `/_whisper/health` returns `200` (`INFERRED`).

### 1.4 Default `git pull` merge commits freeze the branch (`ReversedMerge`)
When two authors work concurrently, running standard `git pull` (without `--rebase`) creates a merge commit whose *first parent* is the author's local commit and whose *second parent* is `origin/main` (`base`). `reversed_merge` (`READ`: [crates/application/src/repository/pull.rs](../../crates/application/src/repository/pull.rs), `L393-L394`) checks `line.last() == Some(base)` along `first_parents` only and permanently refuses the branch until someone force-pushes/rewrites remote history (`INFERRED`).

---

## 2. Real-World Impact

- **Routine Team Operations Freeze or Brick Production**: Multi-author Git collaboration (`git pull`), adding a `staging` branch, pushing a work-in-progress draft, or pushing a `site.toml` typo and trying to `whisper pull` the fix all stall or brick the site (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Discover & fetch newly added environment branches, and scope `MissingBranch` to the active environment** (`crates/whisper/src/fetch.rs`, `crates/application/src/serving/start.rs`):
   - After `pull` verifies a new commit on the served branch, inspect that commit's `site.toml` environments; if new branches appear that were not in the prior fetch set, immediately run a second `fetch + adopt` for the newly discovered branches before triggering the swap.
   - In `start::sound()`, treat `IntegrityProblem::MissingBranch` for a **non-served** environment as a warning rather than fatal `StartError::Damaged`, so missing `staging` never prevents `production` from starting or swapping.
2. **Make `whisper pull` self-healing when the checked-out `site.toml` is invalid** (`crates/whisper/src/repository.rs`):
   - If loading `site.toml` from the working copy fails during `whisper pull`, fall back to loading `Environments` from the last `served.toml` commit (or `.git/whisper/verified` tips, or fetching the currently checked-out branch / `HEAD`) so `whisper pull` can always fetch and adopt a signed repair commit! Update `specs/007-git-repository-access/contracts/whisper-cli.md` to document recovery-pull behavior.
3. **Quarantine invalid drafts without blocking valid publications, unpublishes, or deletions** (`crates/application/src/content/check.rs`, `crates/application/src/index/update.rs`):
   - For items with `status: draft` (never publicly visible), record schema/reference problems as structured warnings/diagnostics (`notices`, surfaced in logs and `whisper validate` / `whisper health`) and skip indexing the broken draft rather than failing the entire commit with `RebuildError::Invalid`.
   - Ensure deletions and `published → draft` unpublishes always take effect immediately even if an unrelated draft has a problem. (Keep `whisper validate` strict in CI/pre-commit so authors still catch draft errors locally.)
4. **Prevent and safely handle ordinary non-policy `ReversedMerge` commits** (`crates/application/src/repository/pull.rs`, `whisper init`):
   - Configure `branch.<name>.rebase = true` / `pull.rebase = true` in repositories created by `whisper init` and in `whisper admin` (`Feature 45`).
   - In `pull.rs`, keep the security invariant (a merge must never allow commits on a side branch to be judged under a policy that `base` had already superseded!), while permitting a reversed-parent merge **when `policy/*` did not change between the merge-base and `base`** (so every commit on both parents is authorized under the exact same active policy as `base`).

---

## 4. Verification & Contract Tests

1. **Single-webhook `staging` addition + restart test** (`crates/whisper/tests/it/serve.rs`): push one commit adding `staging = "staging"` to `site.toml`, deliver one notice, and verify live swap succeeds **and** a clean server restart boots `production` even if `staging` does not yet exist on the remote.
2. **Broken `site.toml` → `whisper pull` repair test**: pull a signed commit with invalid `site.toml`, push a signed repair commit to the remote, run `whisper pull`, and assert exit status `0` and restored `site.toml`.
3. **Broken draft + urgent takedown test**: commit an invalid `draft` alongside deleting/unpublishing a live post; verify the live post is removed immediately while the broken draft is logged as a warning and never served.
4. **Two-author `git pull` merge test**: verify a non-policy merge from two concurrent content authors under unchanged `policy/*` is accepted cleanly, while a reversed merge across a key-revocation `policy/*` change is still refused with `ReversedMerge`.
