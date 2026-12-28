# Progress: 039. Live content updates

Branch: `039-live-content-updates`

- [x] specify — 2026-12-27: `spec.md` written, with two open questions for the user
- [x] clarify — 2026-12-27: 2 questions answered, and changes are never applied in part
- [x] spec approved by the user — 2026-12-27, after four changes
- [x] plan — 2026-12-27: with research, data model, contracts, and quickstart; five spec changes to approve
- [x] plan approved by the user — 2026-12-27: with its five spec changes, the `chrono` exception until 2027-06-30, and the smaller library builds. Feature 57 will most likely use SQLite or something like it for the operational store. Changed and approved again on 2026-12-27: each commit checks only the changed files and what depends on them, as the whole check took 3.3 s (T002)
- [x] tasks — 2026-12-27: 82 tasks; T083 and T084 added with the change of the plan
- [x] analyze — 2026-12-27: no CRITICAL or HIGH finding left. Fixed: the approved spec changes were not in the spec; who owns the note when a site has several servers (IV.8); a test that no configuration can change unseen; a wrong reference and an order of tasks
- [x] implement — 2026-12-28: all 84 tasks; the two checks that need accounts and people were not done, as the user decided (T082, below)
- [x] gates verified — 2026-12-28: allowlist, audit, clippy, coverage, deny, dependency-graph, doctests, fmt, miri, mobile, source-rules, tests, toolchain, and accessibility passed on macOS, and the feature's timing tests; benchmarks passed on Linux. The required CI checks run every merge gate on every platform before merge

## Measured before the first change (T001)

2026-12-27, `bc99ea5e`, on the developer's Mac, release build:

| What | Figure |
| ---- | ------ |
| 95 % of 10,000 answers with 50 visitors and 10,000 posts | 1.86 ms |
| The same while one visitor asks too much | 1.83 ms |
| A million visitors | 3.42 s; 41,968 to 47,888 KB |
| Server of 1,000 posts | started in 52 to 60 ms; idle with 53,776 to 54,048 KB in five starts, of 51,200 KB allowed: **the test fails on macOS** |
| Rebuild of 10,000 posts of 10 KB with about 65 links each | 13.6 to 13.8 s |

The memory on macOS is not new: `a92707f3` (feature 38) took 58,400 KB, and one unit for each crate took about 5 MB off. Feature 38 recorded why: macOS keeps 9 MB that the writing of the sitemap gave back. The limit is unchanged. CI checks it on Linux, where it holds. T017 changes how the sitemap is written, so it is measured again there.

Benchmarks on Linux in a container, the same day, instructions at `bc99ea5e`:

| Benchmark | Instructions |
| --------- | ------------ |
| `ingestion/check-content` | 1,222,261,052 |
| `ingestion/rebuild-index` | 4,774,212,699 |
| `ingestion/rebuild-index-full` | 2,499,764,720 |
| `rendering/ordinary-post` | 10,215,496 |
| `rendering/stored-post` | 58,630 |
| `search/rebuild-index` | 5,263,264,127 |
| `search/words` | 956,532 |
| `serving/answer` | 143,192 |
| `serving/endpoint` | 222,533 |
| `serving/feed` | 3,717,229 |
| `serving/menus` | 72,582 |
| `serving/regions` | 318,245 |
| `serving/request` | 210,535 |
| `serving/reuse` | 958 |
| `serving/sitemap` | 93,358,257 |
| `rendering/stored-post` | costs |

Idle memory with the sitemap in an index of its own (T017), 1,000 posts: on Linux 41,820 to 42,340 KB, and 40,148 to 41,756 KB before (three starts each; limit 51,200 KB). On macOS 58,160 KB in one start, and 53,776 to 54,048 KB before: over the limit both times. To be looked at again when updates work.

## Not done: the checks by a person (T082)

Decided by the user, 2026-12-28. Both can be done later.

- Step 8 of the quickstart: no webhook of a real GitHub, GitLab, or Forgejo has reached a server. Our tests sign notices as each host's documentation says. GitHub's has a complete example, which is in the tests; GitLab's and Forgejo's have none, so a real delivery matters most there, above all for Forgejo, whose form is new.
- SC-012, step 9: nobody who knows only the guide has said from the log why a commit does not appear, so the two minutes are not measured. Our tests check that the guide has each reason with what to do.

## Found at the end

- Idle memory on macOS is still over the limit of feature 18: 58,160 KB in one start, and 53,776 to 54,048 KB before this feature. On Linux, where CI checks it, 42,420 to 42,584 KB. Test and limit are unchanged.
- The random tests `random_told` and `random_updates` sometimes had too little happen in their histories to pass their own check of that. The histories are longer now, and each of `random_updates` changes the configuration. What they demand is unchanged.
