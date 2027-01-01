---
name: next-feature
description: Start or resume the next WhisperCMS feature from docs/features.md and take it through the full Spec Kit cycle (specify, clarify, plan, tasks, analyze, implement), pausing for the user's review after the spec and after the plan. Use when the user asks to implement, build, start, continue, or resume the next feature, or a specific feature by number.
argument-hint: "[feature number] — optional; defaults to the first feature not yet Implemented"
---

# Next feature

Drive one feature from `docs/features.md` through spec-driven development. Follow `CLAUDE.md` and
`.specify/memory/constitution.md` throughout; they override anything in the Spec Kit skills.

## Input

```text
$ARGUMENTS
```

If the input names a feature number, use that feature. Otherwise use the first feature whose status
line is not `**Status:** Implemented`. If the named feature is already Implemented, stop and say
so.

## The progress file

Every feature keeps a progress file at `specs/0NN-short-name/progress.md`. It is the record of
which steps are finished and what the user approved, so any later run can resume exactly where the
last one stopped. Create it when the feature starts, with every step unchecked:

```markdown
# Progress: 0NN. Feature title

Branch: `0NN-short-name`

- [ ] specify
- [ ] clarify
- [ ] spec approved by the user
- [ ] plan
- [ ] plan approved by the user
- [ ] tasks
- [ ] analyze
- [ ] implement
- [ ] gates verified
```

When a step finishes, check its box and append the date and a short note, such as
`- [x] clarify — 2026-12-16: 3 questions answered` or
`- [x] spec approved by the user — 2026-12-16`. Mark a step done only once it is complete, never in
advance. If the user asks for changes to an approved spec or plan, uncheck that approval and every
later step that depends on it, then redo them. The file is committed with the feature, so it also
records how the feature was built.

## 1. Find the feature, and start or resume it

1. Read `docs/features.md`. Each feature is a `### NN. Title` heading followed by a status line:
   `**Status:** Planned`, `**Status:** In progress — specs/0NN-short-name/`, or
   `**Status:** Implemented — specs/0NN-short-name/`.
2. Select the feature as described under Input. If the user named no feature and an earlier
   feature is still `In progress`, select that one instead: unfinished features come before new
   ones. Its three-digit number is `0NN` (feature 7 → `007`).
3. Look for work that already exists for this feature, whatever its status line says:
   - a local or remote branch matching `0NN-*` (`git branch --all --list '*0NN-*'`);
   - a spec folder matching `specs/0NN-*/`, on any of those branches or in the working tree.

   If the status is `In progress`, or any such branch or folder exists, **resume** (step 1.4).
   Otherwise **start** (step 2). This way a run that stopped part-way through setup is resumed
   instead of started again.
4. **Resume.**
   1. Get onto the feature's branch:
      - If you are already on it, stay there and keep any uncommitted changes. They are most
        likely unfinished work from the last run, so never stash, discard, or commit them on your
        own.
      - If you are on another branch, check the working tree first (`git status --porcelain`). If
        it is not clean, stop and ask the user what to do with those changes. Otherwise switch to
        the feature's branch, tracking the remote branch if only that exists.
      - If no branch exists but a spec folder does, create the branch from an up-to-date `main` as
        in step 2.2 and continue there.
   2. Make sure the status line reads `**Status:** In progress — specs/0NN-short-name/`, using the
      existing folder name, and correct it if not.
   3. Read `specs/0NN-short-name/progress.md` and continue at the first unchecked step:

      | First unchecked step | Continue at |
      | -------------------- | ----------- |
      | specify | step 2.3 |
      | clarify | step 3 |
      | spec approved by the user | step 4 |
      | plan | step 5.1 |
      | plan approved by the user | step 5.3 |
      | tasks | step 6.1 |
      | analyze | step 6.2 |
      | implement | step 7 (from the first unchecked task in `tasks.md`) |
      | gates verified | step 8 |

      If there is no `progress.md` (for example, the feature was started by hand), create one.
      Check off the steps whose results exist: `spec.md` for specify, `plan.md` for plan,
      `tasks.md` for tasks, and every task checked for implement. Leave clarify, both approvals,
      analyze, and gates verified unchecked, then continue at the first unchecked step. Rerunning
      analysis or a review is cheap, and skipping one is not safe.
   4. Tell the user which feature you are resuming, the step you are continuing at, and any
      uncommitted changes you found. Then continue.

## 2. Start: create the branch, the progress file, and the spec

1. Show the user the feature number, title, and description, and say that you are about to create
   its branch and spec.
2. Check that the working tree is clean (`git status --porcelain`). If it isn't, stop and ask the
   user what to do with the changes. Then update `main` and branch from it: `git switch main`,
   `git pull --ff-only`, `git switch -c 0NN-short-name`. Make the short name 2–4 lowercase,
   hyphenated words from the feature title (feature 18 "Server runtime" → `018-server-runtime`). If
   `main` has no upstream or the pull fails, tell the user and ask how to proceed.
3. Right away, before any slower work, so an interrupted run can be resumed:
   - create `specs/0NN-short-name/progress.md` as shown above;
   - in `docs/features.md`, set this feature's status line to
     `**Status:** In progress — specs/0NN-short-name/`.
4. Run the `speckit-specify` skill. As its input, pass the feature's title and full description
   from `docs/features.md`, plus `SPECIFY_FEATURE_DIRECTORY=specs/0NN-short-name` so it writes into
   the folder that already exists instead of choosing its own number. When `spec.md` is written,
   check off **specify**.

## 3. Clarify the spec

If `spec.md` contains `[NEEDS CLARIFICATION` markers, or the feature touches an open decision listed
at the end of `docs/features.md`, run the `speckit-clarify` skill and let the user answer its
questions. Check off **clarify**, noting either the questions answered or "nothing to clarify".

## 4. Pause: review the spec

Stop and summarize the spec for the user: its user stories with priorities, its key functional
requirements, its success criteria, and its Constitution Alignment section. Ask whether to proceed
to planning or what to change. Apply any requested changes to `spec.md` and ask again. When the
user approves, check off **spec approved by the user**. Do not plan before that.

## 5. Plan, then pause: review the plan

1. Run the `speckit-plan` skill.
2. Check the plan's Constitution Check table. Every row must be answered. Any "No" needs a
   justification in Complexity Tracking, and rows 1 (Principle VII) and 9 (Principle IX) allow
   none. If the plan breaks a rule without justification, fix the plan before showing it. Then
   check off **plan**.
3. Stop and summarize for the user:
   - the crates added or changed and their circles;
   - the new contracts (traits and public signatures);
   - the new dependencies, data stores, `dyn`, and `unsafe`, if any;
   - the merge gates this feature switches on, and those still not applicable;
   - the arc42 sections the feature will update.

   Ask whether to proceed or what to change. When the user approves, check off
   **plan approved by the user**. Do not generate tasks before that.

## 6. Tasks and analysis

1. Run the `speckit-tasks` skill. Its wording says tests are optional, but this project requires
   them. Make sure `tasks.md` has contract tests for every contract in the plan, written before
   their implementation, placed in `crates/<crate>/tests/` or as doctests, with no `#[cfg(test)]`
   in `src/`. Each new port needs a fake and a conformance suite in `crates/testkit/`. Add any
   that are missing. Don't add a task for watching CI on the pull request: the required checks are
   a condition for merging (step 8), not a task, so `tasks.md` can be complete before the push.
   Then check off **tasks**.
2. Run the `speckit-analyze` skill. Fix every CRITICAL and HIGH finding in the spec, plan, or tasks,
   then run it again. If a finding needs a decision only the user can make, stop and ask. When no
   CRITICAL or HIGH findings remain, check off **analyze**, noting what was fixed.

## 7. Implement

Run the `speckit-implement` skill. Work through `tasks.md` in order, checking off each task as it
is done, so an interrupted run can resume at the first unchecked task. If implementation reveals
that the spec or plan is wrong, stop, explain the problem, and propose the change to those
documents instead of silently diverging from them. Agreed changes to an approved spec or plan
uncheck its approval in `progress.md` (see The progress file). When every task is checked, check
off **implement**.

## 8. Verify and finish

The feature is finished in one commit and one CI run. Everything is recorded as if CI will pass,
because `main` accepts the pull request only once its required checks pass: if CI fails, the fix is
a new commit on the same branch anyway, and if it passes, no second commit and CI run is needed.

1. Run the fast local checks (`docs/contributing/engineering-standards.md`, *Local check*), from a clean
   coverage state: `cargo llvm-cov clean --workspace`, then
   `cargo xtask check --except performance benchmarks` on this machine. Also run by name what the
   feature adds or changes of the functional and performance tests that need a release build, and of
   the reference tests (`cargo xtask reference NAME`). Don't run the whole performance suite, the
   benchmarks, or other platforms locally: the required CI checks run every merge gate on every
   platform, in parallel. Report each local check as passed, failed, or not applicable, and name
   the gates that only CI runs.
2. If any local check fails or any task is unchecked, the feature is not done. Fix it, or report
   what is blocking it, and leave both the status and **gates verified** unchanged.
3. Update the `docs/arc42/` sections the plan named, and regenerate diagrams if the model or flows
   changed (`cargo make generate-diagrams`, then `cargo make check-diagrams`).
4. Only when every task is checked and every fast local check passes:
   - check off **gates verified**, listing the checks that passed locally and noting that the
     required CI checks run every merge gate on every platform before merge;
   - change the feature's status line to `**Status:** Implemented — specs/0NN-short-name/`.
5. Summarize for the user: what was built, the result of each gate, the arc42 changes, and anything
   deferred. Offer to commit, push, and open the pull request with
   `.github/pull_request_template.md`, with the gate checkboxes ticked that the local run covered, but
   don't commit, push, or open it until the user says so.
6. After the pull request is opened, watch its checks and report the result. If a required check
   fails, fix the cause in a new commit on the same branch, after the user agrees, and leave the
   status line and **gates verified** as they are: the fix must make the checks pass before the
   pull request can merge.

## Rules

- One feature per run. After finishing, don't start the next feature on your own.
- Never mark a feature Implemented on a branch whose fast local checks fail, and never edit another
  feature's status line.
- Never merge a pull request, even with an administrator bypass, until every required check has
  passed on its latest commit. The ruleset "required checks" has no bypass (AD-187); never change it
  to merge. That keeps an Implemented status off `main` until CI has confirmed it.
- Never check a step in `progress.md` that isn't finished, and never check an approval the user
  didn't give.
- Keep `docs/features.md`, the branch, the spec folder, and `progress.md` in step: the status line
  always names the folder that holds the feature's spec and progress file.
