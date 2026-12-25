# Progress: 032. Default theme and template hierarchy

Branch: `032-default-theme`

- [x] specify — 2026-12-25: spec written
- [x] clarify — 2026-12-25: 2 questions answered
- [x] spec approved by the user — 2026-12-25
- [x] plan — 2026-12-25: plan, research R1 to R17, data model, 6 contracts, quickstart; 4 spec changes, applied to the spec
- [x] plan approved by the user — 2026-12-25: with the four spec changes, and Chromium pinned for the accessibility check locally and in CI
- [x] tasks — 2026-12-25: 83 tasks
- [x] analyze — 2026-12-25: no critical finding; fixed 1 high (misspelled template names, FR-019 against the contract) and 4 medium (speed after US5, `npm ci` for the checker, a throwaway key that could ship, order of the last checks); second pass: none left
- [x] implement — 2026-12-25: 83 of 83 tasks; the project's owner signed the default theme
- [x] gates verified — 2026-12-25, on macOS, after the signature: toolchain, fmt, clippy, doctests, tests, coverage, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri, accessibility; and the timing tests `default_theme_timing` and `random_hierarchy_timing`. The required CI checks run every merge gate on every platform before the merge

## Base for speed (T001)

On `1b94d43`, a release build on the machine of development, one test at a time, all 15 within their bounds. Seconds that each whole test took:

| Test | Seconds |
| ---- | ------- |
| `index_timing`, redirects of a thousand commits | 20.2 |
| `index_timing`, ten thousand items of custom types | 18.6 |
| `index_timing`, ten thousand items resolved | 12.1 |
| `index_timing`, ten thousand posts | 36.9 |
| `index_timing`, ten thousand posts with links | 23.3 |
| `serve_timing`, a hundred stops under load | 3.3 |
| `serve_timing`, a million visitors | 3.5 |
| `serve_timing`, a thousand posts, start and idle | 9.0 |
| `serve_timing`, fifty visitors of ten thousand posts | 4.7 |
| `serve_timing`, one visitor who asks too much | 8.2 |
| `theme_timing`, two hundred files | 3.2 |
| `theme_timing`, no active theme | 3.7 |
| `theme_timing`, a theme that does harm | 4.3 |
| `theme_timing`, fifty visitors of the starter's theme | 11.0 |
| `theme_timing`, fifty visitors of a theme that fails | 5.9 |

Benchmarks count instructions, and are compared with those of the same commit, built anew each time.

## Speed

**The default theme under load (T020, T023, T065)**: 50 visitors at once on a site of 10,000 posts, in a release build. Before US5, 95 % of 10,000 answers took at most 2.31 ms, of 50 ms that are allowed. With the links of US5 the test still passes.

**While US5 was built**, the pages at the top for the end of each page were found by reading every page at the top. The index can leave hidden ones out by itself, so `ContentIndex::children` has a moment now, and only the 20 that are shown are read. The contract suite found that a draft was written in that list as if always visible; it is now written as never visible, which is part of schema 13.

**Timing tests after everything (T083)**, one after another, all 12 within their bounds. Seconds that each whole test took, beside those of T001:

| Test | T001 | Now |
| ---- | ---- | --- |
| `serve_timing`, a hundred stops under load | 3.3 | 3.4 |
| `serve_timing`, a million visitors | 3.5 | 3.5 |
| `serve_timing`, a thousand posts, start and idle | 9.0 | 9.2 |
| `serve_timing`, fifty visitors of ten thousand posts | 4.7 | 5.0 |
| `serve_timing`, one visitor who asks too much | 8.2 | 9.1 |
| `theme_timing`, two hundred files | 3.2 | 3.2 |
| `theme_timing`, no active theme | 3.7 | 4.0 |
| `theme_timing`, a theme that does harm | 4.3 | 4.8 |
| `theme_timing`, fifty visitors of a theme that fails | 5.9 | 6.6 |
| `default_theme_timing` (in the place of the starter's, 11.0) | — | 8.8 |
| `random_hierarchy_timing` | — | 0.2 |

The time of a whole test has its preparation in it, and says little about the answers.

## The browser check in CI (T082)

In the Linux container of this machine, with 4 cores: the build of `whisper`'s tests that `accessibility` needs took about 65 s, and writing the pages under 1 s. The last run of CI on `main` took 444 s for the Linux job `guardrails`, and 847 s for its longest job. So the check should not make CI longer. In that container, which is ARM, Debian's Chromium 156 looked at all views in 7 s and found the same as the pinned build on macOS: the faults that are there on purpose, and nothing else. The pinned build for Linux is for x86 and was only fetched, checked against its SHA-256, and not run here: CI is the first to run it.

## Benchmarks (T041, T083)

On Linux on ARM (CI has x86), against `1b94d43`, the last commit of `main`. At most +5 % is allowed.

With the links of US5, `serving/answer` rose by 6.4 % and `serving/request` by 5.9 %: the address of an author's listing and the pages above an item were looked up also when no theme was there to show them. They are looked up only for a theme now. After that:

| Benchmark | Change |
| --------- | ------ |
| `serving/answer`, `endpoint`, `feed`, `request`, `reuse` | +0.6 %, +0.1 %, −1.8 %, +0.2 %, +0.5 % |
| `templates/by-hand`, `render` | 0.0 %, −2.1 % |
| `themes/answer`, `listing`, `route` | −0.2 %, −1.2 %, 0.0 % |
| `resolution/archive`, `item`, `not-found`, `redirect` | +0.2 %, +0.5 %, 0.0 %, +0.3 % |
| `ingestion`, `policy`, `rendering` | between 0.0 % and +0.2 % |
| `extensions`, `proposals` | between −1.5 % and +0.5 % |

`themes`, `templates`, and those below were measured before that change, which only takes work away.

## The specification, item by item (T078)

Each of FR-001 to FR-037 and SC-001 to SC-010 is in the table *Coverage of the Spec* of [tasks.md](tasks.md), with the tasks that test and make it. The tests that these tasks name are there and run.

**Only people can check these, and nobody has yet**:

- **SC-001** (quickstart.md 6): somebody who never used WhisperCMS makes a site with the default theme by the guide alone, in under 5 minutes. What the guide says to type is run by a test.
- **SC-005** (quickstart.md 7): somebody who knows WordPress gives one category another look in under 5 minutes, without code. The guide's example is run by a test.
- **SC-003, the part by hand, and FR-026** (quickstart.md 8): the list of `docs/guide/default-theme.md`, with a keyboard, a screen reader, zoom, and more contrast. The part of the machine reports nothing.

**What the last checks found**

- Coverage showed 57 places of this feature that no test reached. Most were reads of the index and the repository that fail: tests now fail each read in turn. The words that `whisper theme add` reports are made in `application` now, where a replaced and a newer version can be tested; `whisper` cannot test them, as only the project's key can sign another version.
- `search/words` does 39.8 million instructions in this machine's container (ARM), below the 40 million that a benchmark needs. `main` does no more, and in CI (x86) it does 43 million. So nothing was changed.
- `cargo xtask check --only accessibility` installs the npm packages of the fixtures again, so it must not run beside the tests of the SDK. One run of `cargo xtask check` does them one after another, and in CI they are on different machines.

## Quickstart (T076) and local checks (T077), 2026-12-25

- Before the signature, steps 1 to 5 passed, but for one test of step 3, which waited for the signature of the project's owner (T080): `default_theme_package::it_is_signed_with_the_key_of_the_project`.
- `cargo xtask check --except timing benchmarks`, from a clean state of coverage: every guardrail passed but `tests`, for the same test, with coverage of 100 % of regions, functions, and lines.
- After the signature (step 9), all of them pass. `tests` and `coverage` ran apart from the others, as their first run was killed (signal 9) before it wrote anything; by what is not known.
- No private half of a key is in the change (T081). The one text that looks like it is the first line of one, in a test that `whisper init` refuses it, and was there before.
