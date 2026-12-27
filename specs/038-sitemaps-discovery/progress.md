# Progress: 038. Sitemaps, robots.txt, and discovery metadata

Branch: `038-sitemaps-discovery`

- [x] specify — 2026-12-26: spec written; reworked the same day after the user widened the scope
- [x] clarify — 2026-12-26: 3 questions answered: one public environment, extensions add and leave out, no setting for single items; then 2 changes by the user: plugins read content and filter the sitemap by code, and the sitemap is written only on a change and stored in the index
- [x] spec approved by the user — 2026-12-26: the reworked version
- [x] plan — 2026-12-26: a second plan, as the first one's design no longer fitted the wider scope; six spec changes proposed
- [x] plan approved by the user — 2026-12-27: with its six spec changes
- [x] tasks — 2026-12-27: 99 tasks
- [x] analyze — 2026-12-27: one HIGH finding fixed (themes had no events, so could not filter), and eight smaller ones; none CRITICAL or HIGH is left
- [x] implement — 2026-12-27: all 99 tasks; the two checks that need a person were not done, as the user decided (T092, below)
- [x] gates verified — 2026-12-27: allowlist, audit, clippy, coverage, deny, dependency-graph, doctests, fmt, miri, mobile, source-rules, tests, toolchain, and accessibility passed on macOS, and the feature's timing tests; benchmarks passed on Linux. The required CI checks run every merge gate on every platform before merge

## Figures before the code (T001)

On `b9c7b891`, release build, on the machine of the implementation. All 16 timing tests passed. The benchmarks count instructions of both versions together near the end.

| What | Figure |
| ---- | ------ |
| Rebuild of 10,000 posts with links | 16.15 s; one rendered in 1.23 ms, 95 % within 1.28 ms |
| Built-in pages | 95 % within 2.10 ms |
| Pages without plugins, and with 20 that propose | 95 % within 57 µs and 150 µs |
| Pages without endpoints, and with one | 95 % within 53 µs and 52 µs |
| A million visitors | 3.26 s; 44,992 to 50,752 KB |
| Server of 1,000 posts | started in 52.5 ms; idle with 49,040 KB of 51,200 KB allowed |

## Figures of the sitemap (T017)

Same machine, release build.

| What | Figure |
| ---- | ------ |
| 50 crawlers of the sitemap of 10,000 posts | 95 % within 2.9 ms, of 50 ms allowed (macOS) |
| The same on Linux, 4 processors | 95 % within 5.2 to 7.0 ms |
| Memory that 50 crawlers add after 50 visitors of pages, who add 14 to 17 MB on Linux | 5.1 to 7.4 MB on Linux, 2.9 MB on macOS, of 10 MB allowed. With files stored and sent whole: 57 to 65 MB. Until 2026-12-27 the test counted both together, of 16 MB allowed, and failed on Linux with 15 to 20 MB; the user approved the change |
| The allocator `mimalloc` 3.7.3, tried on Linux and not adopted | 80 to 87 MB idle instead of 45 to 48; the sitemap adds 36 to 56 MB; no faster |
| Pages of others meanwhile | 95 % within 2.5 ms, of 50 ms allowed |
| Sitemap of 100,000 items | 55 files, written in 1.4 s |
| Server of 1,000 posts that wrote its sitemap, Linux | idle with 46,132 KB, and 48,636 KB with HTTPS, of 51,200 KB allowed |
| The same on macOS | 60,656 KB and 63,120 KB: over the limit. macOS keeps 9 MB that a writing gave back, as it does after a rebuild of the index (71 MB, also on the base). With a sitemap that was there before: 49,600 KB |

## Figures of filters and of content for plugins (T053)

Release build. macOS is the machine of the implementation; Linux is a container with 4 processors on it, which the test's visitors share.

| What | macOS | Linux |
| ---- | ----- | ----- |
| Sitemap of 10,000 posts with a filter that reads each | ready 2.1 to 4.1 s after the start, of a minute allowed | 1.4 to 1.9 s |
| Pages of 50 visitors meanwhile | 95 % within 2.3 ms, of 50 ms allowed | 5.2 ms |
| Pages whose plugin reads their text in three phases, 50 visitors | 95 % within 3.1 ms | 8.2 to 9.6 ms, measured with the rule below |

An earlier figure for the last row, 3.97 ms, was wrong: the plugin was in quarantine for most of that measurement. The tests now check that it never is.

**Decided by the user, 2026-12-27**: on Linux with 4 processors, 4 to 10 of the 30,000 calls ran out of their 17 ms by the clock, as the computer paused their threads; they had done 1 to 9 % of the work that they may do. Plugins are now judged by processor time, delays by the clock are warnings, and after 1 s by the clock a call ends without blame (AD-158; features 21, 22, and 81 changed). A first proposal, not to count such calls, was withdrawn: visitors would still have missed what they add.

## Figures of the finished feature (T063, T095, T096)

Release build, 2026-12-27, with everything of the feature. Compared with T001, no target is missed.

| What | macOS | Linux, 4 processors |
| ---- | ----- | ------------------- |
| 50 crawlers of the sitemap of 10,000 posts | 95 % within 5.0 ms | 6.3 ms |
| Sitemap of 10,000 posts with a filter that reads each | ready 3.3 s after the start | 2.2 s |
| Pages of 50 visitors meanwhile, slowest round | 95 % within 4.9 ms | 6.2 ms |
| Pages whose plugin reads their text in three phases | 95 % within 7.6 ms | 8.5 ms |
| Random sites: 10,000 sitemaps, and 2 times 1,000 sites with hidden items | 1.5 s, 0.4 s, 0.2 s | not run |
| Idle server of 1,000 posts that has a sitemap, with HTTP and HTTPS | see T017 | 47,068 to 47,336 KB and 49,768 to 49,948 KB of 51,200 KB in three starts each, no processor time in 5 s |

## Benchmarks against `b9c7b891` (T098)

Linux, instructions, 2026-12-27. Every benchmark is within its limit of +5 %, and none needs an explanation.

| Benchmark | At first | Finished |
| --------- | -------- | -------- |
| `serving/answer` | +19.3 % | +3.4 % |
| `serving/request` | +17.1 % | +2.0 % |
| `themes/listing` | +10.8 % | +1.0 % |
| `resolution/redirect` | +8.4 % | -6.0 % |
| `resolution/item` | +5.7 % | -5.6 % |
| `serving/feed` | +5.1 % | -0.2 % |
| All others | -1.9 to +2.7 % | -4.2 to +2.7 % |

Each of the eight readers of the index's records kept 2 unpacked blocks, so records that are wanted together pushed each other out. They now keep 8, which costs about 1 MB; 4 leave `serving/answer` at +5.8 %. The reader for writing the sitemap keeps 1. The lines for a page's head are written without texts in between. `search/words` got faster, so its 40 rounds were 39.6 million instructions, and the tool wants 40 million. The user approved 50 rounds: 1,007,969 instructions became 965,375, -4.2 %.

## Time of the new tests (T097)

231 new tests need 280 s added up, and 25 s on this machine, without other load. The longest are the examples of the guide, which build packages, with 11 to 14 s each. The longest part of CI on `b9c7b891` took 814 s, so none should get longer than 15 minutes; only CI can show it.

## Local checks (T091, T094, T099)

2026-12-27, macOS, from a clean coverage state, with the signed default theme: all 14 checks passed (accessibility, allowlist, audit, clippy, coverage of 100 %, deny, dependency-graph, doctests, fmt, miri, mobile, source-rules, tests, toolchain), and so did the 17 timing tests that the feature adds or touches.

## Found by CI on Linux and Windows (pull request #101)

2026-12-27. The idle server with HTTPS took 54,136 KB of 51,200 KB allowed on x86. On Linux in a container (ARM), 1,000 posts, four starts each:

| Build | Idle with HTTPS | Built in, with 3 processors |
| ----- | --------------- | --------------------------- |
| `b9c7b891`, before the feature | 45,792 to 45,956 KB | |
| The feature | 48,288 to 49,924 KB | |
| One merge thread instead of four | 49,300 to 49,788 KB | 290 s |
| Also each crate compiled as one unit, which is kept | 44,264 to 44,400 KB | 306 s |
| Instead `opt-level = 2`, not adopted | 47,560 to 48,864 KB | 284 s |

About 1.5 MB of what the feature added is code, and 2 MB is memory that threads keep. The limit is unchanged. Three tests were wrong on other computers: one expected `/` in a path on Windows, one wrote to a file that it had open, and in one a plugin ran out of time before it ran out of work.

The benchmark `extensions/check` now does a quarter less work on ARM (7,981,700 to 6,028,547 instructions a round), too little there in 6 rounds for the 40,000,000 that a measurement needs. The user approved 8 rounds on 2026-12-27; its limits are unchanged. CI, on x86, would have had enough in 6 (11,743,449 a round), which was not known then.

The second run found three more things. Five tests read the log of a server while it was still being collected; they wait for the line now. And `templates/by-hand`, the page written in Rust that templates are compared with, cost 5.7 % more on x86 with each crate compiled as one unit. It made three texts for each link and showed two; it makes two now. Its limit is unchanged, and the bound of four times on `templates/render` is stricter by that. On Windows, where tests have to kill a server and so lose its coverage, two places ran only in a server: the rest after a call that decides about the sitemap, now in `application` as `resting`, and the rules for crawlers of the loaded extensions. Both have contract tests that need no server.

## Not done: the checks by a person (T092)

Decided by the user, 2026-12-27. Both can be done later.

- SC-004, step 8 of the quickstart: no widely used checker has read `robots.txt` or a sitemap; most need a site that is reachable from the internet. Our tests check both formats.
- SC-008, step 9: nobody new to it has given a site an icon with the guide alone, so the three minutes are not measured, and no telephone's home screen was looked at. Our tests check the guide's examples.

## By hand (T090)

2026-12-27, macOS, on a new site by the guide: the sitemap and `robots.txt`; a scheduled post was listed when its moment came; a restart wrote nothing; the SEO plugin of the fixtures left out an unlisted page and added its rules to `robots.txt`; a filter that never ends was named in the log, and all that it had decided was left out; `staging` answered with `X-Robots-Tag` and without a sitemap.
