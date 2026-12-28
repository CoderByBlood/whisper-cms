# Research: Site Search

Measured on the development machine (Apple silicon) on 2026-12-24, in release builds of prototypes outside the repository: 10,000 posts of 10 KB (11.7 million words, 42,635 different ones, distributed as in natural text). `redb` is the present index with its 4 MiB cache. For the comparison of R1, `tantivy` 0.27 implements the real ports `IndexStore`, `IndexRebuild`, and `ContentIndex`.

## R1. The engine

**Decision** (the user, 2026-12-24): `tantivy` 0.27 replaces `redb` as the engine of the content index, for lookups and lists as well as for search. There is one index, one rebuild, and one commit. Scores are our own, in whole numbers, by pure code in `domain`.

**Rationale**:
- `tantivy` is widely used and published by two maintainers, which `redb` is not (TD-23). Its lists of words, positions, and phrases need not be written by us (Principle III.2).
- One commit means that a search and a page never see different states (FR-028).
- It passes our conformance suite `index_store` and the comparison of long archives with the model, and gives the same lists as `redb`.

| Median | `redb`, 10,000 items | `tantivy`, 10,000 | `redb`, 100,000 | `tantivy`, 100,000 |
| ------ | -------------------- | ----------------- | --------------- | ------------------ |
| Latest 20 | 13 µs | 8 µs | 15 µs | 7 µs |
| Latest, from the 4,000th | 1.2 ms | 0.6 ms | 1.3 ms | 0.3 ms |
| Archive with the terms below | 6 µs | 9 µs | 7 µs | 8 µs |
| Two terms together | 8 µs | 0.2 ms | 8 µs | 1.6 ms |
| Sorted by a field | 9 µs | 22 µs | 10 µs | 17 µs |
| A range of a field, sorted by it | 35 µs | 0.7 ms | 0.3 ms | 2.5 ms |
| An address | 0.6 µs | 0.9 µs | 0.6 µs | 0.9 µs |
| An item with its body | 5 µs | 14 µs | 4 µs | 7 µs |

| 10,000 posts of 10 KB | `redb`, no search | `tantivy`, search off | `tantivy`, with search |
| --------------------- | ----------------- | --------------------- | ---------------------- |
| Rebuild, without reading Git | 0.46 s | 0.42 s | 2.7 s |
| Size on disk | 272 MB | 67 MB | 105 MB |

Searches, compared in a smaller prototype of each: two ordinary words 0.06 ms with both; the ten most common words 0.3 ms with `redb` and 0.55 ms with `tantivy`; a phrase of the two most common words 3.2 and 2.6 ms.

**What is worse**: conditions on several terms or fields read every match, so they grow with the site; they stay far under the 10 ms of features 12 and 13. An item is read more slowly, because it is compressed. The program grows by about 5 MB, and the lock file by 41 crates.

**What an earlier version of this section got wrong**: it said that `tantivy` cannot leave hidden items out of its counts, and that it needs files beside the index. It accepts counts of our own, and it can be the index.

**Not measured yet**: the machine of the timing tests, memory of an idle server, Windows, and x86-64. R15 says how each is settled.

**Alternatives considered**: keeping `redb` and writing the tables of words ourselves: quick too, but about 500 more lines of what a maintained crate does, and the exception for its one maintainer stays. `redb` and `tantivy` side by side: two stores to rebuild and to keep equal. SQLite FTS5: an engine in C, with counts that include hidden items. Reading all text for each search: far over 50 ms.

## R2. Forms of words

**Decision**: `frostem`, pinned to one exact version, with only the 18 languages of FR-009, used in one private module of `domain`.

| Crate | Released | Rules | `unsafe` | Judgement |
| ----- | -------- | ----- | -------- | --------- |
| `frostem` 3.20261223.0 | 2026-12-23 | generated from the present Snowball rules | none | no dependencies; used by `tantivy` itself, as an option; one publisher |
| `snowball_stemmers_rs` 1.1.0 | 2026-11-16 | generated from Snowball | none | two more dependencies; one publisher; little used |
| `rust-stemmers` 1.2.0 | 2019-11-17 | of 2019 | not checked | widely used; no release for seven years |
| `waken_snowball` 0.1.0 | 2025-07-24 | Snowball | not checked | one release |

**None meets III.3**, which asks for more than one maintainer or an organisation. `frostem` comes closest: its code is generated from the rules of the Snowball project, which many people maintain (BSD-3-Clause, last change 2026-12-23). It needs the user's approval (plan, Complexity Tracking). If it were abandoned, the same code can be generated from Snowball with its own compiler.

A new version may change stems, and then an index and a search would disagree. So the version is exact, and a test compares a checksum over the pairs of SC-009 and says to raise `INDEX_SCHEMA_VERSION` when it differs.

**In `domain`, not behind a port**: it is a pure function without I/O, as Unicode normalization is, and the index and the search must use the same one. A port would allow two.

**Limits** (T049, accepted by the user on 2026-12-24): the published rules know no irregular forms (`child` and `children`), keep a French plural after `i`, `o`, or `u` apart (`photo` and `photos`), and sometimes a verb and its noun (`wandern` and `Wanderung`). There are no rules of our own beside them: SC-006 names such searches as misses, and the guide tells of them.

## R3. Accents and forms together

Accents make no difference (FR-003), but the rules need them: `songèrent` and `songera` have one stem, `songerent` has another. Removing accents first loses these shares of the pairs that the rules find, in Snowball's own word lists:

| French | Arabic | Spanish | Portuguese | Italian | Dutch | the others |
| ------ | ------ | ------- | ---------- | ------- | ----- | ---------- |
| 20 % | 13 % | 12 % | 8 % | 5 % | 0.2 % | 0.1 % or less |

(Arabic and others with very long lists: a sample. Tamil was not measured, as it has no such accents.)

**Decision**: A word is stored without accents. It is listed under two stems: that of the word as written, and that of the word without accents. A search looks under both stems of its word, and, corrected during implementation, under the stems that visible items give the same word as they write it (the field `written`). Without these, `songerent` would find `songèrent` but not `songera`, which `songèrent` finds, against FR-004. Nothing is lost for those who type accents.

**Alternatives considered**: removing accents first (the losses above); keeping them (visitors often leave them out).

## R4. What a word is

**Decision**:
1. Unicode NFKC, then lower case; Turkish has its own `I` and `ı`.
2. Soft hyphens and zero-width joiners are dropped. Letters, digits, and combining marks make words, and everything else separates them. A mark belongs to the letter before it; one of writing with spaces that has no such letter before it is left out, as it would count as a character of writing without spaces.
3. Accents go, except on the language's own letters: `æ ø å` Danish and Norwegian; `å ä ö` Swedish and Finnish; `ä ö ü ß` German; `ñ` Spanish; `á é í ó ö ő ú ü ű` Hungarian; `ă â î ș ț` Romanian; `ç ğ ı ö ş ü` Turkish; `й` Russian. Romanian letters with a cedilla count as those with a comma.
4. In writing without spaces (Han, Hiragana, Katakana, Thai, Lao, Khmer, Burmese), each two characters that follow each other are a word, and so is the last one alone. A search for several characters is a phrase of such pairs; for one character, all pairs that begin with it.

**Rationale**: Pairs are the usual way without a dictionary. Single characters would make a long search costly, as some are in every sentence. Marks have to be part of words: without them Tamil falls apart.

**Alternatives considered**: `unicode-segmentation` keeps `node.js` as one word, so that `node` would not find it. `icu_segmenter` has dictionaries of several megabytes, and the forms of its words would depend on their version.

**Limit**: `C++` and `C#` are both `c`.

## R5. Very common words

**Decision**: Text files in `domain`, compared without accents. 13 are the lists of the Snowball project (BSD-3-Clause; `github.com/snowballstem/snowball-stopwords`, commit `784a0c1b536eb449ca5e8cb081babce1349d7abf`): Danish, Dutch, English, Finnish, French, German, Hungarian, Italian, Norwegian, Portuguese, Russian, Spanish, Swedish. For Arabic, Greek, Romanian, Tamil, and Turkish, for which that repository has none, we write short ones: articles, conjunctions, prepositions, pronouns.

A common word is left out of the search. It counts in quotes, or when there are no others.

**Alternatives considered**: the crate `stop-words`: one main maintainer, and the origin and licence of its lists for those four languages are not clear. Words that most items have: `boat` would be ignored on a site about boats.

## R6. The text of a body

**Decision** (changed during implementation): the words come from the final HTML that the rebuild stores (R17): `RenderedContent::text()` gives what its elements say, descriptions of images included. So what is found is what visitors read, by construction, and neither the port `ContentMarkup` nor its report changes. The first plan, a text from `ContentMarkup::inspect`, was made before the HTML was stored; it would have been a second reading of Markdown to keep equal to the first.

Titles, excerpt, each term name, body, and each field are apart, so that a phrase never runs from one into the next.

## R7. What is stored

**Decision**: [data-model.md](data-model.md), *Fields of the index*.
- **Records** are found by their key: items, terms, addresses, redirects, and the build record, in the encoding of `application::index`, as before.
- **Lists** are keys in `tantivy`'s sorted dictionary: the list, the place in its order, and the item. A page of a list is read from there, from its first key to its last, as `redb`'s tables were. The first version of the prototype filtered and sorted every match instead: 0.3 ms for the latest 20 of 10,000 items, and 3 ms of 100,000.
- **Sorting by a field** has a list upwards and one downwards. Reading one list backwards is slow in `tantivy`: 0.9 ms instead of 0.02 ms.
  *Since 2026-12-25 (index version 12) a sort reads the tags of the values instead, and there are no such
  lists: they cost most of what custom fields add to a rebuild (AD-055).*
- **HTML** is a record of its own, so that lists and lookups of an item do not read it (R17).
- **Words** are given to `tantivy` ready-made, so only `domain` decides what a word is. Title, summary, and text are fields of their own.

A key of more than 65,530 bytes is dropped by `tantivy` without an error. So every limit of a key is checked against that: a test stores the longest path and the longest queryable text that the domain allows, and finds them. If one does not fit, the rebuild fails with an error and never drops it.

When search is off, the fields of words are empty and nothing is collected (SC-005).

## R8. Order

**Decision**: The published formula BM25, in whole numbers, over the items that are visible now:
- A word counts 8 in the title, 4 in the excerpt or a term name, 1 in text and fields. Another form counts half.
- Many repetitions add less and less, compared with the length of the item against the average of visible ones.
- A word in few visible items counts more. The logarithm is taken in whole numbers.
- Equal scores: the newer item, then the address, then folder and path. Items without a date come after those with one, and items without an address before those with one.
- A word has up to two stems (R3). How often an item has another form is the larger number of the two, so that no occurrence counts twice.

The length of an item is stored exactly; `tantivy` keeps only a rough one. 2,000 searches gave the same bytes on macOS and on Linux, both on ARM, for three orders of adding the items.

These weights are the start. The collection of SC-006 may show better ones; then the weights change, never the collection or its targets.

## R9. What is hidden

**Decision**: The first thing that a search does is to find which items are visible at its moment. Everything else counts only these: how many there are, how many have a word, the average length, results, and pages. `tantivy`'s own scores are never asked for, because its counts include every item. The test of SC-007 adds hidden items and expects equal bytes.

## R10. Cost, and many searches at once

**Decision**:
- 200 characters and 10 words limit a search. A word that repeats is read once. A phrase starts with its rarest word and stops when nothing is left.
- At most half of the processors, at least one and at most eight, search at the same time. Others wait up to one second. After that, the search page answers 503 with `Retry-After: 1`. At most 48 wait: with eight that run, 56 of the 64 threads that answer requests, so that places for pages remain.
- A theme's lookup by words waits at most 20 ms, then says `busy`: its handler has 100 ms for everything, and holds a place that readers need.

- Places are given in the order in which searches came. A freed place stays taken until the first who waits has it, so whoever comes at that moment does not overtake.
- What visitors see of a segment (which items, their lengths, and the keys of their order, date, and address) is kept from one search to the next, and read again when the next item appears. This is in memory, about 64 bytes for each item.

The last two points were added after the second run of CI, where SC-001 took 76.7 ms of its 50 ms. In a Linux container with four processors, 95 % of the searches of 50 visitors took 15 to 20 ms, about 11 ms once what is visible was kept, and 6.8 ms once nobody was overtaken. More places made it no faster.

Both numbers were changed during implementation. The plan had 16 that wait, and the timing test of SC-001, with 50 visitors at once, was refused some searches; the limit in the code was wrong, not the target.

**Rationale**: Ten visitors with costly searches would otherwise take ten processors, and pages would wait (SC-003).

**What this limit is not**: the cost still grows with the site. The spec's times are for 10,000 posts of 10 KB.

## R11. The address

**Decision**: `Target::Search`, resolved like a listing, at the segment `search.base` (`search`). It is a reserved base as the others are, so `Permalinks::clash`, reserved addresses, and the check of a theme's own routes cover it (FR-026).

- `Answers::find` gets the query too: only then does it know if page 3 of a search exists.
- `/search/` without words is a page with the box and no results: 200.
- `/?s=boats` leads to `/search/?q=boats`, not for good, as the owner may change the address. An empty `s` and other addresses are left alone.
- Every answer at the address has `X-Robots-Tag: noindex`, whatever the theme says.

## R12. Themes

**Decision**: a page kind `search`, `site.language` and `site.search` in every template and handler, and lookups with `words`. The host interface becomes 0.3.7; older themes work unchanged, and their handler for everything else gets the new kind.

A lookup with words may leave out `items`, and then asks for every kind. It takes one of `term`, `author`, `date`, or `fields` as before. `order` may be `date`; otherwise it is by match.

## R13. The site's language

**Decision**: `site.language`, checked with `icu_locale_core`, which is already in the lock file and maintained by the Unicode Consortium. Only codes of two or three letters are taken, so `english` is refused. `nb`, `nn`, and `no` have the rules of Norwegian. A language without rules, and a missing one, are a notice of `whisper validate`, not a problem.

**Alternatives considered**: guessing the language from the text: not certain, and a new post could change it.

## R14. Privacy

**Decision**: The type of a typed search has no `Display`, and its `Debug` shows only its length. Spans have the number of words and of results. A test searches for a marked word and looks for it in logs, traces, metrics, and errors.

**What stays**: the search is in the address (FR-017), so the visitor's browser and a proxy in front may keep it, and a plugin that may read requests gets it as every query.

## R15. Replacing `redb`

**Decision**: `adapter-index` is rewritten behind the same three ports. The records, the conformance suite, and the rules of visibility stay. The work comes first, before any search: only when all present tests, timing tests, and benchmarks pass on the new engine does the search begin.

| Concern | Rule | Tried in the prototype |
| ------- | ---- | ---------------------- |
| Atomic replacement | One commit: all items deleted, all added, then the build record. An unfinished rebuild leaves the index as it was | A rebuilding process killed 60 times: the index was whole each time |
| Merging | `tantivy`'s own merges are switched off. After the commit we merge once, then remove old files. Lists also read an index of several segments, because a crash can come between commit and merge | With its own merges on, a rebuild of 100,000 items failed when both merged the same segments. Off: six rebuilds in a row, one segment, 10 files |
| Readers | A reader keeps its state until it is dropped. It never reloads by itself | 66,000 reads during 40 rebuilds, none wrong; a reader held through 100 rebuilds of another process stayed whole |
| Several processes | Any process may read at any time. Only one rebuilds; a second gets `InUse` from the lock of `tantivy`, which ends with its process | 4,356 openings during another process's rebuilds, none bad; every second rebuild refused |
| Damage | All checksums are checked at each opening (7 ms for 105 MB). A mismatch is `Damaged`, and the next rebuild removes the damaged index under the lock | 1,200 damaged files: without the check 14 panics and 14 wrong answers, with it none. `redb` as we use it today: 10 panics, and wrong items in 578 |
| Memory | One writer thread with a fixed budget. A server that only reads holds no writer | See the tests below |
| `dyn` | The adapter reads lists of matches with concrete types, so our code names no trait object there. One signature of `tantivy` needs one: the folder that tries again on Windows | The prototype did use `Box<dyn Query>` for conditions |

**The order of the steps when an index is opened**: read the list of files, check the checksums, read the build record and its schema version. A folder without an index is `Missing`. A leftover `content.redb` of a development build is not read and there is no code for it, as there is no release from before; the changelog says that it can be deleted.

**What only CI can settle**, each with a test that is required on every platform:
- *Windows*: files that are in use cannot be deleted there. By its source, `tantivy` keeps a list and deletes them later. On macOS, with old files made undeletable, replacing worked, and the files went once they could. A test replaces the index 20 times under readers, then once without, and counts the files.
- *x86-64*: a test compares a checksum over the results and scores of 2,000 searches.
- *Memory*: the present timing test of an idle server (50 MB). Parts of the index that were read count as memory of the process, as they are mapped.
- *Windows, readers beside a rebuild* (corrected during implementation): `tantivy` replaces `.managed.json` for every new file, and `meta.json` at a commit, with a call that Windows denies while any process has the old file open. The first run of CI there met it: a reader made a rebuild in another process fail. `IndexFolder` wraps the folder of `tantivy` and tries again for some seconds, both to replace and to read such a file. Nothing else changes, and elsewhere there is one try.
- *`.managed.json` is not written* (changed with CI's speed, 2026-12-25): `tantivy` writes this list of its files again, and waits until the disk has it, for every new file, which was half of what a small rebuild waited for. `IndexFolder` gives it the files of segments that are in the folder instead, so the list cannot differ from what is there. `meta.json` is still written atomically and durably, and it alone says what the index is.
- *The disk is waited for once* (changed with CI's speed, 2026-12-27): `tantivy` waits for the disk after each file of a segment, one after the other. No file counts before `meta.json` names it, and `tantivy` calls `sync_directory` directly before it replaces that, so `IndexFolder` waits there for all files written since, up to eight side by side. The guarantee is the same: what `meta.json` names is on the disk. At most 48 files are left for later, as each stays open, and a file that could not be put on the disk fails every later commit of that writer.
- *Speed*: the present timing tests of the index, and the benchmarks.

If a benchmark or a timing test fails, the code changes, not the limit. If that is not enough, the numbers go to the user before anything else is changed.

**Alternatives considered**: building in a second folder and renaming it: fails on Windows while the index is open, as feature 10 found. `tantivy`'s automatic reload: a server would change its state in the middle of its commit.

## R16. Earlier features and decisions

**Decision**: What describes the present system changes in place; what records how a feature was built stays. That is how the change to UTC dates was done (feature 29).

- **Changed**: arc42, guides, standards, and of earlier features the spec, data model, contracts, quickstart, and the research decision that no longer holds, with the date and a pointer to AD-118. Each of these features gets a dated line in its `progress.md`.
- **Left**: `plan.md` and `tasks.md` of finished features, and finished lines of their `progress.md`. They say truthfully what was approved and built then.

The list is in the plan, *Updates to earlier features*. A test keeps it complete: outside of `plan.md`, `tasks.md`, `progress.md`, and `research.md` under `specs/`, this feature's folder, the changelog, the decisions that tell the history (AD-051, AD-118), and the list of crates that the core must not use, no file that Git tracks names `redb`, but for the test itself.

## R17. The HTML of items is stored in the index

**Decision** (the user, 2026-12-24): a rebuild turns each item's Markdown into HTML once and stores it, so that a request reads it. This replaces the reason in AD-066 for keeping HTML only in memory.

**The problem to solve**: the HTML depends on the moment. A link to a scheduled item is shown as plain text until that item appears. Writing to the index at that moment is what AD-066 rejected, and rightly.

**How**: the stored HTML is the *final* one, with the links to all items that are visible at some moment. Beside it is the moment from which it is right: the latest at which one of the linked items appears, or none. Links to drafts, private items, and what does not exist are never links, so they need no moment.
- Whether visitors see the item itself is asked first, as today. Stored HTML never answers for a hidden item.
- From that moment on, the stored HTML is the answer.
- Before it, and for `--at` with an earlier moment, the Markdown is rendered as today. So the Markdown stays in the index.
- The final HTML does not depend on when the index is built, so equal commits still give equal indexes.
- Every address and moment of visibility is known before the first item is written, so no second pass is needed.

**When stored HTML is no longer right**: with another commit, another path of the base address, or other permitted HTML in the settings, the index is built again; the last is new in the build record. When our own rendering changes, for example with a new version of `comrak`, `INDEX_SCHEMA_VERSION` has to be raised: a test compares a checksum over the HTML of the published examples and says so.

| 10,000 posts of 10 KB | Without HTML | With HTML |
| --------------------- | ------------ | --------- |
| Rebuild, without reading Git, with search | 2.9 s | 5.3 s |
| Rebuild, without reading Git, search off | 0.4 s | 2.7 s |
| Size on disk, with search | 109 MB | 164 MB |

Making the HTML of one such post takes 0.25 to 0.36 ms; reading it takes 0.014 ms. The HTML is 114 MB before compression (LZ4, an option of `tantivy`). These numbers have a prototype's bodies, which are richer than those of R1.

**The memory cache stays**: `RenderedItems` still saves reading and unpacking, holds what is rendered before its moment, and counts listings. Its limit stays at 4 MiB. Whether it is still worth its code is a question for measurements after this feature.

**Safety**: today the sanitizer runs after the index is read. From now on it runs before the HTML is written, and what is read is shown. So whoever can write to `index/` could put a script into pages. They could already replace content there. Today the folder is made with the usual rights, so on macOS and Linux other users can read it. A rebuild will make it for its owner alone (0700), as the folder of secrets is; on Windows it has the rights of the site directory. The content security policy still applies. This is R-38. The reader gives stored HTML only as `RenderedContent`, the type for HTML that the sanitizer has seen, and only from an index whose checksums and version are right.

**Alternatives considered**: storing HTML with a mark in the place of each link to a scheduled item, filled in at each request: no fallback, but a second way to write HTML after the sanitizer. Rendering at the build's own moment: two builds of one commit would differ. A larger memory cache: 50 MB for an idle server do not allow it, and a restart loses it.
