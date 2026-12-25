# Progress: 031. Feeds

Branch: `031-feeds`

- [x] specify — 2026-12-25
- [x] clarify — 2026-12-25: 2 questions answered
- [x] spec approved by the user — 2026-12-25, with the four differences from pages
- [x] plan — 2026-12-25: Constitution Check answered, no new departure
- [x] plan approved by the user — 2026-12-25, with its three spec changes
- [x] tasks — 2026-12-25: 87 tasks
- [x] analyze — 2026-12-25: 1 CRITICAL (tests of `application` with real adapters), 3 HIGH (types of the port, `Template`, `FeedError`), and wrong file names fixed; none left; all 44 requirements have tasks
- [x] implement — 2026-12-25: 87 tasks; steps 6 to 8 of the quickstart are left to the owner (below)
- [x] gates verified — 2026-12-25: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit, and miri pass on macOS, and `feeds_timing` and `random_feeds_timing` in a release build. The required CI checks run every merge gate on every platform before the merge

## Measurements

Development machine (Apple silicon), release builds. Limits are those of the tests.

### Before (T001, 2026-12-25, on ef5f616)

All 16 timing tests of `serve_timing`, `index_timing`, `search_timing`, and `theme_timing` pass:

| Test | Time or memory |
|------|----------------|
| 10,000 posts with links: rebuild; rendering, median and 95 % | 16.91 s; 1.17 ms, 1.25 ms |
| 10,000 posts: 95 % of 2,000 searches | 4.74 ms |
| A million visitors: memory before and after | 43,888 KB, 50,032 KB |
| A site of 1,000 posts: start; memory when idle | 71 ms; 34,512 KB |
| 50 visitors of 10,000 posts: 95 % of answers | 2.21 ms |
| The same beside one visitor who asks too much | 2.10 ms and 2.04 ms |
| Pages beside a theme that does harm: 95 % of answers | 0.63 ms |
| 50 visitors of the starter's theme: 95 % of answers | 2.40 ms |
| 50 visitors of a theme that always fails: 95 % of answers | 2.01 ms |

| Benchmark | Time |
|-----------|------|
| `ingestion/check-content` | 55.83 ms |
| `ingestion/rebuild-index` | 264.63 ms |
| `ingestion/rebuild-index-full` | 201.31 ms |
| `resolution/item` | 3.09 µs |
| `resolution/archive` | 1.68 µs |
| `resolution/redirect` | 4.74 µs |
| `resolution/not-found` | 1.58 µs |
| `rendering/ordinary-post` | 419.33 µs |
| `rendering/many-links` | 1.64 ms |
| `rendering/much-html` | 1.73 ms |
| `rendering/stored-post` | 2.52 µs |
| `serving/answer` | 7.05 µs |
| `serving/reuse` | 40.13 ns |
| `serving/request` | 42.93 µs |
| `serving/endpoint` | 45.81 µs |
| `policy/allowed` | 990.80 ns |
| `policy/denied` | 535.40 ns |
| `extensions/check` | 278.46 µs |
| `extensions/invoke` | 3.48 µs |
| `extensions/dispatch` | 26.29 µs |
| `extensions/emit` | 12.16 µs |
| `extensions/endpoint` | 8.39 µs |
| `extensions/service-call` | 41.04 µs |
| `extensions/setting` | 6.60 µs |
| `templates/render` | 5.77 µs |
| `templates/by-hand` | 1.95 µs |
| `themes/route` | 1.42 µs |
| `themes/listing` | 93.96 µs |
| `themes/answer` | 12.01 µs |
| `proposals/none` | 139.51 ns |
| `proposals/apply` | 108.61 µs |
| `proposals/snippet` | 122.10 µs |
| `search/words` | 44.32 µs |
| `search/rebuild-index` | 299.78 ms |

### Feeds (T044, T065, T079)

The site has 10,000 posts of 10 KB, and 50 readers ask at the same time. The limit is 50 ms for 95 % of the feeds and of the pages beside them; none was refused.

| Feeds | 95 % of the feeds | 95 % of the pages beside them |
|-------|-------------------|-------------------------------|
| Built-in, 10 entries | 4.12 ms | 2.33 ms |
| Of a theme | 6.96 ms | 3.51 ms |
| With additions of a plugin to each entry | 7.72 ms | 6.26 ms |

| Else | Figure |
|------|--------|
| The usual built-in feed: size, 95 % | 105,653 bytes, 4.05 to 4.25 ms |
| The largest feed, 100 entries: size, 50 readers at once | 1,052,505 bytes, about 32 ms |
| Pages beside readers of the largest feed | 2.4 to 3.2 ms |
| A feed of 1,000 items with parents: median, slowest | 7.4 ms, 9.6 ms |
| The same with 10,000 items (TD-59) | 72 ms, 80.7 ms |
| 10,000 random sites, with and without hidden items (SC-004) | 1.0 s, no difference |
| 10,000 random feeds of themes with proposals of plugins (SC-009) | 0.26 s |
| 1,000,000 of them, once | 623,377 good, 376,623 refused, 783,165 with additions; all that would be sent are valid |

### After (T085, SC-007)

Instructions on Linux (ARM), counted as CI does, against ef5f616; at most 5 % more is allowed. A server now keeps what templates are told of the whole site, the addresses of its feeds among it, instead of making it for each page; without that, `serving/answer` rose by 12.9 % and `serving/request` by 7.6 %.

| Benchmark | Change | Time on the development machine, before and after |
|-----------|--------|------|
| `serving/answer` | +4.5 %: the two links to feeds in each page | 6.88 µs, 7.22 µs (Linux) |
| `serving/request` | +2.9 % | 81.31 µs, 81.04 µs (Linux) |
| `resolution/not-found` | +3.4 % | 1.58 µs, 1.66 µs |
| `extensions/service-call` | +2.8 % | 41.04 µs, 42.95 µs |
| `themes/route` | +2.7 % | 1.42 µs, 1.45 µs |
| `themes/listing` | +1.8 % | 93.96 µs, 96.86 µs |
| `serving/feed`, new | 4,368,482 instructions | 186 µs |
| all others but `search/words` | within 1 % | |

`search/words` could not be counted there: it does 39.8 million instructions, and the program wants 40 million to be precise. Its time did not change (44.32 µs, 44.86 µs), and CI counts it on another processor.

With `feeds.enabled = false`, `serving/answer` takes 1.5 % less than before the feature, `serving/request` 0.3 % less, and `resolution/not-found` and `themes/listing` 0.1 % more. The timing tests of T001 all pass: 50 visitors of 10,000 posts get 95 % of their answers within 2.04 ms (2.21 ms before), a site of 1,000 posts starts in 73 ms and is idle with 34,576 KB, and a million visitors take 51,568 KB.

## What differs from the first contracts

The contracts under `contracts/` and `data-model.md` were corrected to what was built. What a reader of the approved plan may look for:

- `whisper-cli.md`: `whisper address resolve` writes `Atom feed of category …`, and the report of a theme has `not_accepted_in_feeds`. `test-file.md`: the names of the keys as they are.
- An RSS `guid` must say `isPermaLink="false"`, and addresses are checked in five attributes of every element, whatever its name.
- `found.description` of a feed is HTML, as readers take it for that.
- A theme with a template of XML and no route for feeds is refused, and the reverse, so that no feed is forgotten.
- A build cannot see that a plugin adds to feeds, so it does not ask for host interface 0.3.8 by itself; an older host refuses the additions.
- The condition of an addition names a type as `item:episodes`.
- The answer 503 when all places are taken has tests of the adapter and of the application, and none with a whole server, as it would depend on timing.

## Quickstart (T086)

Steps 1 to 5 are tests, and ran on the development machine with those of T084 and T087. Steps 6 to 8 need programs and people outside the tests. **None of them was done; they are left to the owner of the project:**

- [ ] Step 6 (SC-005, SC-006): three feed readers find the feed from the address of the front page, show links and images, and show no entry twice after a title, a slug, a date, a term, and `permalinks.posts` changed. What tests cover of it: pages name their feeds, every address in a feed is whole, and identities stay the same after each of these changes.
- [ ] Step 7 (SC-011): the checker of a podcast directory accepts the feed of the podcast example, which needs an address on the internet. What tests cover: the example is built and tested as the guide has it, and its feed keeps to the rules of `FeedMarkup`.
- [ ] Step 8 (SC-008): somebody who did not write the guide links the feed of a category in a theme, with the guide alone.

## Time of the tests (2026-12-25)

After the feature was done, its share of the time of CI was measured, and three things were made faster.
The tests and their bounds are the same; one load is smaller, which the project owner approved.

- Reading a file from a commit read the list of its whole directory each time, so a rebuild with 10,000
  posts in one directory took time that grew with the square of their number. The Git adapter now keeps
  the directory it read last (`LastDirectory` in `crates/adapter-git/src/tree.rs`).
- `tantivy` writes words that are given one by one as JSON, and reads them again, for each document. The
  index adapter now gives them as plain lines to a tokenizer of its own
  (`crates/adapter-index/src/given.rs`). What the index holds and finds is the same.
- The random modules of `testkit` have functions of at most 100 instructions, not 300, and the
  configuration of their generator is made once. On Linux, 160 of the 180 microseconds that a module took
  were spent in `wasm-smith`, which makes it, and 18 in the sandbox that is tested. Of 40,000 modules,
  as many use up their work as before, and all end in the same 14 ways.

The first CI runs of the pull request showed what a busy or slow machine does. Without a change of any limit:

| What was over its limit | Cause | Change |
| ----------------------- | ----- | ------ |
| Rebuild with custom fields: 1.26 and 1.41 times one without, at most 1.25 | Each queryable value was written three times, with the item's path; each file of a Git pack was unpacked through its whole chain | Sorts read the tags of values (AD-055, index version 12); objects of a pack read last are kept: 1.12 times on Linux |
| Feeds that a plugin adds to: 95 % within 52 and 74 ms, at most 50 | Each feed was parsed as XML three times, with all its posts | It is parsed once, without the texts that WhisperCMS gave, and then only what was added is checked (research R11 and R12): 23.5 ms became 11.5 on 4 cores of one machine |
| Benchmarks `themes/route` and `serving/answer`: 7 % and 6 % more, at most 5 | Segments of addresses were copied to compare them; feed links in every page | Compared in place, and cheaper excerpts and escaping |
