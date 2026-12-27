# Progress: 037. Media references and media providers

Branch: `037-media-references`

- [x] specify — 2026-12-26
- [x] clarify — 2026-12-26: 3 questions answered (site-chosen names written `library:name/…`, delivery by the service, no storing); built-in `media/` and required alt text confirmed
- [x] spec approved by the user — 2026-12-26
- [x] plan — 2026-12-26: one new dependency, five spec changes
- [x] plan approved by the user — 2026-12-26: with `imagesize` (one owner) and the five spec changes
- [x] tasks — 2026-12-26: 74 tasks
- [x] analyze — 2026-12-26: 2 HIGH fixed (fields without a citation, test files that do not exist), 5 smaller; checked again, no CRITICAL or HIGH left
- [x] implement — 2026-12-26: 74 tasks; the default theme signed by the user; steps 8 and 9 of the quickstart, which need people, are not done (below)
- [x] gates verified — 2026-12-26: on macOS, from a clean coverage state: fmt, clippy, source-rules, allowlist, dependency-graph, toolchain, deny, audit, tests, doctests, coverage, miri, mobile, accessibility; and the timing tests of the feature by name in a release build. The required CI checks run every merge gate on every platform before merge

## Figures before the code (T001)

On `4f7660db`, release build, on the machine of the implementation. The benchmarks count instructions of both versions together at T034.

| What | Figure |
| ---- | ------ |
| `whisper validate`, 10,000 posts with five pictures each and 50,000 files in `media/` | 0.51, 0.48, 0.50 s |
| `whisper rebuild-index`, the same site | 2.67, 2.63 s; at most 156 MB |
| Rebuild of 10,000 posts with links | 15.57 s; one rendered in 1.16 ms, 95 % within 1.24 ms |
| Built-in pages | 95 % within 2.12 ms |
| A million visitors | 3.26 s; 44,176 to 50,288 KB |
| Server of 1,000 posts | started in 55.0 ms; idle with 48,704 KB of 51,200 KB allowed |

## Figures after it (T034, T070, T071, T073)

The same machine, release build. The limit is what the test demands.

| What | Before | Now | Limit |
| ---- | ------ | --- | ----- |
| `whisper validate`, 10,000 posts and 50,000 files in `media/` | 0.54 s | 0.56 s | |
| The same without files to look for, and with them (SC-003), in memory | 497 to 503 ms | 531 to 537 ms, 6 to 7 % more | 10 % more |
| `whisper rebuild-index`, the same site | 2.7 s; 151 MB | 6.0 s; 169 MB | |
| Rebuild of 10,000 posts with links | 15.6 s | 15.8 s | |
| One of these posts rendered; 95 % within | 1.16 ms; 1.24 ms | 1.23 ms; 1.32 ms | |
| Built-in pages, 95 % within | 2.12 ms | 1.99 ms | 50 ms |
| Pages with 20 media of a service that is away, 95 % within (SC-004) | – | 2.25 ms; index in 9.3 s | 50 ms |
| A million visitors | 3.26 s; 44,176 to 50,288 KB | 3.57 s; 45,104 to 51,648 KB | |
| Server of 1,000 posts (SC-008) | 55.0 ms; idle with 48,704 KB | 56.3 ms; idle with 44,768 KB | 1 s; 51,200 KB |
| A million random references (SC-007) | – | 0.4 s, none leads elsewhere | |

The rebuild now reads the beginning of each picture for its width and height, about 0.06 ms each, here with every picture in
another folder than the one before. It first took 15 s, because each picture made the reader forget the folder of the posts;
that is fixed, with a test in `crates/adapter-git/tests/it/read.rs`.

SC-003 failed once in six runs, with 12.7 %, while other tests ran on the machine at the same time.

Four folders of `media/` are listed at a time since: on Linux with four processors SC-003 is 3.2 to 4.1 % more, and was 4.9 to
6.5 % with one at a time.

Benchmarks, instructions on Linux on ARM with the base in the same container: `resolution/item` +1.9 %, `rendering/stored-post`
+1.8 %, `serving/answer` +1.5 %, `serving/request` +1.0 %, `themes/listing` and `ingestion/check-content` +0.9 %,
`ingestion/rebuild-index` -0.1 %. Measured before the last changes, which made most of these quicker: `resolution/redirect`
+1.3 %, the others at most +0.5 %. The limit is +5 %. `rendering/pictures` is new: 8,341,068 instructions, 0.35 ms.

SC-006: 356 views checked in Chromium. The pictures' addresses there were `data:` ones at first, of which a browser takes the
widest on every screen, so the check passed or failed by chance. With other addresses it passed 20 times in 20.

## By hand (T068)

On 2026-12-26 the user was asked who can do steps 8 and 9 of the quickstart, and named nobody. Neither is done:

- Step 8 (SC-009): no developer has yet written a provider by the guide alone with the time taken. The implementer followed the guide
  with the starter project: it was built, tested, signed, installed, and used by a new site, unchanged. That does not show SC-009.
- Step 9: nobody has looked at photos from a telephone on a telephone and on a large screen. Pictures that are stored on their side
  are covered by tests, and one was seen upright in Chromium.
