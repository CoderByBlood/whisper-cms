# Research: Repairs to Pages and Feeds

Every case was tried on 2026-12-30 with `whisper theme render` of this branch, and what it wrote was opened in the Chromium that the tests use (1782365) or read by `html5ever` 0.40, where that is said.

## R1. What gets through the guard today

**Named by the review, and confirmed (20 cases)**: names split by a comment, `set`, or `if`; a nested `super()`; `<!--<script></script>` in a script; `<script/>` in `<foreignObject>`, after `<p>` in `<svg>`, in the `<title>` of a drawing, and in `<mtext>`; addresses in two parts, with `:` or `&colon;`, or with a scheme of the template's own; a refresh; `hx-on:click`, `data-hx-on:click`, `hx-vals`, and `hx-get` with `javascript:`. Chromium ran the value in `<foreignObject>`, after `<p>`, and in `<mtext>`.

**Found while planning (6 cases)**, each let through today:

| Template | What a browser does |
| --- | --- |
| `<svg><foreignObject><div></svg></div></foreignObject><title><script>{{ y }}` | It ignores this `</svg>`, so the drawing goes on. Chromium ran the value. |
| the same with `<div/>`, which does not close a `<div>` of HTML | Chromium ran the value. |
| `<svg><foreignObject><![CDATA[><a href="]]>{{ x }}:alert(1)">` | CDATA does not exist there, so the value begins an address. Chromium made a `javascript:` link. |
| `<svg><script><a title="</script>">{{ y }}` | In a drawing, a script holds tags, so its end tag is in an attribute here. The value is in the script. |
| `<select><title><script>{{ y }}` and one like it with `<style>` | Browsers that follow the standard as it was until 2025 leave out `<title>` in a `<select>`, but not `<script>`. Chromium no longer does. |

**Found while implementing**, each let through before as well:

| Template | What a browser does |
| --- | --- |
| a child theme's block with a nested block of the layout, `<script>{% block b %}…` | The layout shows its block `b` in its own place, and the child's in another, which was checked for neither. |
| `<title><{{ x }}</title>` and `</titl{{ x }}` | The value ends the `<title>`, and what follows is read as tags. |
| `<frameset><title><frame src="{{ u }}">` | Browsers leave out `<title>` in a `<frameset>`, as in a `<select>`. |
| `<div title {% if x %}{% endif %}= "> {{ h }}">` | Cleaned HTML was shown inside an attribute. |
| `<a href="&{{ x }}">`, `<a href="javascript&{{ x }};alert(1)">` | The value completes a character reference, such as `&colon;`. |
| `{% for x in xs %}hidden{% endfor %}` in a tag | The name goes on in the next round. |

The rough random templates (R14) found a mistake of the new guard itself, now repaired and in the tables of tests: a character reference that a branch leaves open (`{{ x }}{% if y %}&#x3a{% endif %}`). After that, of 1,000,000 templates in a release build, 471,933 were accepted, and none was read otherwise. The guard before let 1,235 of 60,000 through.

They belong to FR-005 and FR-008. An attribute that is written `<div onclick {% if x %}="{{ y }}"{% endif %}>` is refused already.

## R2. Names (FR-001, FR-002)

**Decision**: Nothing is taken for the end of a name but what ends it for a browser. The walk of a template changes its state only at a tag that shows something or branches (`if`, `for`, `with`, `block`), not between two texts, between which only a comment or a `set` was. At a branch inside an attribute's name, the state becomes *a name ended here*: the next character must be a space, `/`, or `>`. Anything else is the problem `template-branches`, with the advice to write the whole name in each branch. After a name and a space, only `=` is such a problem.

**Rationale**: `<option value="a"{% if a %} selected{% endif %}>` and `<div {% if a %}hidden{% endif %} class="b">` stay as they are, as each name is whole. What depends on the branch is refused where it is written, also without a value in it, as another template may add one.

**Alternatives**: Merging the texts in the parser: positions of problems in the file would be lost. Trying every way through the branches: their number doubles with each `if`.

## R3. `super()` (FR-003)

**Decision**: `super()` is permitted where the state of the HTML is the one with which the layout's block of this name was checked, in every block, nested or not. A block that the layout does not have has no `super()`.

**Rationale**: The states of all blocks of all levels are kept already (`Analysis::blocks`), each level writing over the one before. So one comparison covers each level.

## R4. Scripts (FR-004)

**Decision**: The guard follows the three states of a script in the standard: plain, after `<!--`, and after a `<script` in that. In the last, `</script>` ends only that state. The first look at HTML in `adapter-markup` does the same (R8).

**Alternatives**: Refusing `<!--` in scripts: scripts of older sites have it, and nothing is wrong with it.

## R5. Drawings, formulas, and choices (FR-005, FR-008)

How a browser reads a tag, an attribute, or a comment does not depend on where it is. Only two things do: whether `<![CDATA[` exists, and whether the content of `<script>`, `<style>`, `<title>`, `<textarea>`, and their like is text or is read as tags.

**Decision**: Inside `<svg>`, `<math>`, `<select>`, and `<frameset>`, the guard accepts only what is the same in both readings:

- CDATA there, and one of these elements with `/>` or with a `<` in its content before its own end tag, make the rest of the template *uncertain*: every later value is refused, with the line of the cause and what to write instead.
- Without them, both readings agree, so it does not matter which one a browser takes.
- The part ends with its end tag only if a browser cannot ignore that tag: the guard keeps the names of the open elements, and if they are not closed in their order, or if one of HTML is closed with `/>`, the part goes on to the end of the template. That alone refuses nothing. A `<frameset>` always goes on to the end.
- A partial may be included in a `<select>` and after such a part if it is the same in both readings, which is checked for it once more.

**Rationale**: It is sound without a copy of the parser of a browser, whose rules for this fill many pages and changed in 2025. Icons, charts, and formulas as programs write them are accepted: elements in order, a `<title>` of text, a `<style>` of rules.

**Alternatives**: Following the standard exactly, with a stack of elements and all exceptions: much code in which each mistake is a gap, and wrong in older browsers. Using the tree builder of `html5ever` in the guard: it reads whole pages, not templates with branches. Refusing values in drawings: icons with a title from the site are common.

## R6. Addresses (FR-006, FR-010)

**Decision**: While an address is written, the guard knows one of four things:

| State | Meaning | What may follow |
| --- | --- | --- |
| *start* | nothing yet | a value is checked as a whole address |
| *open* | what is there could still become a scheme: a value, or letters and a value | a value, percent-encoded. A `:`, or a character reference other than `&amp;` that is a `:` or whose name the guard does not know, is a problem |
| *settled* | after `/`, `?`, `#`, or a permitted scheme of the template's own | a value, percent-encoded |
| *forbidden* | a scheme of the template's own that is not permitted | a value is refused |

Branches that meet take the least certain state; *forbidden* stays. A character reference that only one of them leaves open is a problem, as is a value right after one. The same holds for each address of `srcset` and `imagesrcset`.

**Rationale**: `href="/tags/{{ t }}/"`, `href="{{ url }}#comments"`, `href="{{ url }}&amp;page=2"`, `href="https://{{ host }}/"`, and `href="{{ n }}.html"` stay. `{{ x }}:{{ y }}` was never a good way to write an address.

**Alternatives**: Checking the finished attribute when the page is shown: exact, but costs time for every page and finds a mistake only when a visitor comes.

## R7. Refreshes and HTMX (FR-007, FR-009 to FR-011, FR-013)

**Decision**: For each `<meta>` the guard keeps whether it has an `http-equiv` that is or can be `refresh`, and whether `content` has a value; both together are a problem, in either order. The names of HTMX's attributes and what each holds, *code* or an *address*, are one function in `domain::html`, which knows them with and without `data-`. The guard asks it, and `AttributeName::parse` refuses those that hold code.

Per the documentation of HTMX 1 and 2, `hx-on…`, `hx-vars`, and filters in `hx-trigger` are run, and `hx-vals`, `hx-headers`, and `hx-request` are if they begin with `js:` or `javascript:`. The list was checked on 2026-12-30 against the published source of HTMX 1.9.12 and 2 and of the extensions for server events and web sockets. That added `hx-sse` and `hx-ws`: `connect:` in them is followed by an address that HTMX 1, and for `hx-ws` also the extension, opens. They are old forms of `sse-connect` and `ws-connect`, so a value in them is refused, with the advice to use those.

**Alternatives**: Permitting values in `hx-vals` as JSON: it needs an escaper of its own for JSON in an attribute; a hidden field or the address does the same. It can be added when somebody needs it.

## R8. The first look at HTML (FR-014 to FR-017)

`scan` finds tags with too many attributes before `html5ever` reads them, which takes time by the square of their number. Three things hide a tag from it. In each, `html5ever` then read the tag with 20,000 attributes:

| HTML before the tag | Why |
| --- | --- |
| `<!-- --!>` | it waits for `-->` |
| `</"<!-- >` | an end tag without a name is a comment until `>`; it takes the `<!--` in it for one |
| `<script><!--<script></script><!-- </script>` | it takes the first `</script>` for the end |

**Decision**: `scan` knows all four ends of a comment, reads `</` before anything but a letter as a comment until `>`, ends an element without markup only at `</`, its name, and a space, `/`, or `>`, and has the states of R4. It says whether a comment stays open, and then an insertion is refused. A property compares it with `html5ever`: for random HTML, the most attributes that `scan` finds are at least those that the tokenizer finds.

**Found while implementing**: `tags.rs` counts the places of tags beside the tokens of `html5ever`, and counted an end tag `</plaintext>` that the other list leaves out. Every later place was then one off. Both leave it out now, and a property compares them.

**Alternatives**: A limit in `html5ever` itself: it has none. Our own copy of a tokenizer: against principle III.

## R9. An index of another version (FR-018)

**Decision**: `IndexBuild` gets `program`, the version of the crate `application`, which all crates share. `same_build` compares it before all else, and `same_site` calls that, so an index of another version is neither used nor brought up to date, and commands say `the content index was built by WhisperCMS 0.1.0 …; run whisper rebuild-index`, as for another commit. The start says `built for this version` instead of `built` when that was the reason, also for another schema version. The schema version becomes 20.

**Rationale**: Every way to an index goes through one of the two: start, swap, following, and search through `same_site`, and the listings of terms and types through `same_build`.

**Consequence**: A version under development keeps its number, so the check that the HTML of the examples has not changed without a new schema version stays.

**Alternatives**: A digest of the program: it differs for each build and platform. Only when cleaning changed: somebody has to remember it.

## R10. Feeds of content with parents (FR-019)

Measured on 2026-12-29: 40 ms for 5,000 pages with parents, instead of 0.4 ms.

**Decision**: If one kind that is listed by date is wanted, `Visitors::entries` reads its items as today. Otherwise it reads the dates with `described`, which gives items without their text, chooses the newest, and reads only those whole.

The walk down the tree of a kind with parents read each item whole too, only to see whether it is visible (found by the test that counts, T041). It uses `described` now, which also spares the listings of pages.

**Rationale**: This also covers feeds of several kinds together, of which today `limit` texts are read for each kind. A list by date for content with parents would be another entry in the index for each, which makes building it slower (R12).

**Limit**: The short records are still read for all pages of the kind. SC-005 is measured with 10,000. If 50 ms are not kept, the ids and dates are kept with the served state after the first request.

**Measured on 2026-12-30** with 10,000 pages with parents and 50 readers, 95 % of the requests: 507 ms when the short records are read for each request, so the ids and dates are kept: 2.8 ms. They are in `ItemDates` (`visibility/entries.rs`), a part of `AboutSite`, which each new state of the content starts anew. All dates are kept, also of what is not seen yet, with the moment from which it is seen, so nothing has to be made anew when its time comes. They are read once for all types with parents and kept in a `OnceLock`, as what else is told of a site; the application has no locks (Principle XV), so the first requests at the same moment may each read them. At most as many feeds are made at once as there are costly places.

## R11. Feeds that a plugin adds to (FR-020, SC-006)

Here, 95 % are answered in 3.8 ms, once 7.6 ms. CI needed 51.5 and 58 ms in the two runs that failed. It does not log those that passed. 50 readers ask without a pause, so the time is the processor time of one feed, times 50, divided by the processors.

Where the time goes (samples of the server on macOS):

| Part | Share |
| --- | --- |
| Finding the entries and reading them | 27 %, of it reading items 17 % |
| Copying and allocating memory, in all parts | 20 % |
| What plugins add, of it checking the feed again 13 % | 15 % |
| The template, of it escaping 6 % | 10 % |
| Deciding what is permitted | 10 % |
| The plugin itself | 7.5 % |
| Fingerprint of the answer | 4 % |

**Decision**: The measures below are tried in this order. Each is kept only if it saves processor time in the timing test in a release build here, measured in turn with the state before, and what a feed says stays the same byte for byte:

1. Reading an item once, without copying its text on the way to the template.
2. Escaping in one pass into a text of the right size, copying whole pieces without a special character.
3. Checking again only what was added, in the context of its place, instead of the feed without its texts. The property that compares it with the check of the whole feed stays.
4. Texts that are put together get their size in advance.

**What came of it**: All four are kept. Processor time of one feed alone, and the time of one feed while 50 readers ask:

- (1) saved about 4 %: entries are found and described without their bodies (R10), and of an item only its stored HTML is read. Its terms are read once for each feed.
- (2) saved most. The compiler makes slow code of a pattern of several bytes (`matches!`), and quick code of one comparison after the other: 2.3 against 0.4 µs for a post of 10 KB. The same helped where the check of a feed looks for `&`, `>`, and carriage returns.
- (3) saved about 6 %: `FeedMarkup::check_rest` checks a feed after additions by the same rules, but does not look for the places of further additions, which nobody asks for by then. The suite and the random feeds compare its answer with that of `check` each time.
- (4) is too small to measure alone. It is one line and stays.

The queue for a place was looked at too: it is first come, first served already, so nothing is gained there.

## R12. Building the index with categories (FR-020, SC-006)

Here, categories, tags, and an audience add 9.3 % (2.43 s to 2.66 s). CI needed 20.2 % in the run that failed.

Where the added time goes (samples with and without, and the difference):

| Part | Share of the added time |
| --- | --- |
| Joining the parts of the index at the end: each post has an entry of its own in the list of each of its terms and those above them | about half |
| Writing the lookups of each post | about a quarter |
| The names of the terms of each post, for the search | about a fifth |

**Decision**: In this order, each kept only if it saves time:

1. The names of a term and of those above it are found once for each term, not for each post.
2. The keys of a term are made once for each term, and its entries without copies in between.
3. The entries of an archive hold only what they need for their order: the same order, shorter keys. This changes the index, whose schema version rises anyway.

Making only the common part quicker would make the ratio worse, so both are reported in seconds too.

**What came of it**: All three are kept. (1) and (2) together took the added time from about 0.24 to 0.21 s, which is 8.5 to 9.8 % and not the 7 % wanted, so (3) was done: the entries of dated kinds said from when an item is visible twice, at the front for the order and again behind the path. Now they say it once, which makes each 15 bytes shorter. That holds for every list in the order of a dated kind, so the common part is quicker too.

## R13. Seeing the times of CI (SC-006)

**Decision**: The profile `timing` of `cargo nextest` also shows what tests print that pass. Each of the two tests prints its times. `cargo xtask check` prints them too, under the slowest tests: it kept the output of a gate that passes to itself, so the first run of the pull request showed no times. Limits, amounts, readers, and rounds stay as they are.

**Rationale**: Without this, nobody knows the margin until a run fails. The five runs of SC-006 are those of the pull request; its timing part can be started again without the others.

## R14. Tests that find what we did not think of (SC-002)

**Decision**: A second sort of random templates is made of pieces that are dangerous together: parts of names, `if`, comments, `set`, quotes, `svg`, `foreignObject`, `script`, `title`, `select`, CDATA, and values. If the guard accepts one, the page with a marker as its values is read by the tree builder of `html5ever`, as a browser would, and each marker must be in text outside scripts and styles, or in an attribute that holds no code; an address must have a permitted scheme or none. 10,000 run with the ordinary tests, 100,000 more in the release build. The generator counts how many are accepted, so that a guard that refuses everything does not pass.

The cases of R1 are a table of tests besides. The tree reader of the tests of `adapter-markup` moves to `testkit`, so that both crates use it.

## R15. Measurements

All on the developer's Mac (macOS, release build), one test at a time with nothing else running, five times in turn.

**Before** (commit `638d9f2b`, 2026-12-30):

| What | Five runs |
| --- | --- |
| A feed that a plugin adds to, 95 % within | 3.92, 3.80, 3.91, 3.75, 4.04 ms |
| Categories, tags, and an audience add | 9.4, 10.5, 9.6, 9.7, 9.2 % (2.67 to 2.70 s, against 2.44 to 2.46 s) |
| Compiling a hundred templates | 0.99, 1.00, 0.99, 1.10, 1.00 ms |

**After US1 and US2** (2026-12-30), in turns with the commit before:

| What | Before | After |
| --- | --- | --- |
| Compiling a hundred templates | 1.01, 1.06, 1.02 ms | 1.11, 1.04, 1.05, 1.05, 1.05 ms: a thirtieth longer (SC-007: a tenth) |
| 100,000 rough templates (T015) | – | 0.24 s; 10,000 in a debug build 0.8 s |

The 89 pages of the default theme are the same, byte for byte.

**After US5 and US6** (2026-12-30), five times in turn with the commit before:

| What | Before | After |
| --- | --- | --- |
| A feed that a plugin adds to, 95 % within | 3.89, 3.90, 3.99, 3.88, 3.92 ms | 3.39, 3.32, 3.35, 3.23, 3.34 ms: 15 % less |
| Categories, tags, and an audience add | 11.0, 9.1, 9.8, 9.5, 9.3 % | 6.7, 7.3, 5.9, 6.4, 6.2 %: a third less |
| The same in seconds | 2.69 to 2.71 s, against 2.44 to 2.47 s | 2.51 to 2.53 s, against 2.35 to 2.37 s |
| A feed of 10,000 pages with parents | 507 ms | 2.7 ms |
| The tests of `complexity_timing`, `random_feeds_timing`, and `feeds_timing` together | 118.7 s | 125.5 s with those of `templates_timing` (1.7 s): the new and larger tests add less than 7 s to CI |

**The pages of before** (T056, SC-003): the 89 pages of the default theme are the same, byte for byte. Of the 133 templates of the default theme, the examples, and the guide, each gives the same rewritten template. Of the known cases of T008, 9 are still accepted, and Chromium runs none of their values (5 ran before); the others are refused with a message.

What this lets expect of CI, if the parts have the same shares there: the runs that failed needed 51.5 and 58 ms and 20.2 %, and would need about 44 and 49 ms and 13.5 %. Those were the slowest runs. What an ordinary run needs is not known yet (R13), so whether five in a row stay within 40 ms (SC-006) only the pull request shows.

**In CI** (SC-006), the first five runs of the pull request that showed their times, on 2026-12-30:

| Commit | A feed that a plugin adds to (goal 40 ms, limit 50 ms) | Categories and tags add (goal 16 %, limit 20 %) |
| --- | --- | --- |
| `7e7fec2b` | 35.3 ms | 11.7 % |
| `01e5257b` | 33.1 ms | 15.2 % |
| `f46cb977` | 32.5 ms | 15.1 % |
| `7af7f20c` | 28.9 ms | 11.9 % |
| `dcff69a1` | 26.7 ms | 16.9 % |

**What came of it**: Both limits held in all five. The goal for categories and tags was missed once, by 0.9 points, so SC-006 is not met as written. The code that builds the index was the same in all five. The user got these numbers and decided on 2026-12-30 to merge all the same. Times are to be checked on a reference machine from now on, not on those of CI (constitution, *Types of tests*).
