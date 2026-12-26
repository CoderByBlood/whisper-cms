# Progress: 036. Content components

Branch: `036-content-components`

- [x] specify — 2026-12-26: spec written and checked
- [x] clarify — 2026-12-26: 2 questions answered
- [x] spec approved by the user — 2026-12-26
- [x] plan — 2026-12-26: plan, research, data model, contracts, and quickstart written; 5 spec changes proposed
- [x] plan approved by the user — 2026-12-26, with its 5 spec changes
- [x] tasks — 2026-12-26: 63 tasks, tests before implementation
- [x] analyze — 2026-12-26: no CRITICAL finding; 1 HIGH (citations of fields) and 5 MEDIUM findings fixed, and checked again
- [x] implement — 2026-12-26: all 63 tasks
- [x] gates verified — 2026-12-26: on macOS, from a clean coverage state: fmt, clippy, source-rules, allowlist, dependency-graph, toolchain, deny, audit, tests, doctests, coverage, miri, mobile, accessibility; and the timing tests of the feature by name in a release build. The required CI checks run every merge gate on every platform before merge

## Measurements

macOS on Apple silicon, release build, unless something else is said. The limit is what the test demands.

| What | Before (`6bc12d87`) | Now | Limit |
| ---- | ------------------- | --- | ----- |
| Built-in pages with 10,000 posts, 50 visitors, 95 % within | 2.0 ms | 2.0 ms | 50 ms |
| The same beside one visitor who asks too much | 2.2 ms | 2.0 ms | 50 ms |
| Start with 1,000 posts | 55.2 ms | 54.8 ms | 1 s |
| Memory when idle with 1,000 posts | 48,592 KB | 48,560 KB | 51,200 KB |
| Rebuild of the index with 10,000 posts of 10 kB with links | 15.6 s | 17.0 s | |
| One of these posts rendered at a moment | 1.18 ms | 1.58 ms | |
| Built-in pages with five components each, 10,000 posts, 50 visitors, 95 % within | – | 3.7 ms | 50 ms |
| The same through a theme with a form for each | – | 2.3 ms | 50 ms |
| Start with a new index of these 10,000 posts | – | 5.5 s | |
| A million random bodies | – | 18.1 s | |

The base of the benchmarks is measured together with the change, in the same container (T022): Linux on ARM,
instructions. Most: `themes/answer` +1.5 %, `serving/menus` +1.3 %, `serving/reuse` +0.8 %, `proposals/none` +0.8 %. The limit is +5 %.
Not compared there: `search/words`, which does about 1 % less than before and so, on ARM, just less (39.8 million instructions) than the
40 million that a measurement needs. On the processors of CI, `main` does 43.3 million.

## Other tools (SC-002, T059)

On 2026-12-26 the post of `docs/guide/components.md` was given to two tools, with one component in a sentence and one pattern added:

| Tool | Words inside components | What else is shown |
| ---- | ----------------------- | ------------------ |
| Pandoc, its own Markdown and GitHub's | all, as formatted text and links | nothing; the tags stay in the HTML, and browsers ignore unknown ones |
| GitHub (its public interface for Markdown) | all, as formatted text and links | nothing; the tags are taken away |

## Tried by hand (T057)

On 2026-12-26, with `whisper init`, `whisper extension new`, `whisper component list`, `whisper validate`, and `whisper serve` on a new site, by
the guide: the plugin with `facts` built, passed its 5 tests, was signed with a key made for this, and installed. The post of the guide with
the pattern showed everything. A copy with `<acme-hello-notise>` and `time="soon"` was reported at both places, with "did you mean", and
visitors still read all of its words.

## Not done (T060)

Two steps need people. The user is asked for both when the feature is finished, and nobody is named yet:

- SC-001, step 8 of `quickstart.md`: somebody who has never used a component puts one with three values into a post by the guide alone.
- SC-002, the third tool of step 7: a look at the post in an editor with a preview of Markdown.
