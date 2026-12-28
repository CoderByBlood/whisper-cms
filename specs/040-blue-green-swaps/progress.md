# Progress: 040. Blue-green configuration swaps

Branch: `040-blue-green-swaps`

- [x] specify — 2026-12-28: 26 requirements, 11 success criteria
- [x] clarify — 2026-12-28: 2 questions answered (sample pages before a swap; what is not in Git needs a restart)
- [x] spec approved by the user — 2026-12-28
- [x] plan — 2026-12-28: no new crate, dependency, `dyn`, or `unsafe`; 5 spec changes and one question for the user
- [x] plan approved by the user — 2026-12-28: with its 5 spec changes, and a 6th: a start falls back to the commit served last. The signature-check fix (research R14) is done on this branch
- [x] tasks — 2026-12-28: 66 tasks, 1 done
- [x] analyze — 2026-12-28: all 28 requirements and 12 success criteria covered; fixed: rules of `Swap` without an implementing task, a wrong path, no check of the time limit with 100,000 items; nothing CRITICAL or HIGH is left
- [x] implement — 2026-12-28: all 66 tasks; the check that needs a person, SC-010, was not done, as the user decided (T064, below)
- [x] gates verified — 2026-12-28: allowlist, audit, clippy, coverage, deny, dependency-graph, doctests, fmt, miri, mobile, source-rules, tests, toolchain, and accessibility passed on macOS, and the feature's timing tests; benchmarks passed on Linux before the last changes. The required CI checks run every merge gate on every platform before merge

## Baseline (T002), 2026-12-28

On the developer's Mac, release build, before any code of this feature but the fix of T001:

- 11 timing tests of serving and live updates: 10 pass. Changed posts among 10,000 are visible after 0.37 to 0.54 s; 95 % of 10,000 answers within 1.6 to 2.2 ms while commits are taken up.
- **Fails already here**: `serve_timing::a_site_of_a_thousand_posts_starts_in_a_second_and_then_idles` with 57.7 MB idle, against 50 MB. Known on macOS; CI runs it on Linux, where it passes.

## First run of the timing tests of this feature, 2026-12-28

On the developer's Mac, release build, 7 tests: 5 passed.

- SC-001: 1,000 random sequences with 1,110 swaps gave the answers of a server started on the same commit, in 195 s.
- SC-003: on a site of 10,000 posts a title was in force after 1.0 to 1.1 s, other addresses for all posts after 3.1 s.
- SC-007: a server ended at 100 points of a swap started normally each time.
- SC-008: 100 swaps took the memory from 68.9 to 59.8 MB, and the site's folder from 1,892,270 to 1,892,276 bytes.
- SC-002 over HTTPS passed. Over plain HTTP the test used up the network ports of the machine: 25 of its 50 visitors opened connections without a pause. They now wait 50 ms before each new one, over HTTPS too; **approved by the user, 2026-12-28**. The 100 swaps and the 50 visitors are as they were.
- SC-004 found a defect: making an instance emptied the folder of the delivered files, so a visitor could get status 500 for a picture. The new instance now shares the folder (`swap_visitors::files_that_are_delivered_stay_there`).

The run was made before those two changes. In a second one, after them, the 6 tests of `swap_timing` passed: 1,009,821 and 990,648 answers over 100 swaps each, over HTTP and HTTPS, none failed; a title was in force after 0.8 s, other addresses after 3.1 s; memory from 68.7 to 61.8 MB.

**Change of the spec, approved by the user on 2026-12-28**: FR-028 stood against scenario 6 of user story 1. A commit that takes a needed right from a plugin failed as a swap, so the plugin kept the right. Now withdrawing a right, or the trust in a publisher, always takes effect, even if the plugin or the theme then stops. Everything else that is refused still stops the swap.

## Later runs, 2026-12-28

- **Linux** (container, 4 cores, release build): all 18 timing tests of swaps, live updates, and serving pass. SC-001: 1,000 sequences in 12 s. SC-002: 482,952 and 426,524 answers over 100 swaps each, none failed. SC-003: 0.6 s for a title, 3.0 s for other addresses. SC-004: 95 % within 3.1 ms. SC-008: memory from 34.4 to 36.2 MB, 6 bytes more on the disk. The idle server stays under 50 MB (SC-009).
- **macOS**: SC-001 takes 189 s, as the disk is waited for.
- SC-001 found a defect on Linux: a commit that came within a millisecond of a finished swap was told as "an instance that took too long is still being made", and tried again a moment later. Corrected.
- **100,000 posts, once by hand** (T021, macOS): a title was in force after 11 s and 10.5 s, other addresses for all posts after 33 s; the limit is 30 minutes. Right after three swaps the server took 1.0 GB of memory.
- **Quickstart**, steps 1 to 5 and 7: as written. The loop of step 7 never failed. Taking the rights of the default theme away does not stop it, as it can do without them.
- **Benchmarks** (T002, T066; Linux, against `41b5d17d`): all 42 unchanged, from -1.6 % to +0.5 % of the instructions. A request of a page takes 0.2 % fewer.
- **Fast local checks** (T061, T065; macOS, from a clean coverage state): tests, coverage, toolchain, fmt, clippy, doctests, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri, and accessibility pass, and so do all 13 timing tests of swaps and live updates in a release build. The timing tests on Linux and the benchmarks ran before the last changes, which concern failures and the order of a note and a line of the log.
- Closing the last gaps in coverage found one defect: the log said that a new instance serves the site a moment before the server noted its commit, so a stop in between could take the next start back too far. Corrected.

## Not done: the check by a person (T064)

The user decided on 2026-12-28 to record it as not done:

- **SC-010**: nobody who knows only the guide has tried to find from the log, in under two minutes, why a change of configuration is not in force and what to do. Tests hold that each line of the log is in the guide with what to do. Whether a person finds it in that time is not known.
- **First run of CI** (pull request 105), corrected: a copy of an index had its lock files too, for which Windows turned away whoever opened the index; the server said that it serves before it noted its commit, so one that ended right then was compared with an older commit at the next start; the theme of the timing test of components failed at the front page, for which a start now stays with the earlier commit; and a line that was reached only by chance has a test of its own.
- **Second run of CI**, corrected: the integrity check of a swap is faster (research R14), and that no more than two former instances wait is seen in time on a slow computer too, for the coverage on Windows.
- **Third run of CI**, corrected with the user's approval of 2026-12-28: two tests of feature 39 gave a fetch that is to succeed the 300 ms after which a silent remote is given up, and now give it the usual patience; and the test of refused commits waited exactly one second for the branch to be back, and now waits until it is, for up to ten.
