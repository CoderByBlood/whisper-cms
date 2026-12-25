# Progress: 030. Site search

Branch: `030-site-search`

- [x] specify — 2026-12-24: 2 questions open (FR-002, FR-004)
- [x] clarify — 2026-12-24: 2 questions answered (terms and marked fields are searched; words match by the rules of the site's language)
- [x] spec approved by the user — 2026-12-24
- [x] plan — 2026-12-24: revised at the user's request: `tantivy` replaces `redb` as the only engine of the index, and the documents and decisions of earlier features are updated with it. The index also stores the HTML of items. 6 spec changes, one dependency exception (`frostem`, III.3), and two duplicate versions (`itertools`, `windows-sys`)
- [x] plan approved by the user — 2026-12-24: with the 6 spec changes, `frostem`, and the two duplicate versions
- [x] tasks — 2026-12-24: 81 tasks
- [x] analyze — 2026-12-24: 0 critical, 1 high (stored HTML of a hidden item), 5 medium, and 2 low findings, all fixed; the second run found none
- [x] implement — 2026-12-24: 81 tasks; T032 and T037 were replaced (below), and SC-008 is not measured
- [x] gates verified — 2026-12-24, on macOS: toolchain, fmt, clippy, tests, coverage (100 %), doctests, mobile, dependency-graph, allowlist, source-rules, deny, audit, and miri; by name in a release build: `search_timing`, `random_searches_timing`, `index_timing`, `serve_timing`, `content_timing`, and `theme_timing`; all benchmarks in a Linux container. The required CI checks run every merge gate on every platform before merge

## Changes agreed during implementation

- 2026-12-24: `IndexStore::rebuild` takes the site's content types (contracts/library-api.md). The prototype had a fixed list of fields and so did not show that the engine needs them before the first item. Approved by the user.

## Found during implementation

- 2026-12-24: feature 18 refuses a second server on one site directory (its edge cases), and only the lock of the old engine did that. The plan had missed it. The rule stays: the server has a lock of its own, `serve.lock`, and refuses before it pulls. No approved requirement changes.
- 2026-12-24: the first run of the collection of SC-006 (T049; 46 searches in English, German, and French): the best answer is first for 43 (93 %), and 3 searches do not find it at all: `child sailing` (*Sailing with children*), `wandern` (*Wanderungen rund um den See*), and `vélos` (*Réparer un vélo*). The published rules of FR-004 do not join these forms, so no weight can change it. **Decided by the user on 2026-12-24**: the limits of the rules are accepted. SC-006 now asks for the first three only where the rules join the words; the three stay in the collection as misses. The same rules keep `photo` and `photos` apart in French, `Foto` and `Fotos` in German and Dutch, and `mouse` and `mice` in English.

- 2026-12-24: a change to the spec, **approved by the user on 2026-12-24**: an edge case said that a theme's lookup waits up to a second for a place, as the search page does. A handler has 100 ms for everything, so the lookup could never have said that it is busy. It now waits at most 20 ms (research R10).
- 2026-12-24: the plan let 16 searches wait. SC-001 has 50 visitors search at once, and some were refused. 48 may wait now, and at most eight run; the targets did not change.
- 2026-12-24: smaller corrections of the plan, in the documents they concern: a third way to find other forms of a word without accents (R3); words from the stored HTML and not from a second reading of Markdown (R6), which replaces T032 and T037; 13 lists of common words and not 14 (R5); codes −4 and −5 of the host interface; the JSON of `whisper search` names items as `whisper content list` does; no new keys in test files; the test of random sites is in `adapter-index`, with the real index.
- 2026-12-24: T080: an agent walked through quickstart.md by hand, with settings of its own, and everything was as it says.
- SC-008 (a box added to a theme in under five minutes with the guide alone) needs a person who has not seen the guide. It is not measured. The three steps of the guide are lines of the starter theme, which a test compares.

- 2026-12-25: the first run of CI found three defects, all fixed in code, with no limit changed:
  - An excerpt read its whole text when that was one long paragraph, with an allocation for each word, as `first_words` had been rewritten to share its reading with search. Lists of posts were three to four times slower, and two timing tests missed their 50 ms on slower machines. The benchmarks have short paragraphs and did not show it. `html_text_timing` now does. In a Linux container with four processors, 95 % of answers to 50 visitors take 4.5 ms (20 ms with the defect, 7 ms at a14578f), and the pages of `settings_timing` 17 to 18 ms (40 ms, 20 ms).
  - On Windows, a reader could make a rebuild in another process fail (R15). This needs one `dyn`, `dyn FileHandle` (plan.md, Constitution Check, row 4). **Approved by the user on 2026-12-25**, with the change of the plan.
  - A test of `whisper validate` expected paths as Unix writes them.
- 2026-12-25: the second run of CI passed on Windows and in every other check but `timing (linux)`: SC-001 took 76.7 ms of its 50 ms. Fixed in code, with no limit changed (R10): a search read again which items are visible, those who waited for a place were overtaken by those who came later, and a page read the record of each item it lists twice. In a Linux container with four processors, 95 % of the searches of 50 visitors take 6.8 ms (15 to 20 ms before).

## Measurements

Development machine (Apple silicon), release builds. Limits are those of the tests.

### Before (T001, 2026-12-24, on a14578f with `redb`)

1,394 tests of the four crates pass. All 11 timing tests pass:

| Test | Time or memory |
|------|----------------|
| 10,000 posts with links: rebuild; rendering, median and 95 % | 4.67 s; 1.16 ms, 1.33 ms |
| A million visitors: memory before and after | 30,752 KB, 42,528 KB |
| A site of 1,000 posts: start; memory when idle | 93 ms; 39,904 KB |
| 50 visitors of 10,000 posts: 95 % of answers | 2.37 ms |
| The same beside one visitor who asks too much | 2.59 ms |

| Benchmark | Time |
|-----------|------|
| `ingestion/check-content` | 58.64 ms |
| `ingestion/rebuild-index` | 118.20 ms |
| `ingestion/rebuild-index-full` | 126.17 ms |
| `resolution/item` | 3.85 µs |
| `resolution/archive` | 2.73 µs |
| `resolution/redirect` | 8.30 µs |
| `resolution/not-found` | 3.19 µs |
| `rendering/ordinary-post` | 439.52 µs |
| `rendering/many-links` | 1.65 ms |
| `rendering/much-html` | 2.17 ms |
| `serving/answer` | 8.12 µs |
| `serving/request` | 46.01 µs |
| `serving/endpoint` | 46.07 µs |
| `themes/route` | 6.27 µs |
| `themes/listing` | 134.20 µs |
| `themes/answer` | 11.99 µs |

### The new engine and stored HTML (T013, T026, 2026-12-24)

The engine alone passed every present limit: a million visitors 48,592 KB; a site of 1,000 posts starts
in 73 ms and is idle at 35,024 KB; 50 visitors, 95 % of answers in 2.84 ms, and 2.96 ms beside one who asks
too much. The first count on Linux was over the 5 % for lookups; they were made cheaper in code: a record
is read without a copy, one block of a list is read at a time, and text that is ASCII skips the
composition of Unicode. No limit was changed.

With stored HTML, 10,000 posts with 20 links each are built in 15.5 s (4.67 s before; limit 60 s), and
stored HTML is read in 6.75 µs at the 95th percentile, against 1.28 ms for rendering it.

Instructions on Linux (arm64, in a container), against a14578f; every benchmark that is not here is
within 1 %:

| Benchmark | Before | Now | Change |
|-----------|--------|-----|--------|
| `ingestion/rebuild-index` | 1,636,735,506 | 5,116,822,132 | +212.6 % |
| `ingestion/rebuild-index-full` | 1,639,153,079 | 3,329,154,728 | +103.1 % |
| `rendering/stored-post` | (`ordinary-post`: 10,409,812) | 58,178 | new |
| `resolution/archive` | 39,951 | 34,266 | −14.2 % |
| `resolution/item` | 62,498 | 58,217 | −6.8 % |
| `resolution/not-found` | 72,117 | 37,053 | −48.6 % |
| `resolution/redirect` | 117,491 | 93,462 | −20.5 % |
| `serving/answer` | 161,550 | 140,648 | −12.9 % |
| `serving/endpoint` | 262,435 | 225,048 | −14.2 % |
| `serving/request` | 230,692 | 213,293 | −7.5 % |
| `themes/listing` | 2,849,748 | 2,295,718 | −19.4 % |
| `themes/route` | 188,245 | 35,482 | −81.2 % |

Before the HTML was stored, the two rebuild benchmarks had risen by 2.7 % and 4.7 %, so the rest of the
rise is the rendering.

2026-12-24: the user was given these numbers and approved an entry for each of the two rebuild benchmarks in
`benchmark-explanations.toml` (214 % and 104 %).

### Search (T074, 2026-12-24)

`search_timing`, release build: 10,000 posts of about 10 KB, words as unevenly spread as in a text.

| Target | Limit | Development machine | Linux container, 4 processors |
|--------|-------|---------------------|-------------------------------|
| SC-001: 50 visitors, 95 % of 2,000 searches | 50 ms | 6.0 ms | 14.2 ms |
| SC-002: the costliest searches | 200 ms | 20.6 ms | 20.0 ms |
| SC-003: pages beside costly searches, 95 % | 50 ms | 2.4 ms | 4.3 ms |
| SC-004: building the index | 60 s | 19.6 s | 19.6 s |

### At the end (T079, 2026-12-24)

All benchmarks on Linux (arm64, in a container) against a14578f, on sites with search off (SC-005). None costs
over 2.7 % more, but for the two with an explanation: `ingestion/rebuild-index` +213.1 % (214 %
approved) and `ingestion/rebuild-index-full` +103.3 % (104 % approved). Lookups, archives, redirects,
answers, and listings of themes cost 7 % to 81 % less. New: `search/words`, 1,622,624 instructions
(66 µs), and `search/rebuild-index`, 6,940,809,311 (295 ms), the same site as
`ingestion/rebuild-index` with search on.
