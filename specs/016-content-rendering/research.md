# Research: Content Rendering Pipeline

Decisions for [plan.md](plan.md). Measurements were taken on 2026-12-19 on an Apple silicon Mac, in
release builds of a throwaway probe.

## R1. `comrak` reads Markdown

**Decision**: `comrak` 1.4 without default features, with tables, task lists, strikethrough, bare
addresses, and footnotes on.

**Rationale**: It passes all 652 examples of CommonMark 0.31.2 (measured). It is the only candidate
with every GitHub extension, and it gives each node's line and column, which FR-010 needs. Parsing
some 40 hostile patterns (nested brackets, emphasis, quotes, backticks, reference links, footnotes)
took at most 9 ms for 100 KB, and no more than twice that for twice the size. The GitHub examples have
not been run yet; SC-001's test does so.

**Alternatives**: `pulldown-cmark` 0.13: several maintainers and a smaller tree, but no bare
addresses (GFM autolinks), so FR-001 would need code of our own. `markdown` (markdown-rs): slower,
and one maintainer too.

**Dependency notes**: `comrak` has one principal maintainer; GitLab, among others, uses it. Its dependency `finl_unicode` holds Unicode data under `Unicode-DFS-2016`, which
is not on the licence allowlist: a one-crate exception in `deny.toml`. Below it, `entities`
(build time only) has had no release since April 2023, and `caseless` none since 30 December 2024.
`typed-arena`, last released in January 2023, is already in the lock file through `cedar-policy`.

## R2. `ammonia` is the last step and the only authority on what is permitted

**Decision**: the whole HTML, whatever made it, goes through `ammonia` 4.2 with the site's permitted
list, and nothing changes it afterwards (FR-002, FR-004, FR-016).

**Rationale**: `ammonia` builds the tree a browser would, with Servo's `html5ever`, and writes it out
again. That closes what is open and drops stray end tags. A filter that only looks at tags cannot
do this: in a theme's `<li>`, the balanced text `<li><li></li></li>` still closes the theme's element.
Its maintainers have fixed the known mutation attacks, and its list is ours to set.

**Alternatives**: our own filter on `html5ever`: it could be faster in hostile cases, but a sanitizer
of our own is what Principle III warns against. `comrak` with raw HTML off: the spec permits HTML.

**Dependency notes**: `ammonia` has one principal maintainer, in the `rust-ammonia` organisation, and
`maplit` below it has had no release since 2019.

## R3. Limits are checked before the sanitizer, in one pass

**Finding**: `html5ever` and `ammonia` take time out of step with size on four kinds of input:

| Input | Measured | Cause |
| ----- | -------- | ----- |
| 100,000 nested quotes | 20.8 s for 97 KB | scans every open element |
| Open formatting elements, then many paragraphs | 42 KB became 119 MB | each is opened again in every paragraph |
| One tag with very many attributes | 92 ms for 160 KB, ×4 when doubled | each is compared with all before it |
| A block of `&` without `<` or `>` | 2.2 s for 781 KB, ×4 when doubled | the writer searches the rest of the block at each `&` |

**Decision**: `Limits`, checked while reading the HTML once, before `ammonia`:

- at most **100** elements open at once, those of Markdown included;
- at most **100** attributes on a tag;
- the bytes of formatting tags that `html5ever` would have to open again, added up over the body, at
  most 4 times its size plus 1 MiB;
- for each run of text between two tags and each attribute value, the number of `&` and of bytes
  `0xC2` times its length; added up over the body, at most 4 × 10⁹ (well under 0.1 s, going by the
  measurement above). Values are included because the writer escapes them the same way.

A body over a limit is refused, as FR-015 and the edge case allow: validation reports `too-complex`,
saying which limit, and rendering gives an error rather than part of the item. With nesting at 100,
the nesting patterns tried took time in step with size up to 2 MB (measured). The limits on
formatting and text are derived from the cause; the timing test of SC-005 then proved all four, and
no number had to change. It did find ways past them, now closed: an element the sanitizer takes out
no longer ends a run of text, and elements nested in list entries and `<plaintext>` are counted as
the parser treats them.

The attributes of a tag are counted by a small scanner of our own, since `html5ever` compares them
while reading the tag. A property test checks its count against `html5ever`'s.

**Rationale**: no real article comes near these limits, and refusing is honest where cutting would
lose content.

**Alternatives**: a lower size limit for bodies: at 1 MiB the fourth case still takes many seconds.
A time limit: the same body would pass on one server and fail on another (XI.3).

## R4. Three steps

1. **Convert**: `comrak` parses the body. Each piece of HTML in it is read by itself and written out
   as complete tags, so a half-written tag cannot swallow the Markdown after it. Then `comrak` writes
   HTML.
2. **Finish**: one pass over the tags of that HTML checks the limits (R3), resolves addresses (R6),
   gives headings their anchors, makes identifiers unique, and collects the outline (R7).
3. **Sanitize**: `ammonia` (R2), repeated until its result no longer changes, since taking something
   out can make what is left read differently. Links that lead nowhere are marked in step 2 and taken
   out after the first time. A list entry outside a list is taken out with its tags, as it would close
   one of the theme.

Only step 1 knows Markdown. Another source format replaces it and gets the same limits, links,
anchors, and safety.

## R5. What is reported is what would be removed

**Decision**: checking walks `comrak`'s tree, which has positions, and judges each tag and address
with the same `PermittedHtml` and `LinkTarget` rules that steps 2 and 3 use. A property test holds
them together: for a body without a report, the sanitizer removes nothing; for one with a report, it
removes something.

- A problem names the element or attribute when it is a known HTML name, else "an element that HTML
  does not have"; never text of the body (FR-018). `Vec<String>` gets the help: write it between
  backticks, or write `&lt;`.
- A tag inside a block of HTML is found by its line, then by searching the line.
- `style` values are judged by the sanitizer itself, on the one attribute.

## R6. Links are classified by a pure rule, then looked up in the index

**Decision**: `LinkTarget::of(item, written, used)` in `domain` decodes percent-encoding and gives one of:

| Written | Target |
| ------- | ------ |
| `#team` | an anchor of this item |
| `/about/`, with any query or anchor | an address on the site, kept as written |
| `https:`, `http:`, `mailto:`, `tel:` | elsewhere (an image or other loaded address: `https:` only) |
| `../pages/about.md#team` | the file `content/pages/about.md`, with the anchor |
| `../../media/2026/soup.jpg` | the file `media/2026/soup.jpg` |
| anything else | refused, with the reason |

- A content file becomes an item by the rule of the content check. Rendering asks
  `Visitors::address(id)`, one point read, so a hidden item and one without an address look the same.
- Paths are compared in composed form (NFC). A path that differs only in capitals is reported with
  the right one as the fix: it already fails on GitHub and on Linux.
- A link that cannot lead anywhere is replaced by its content, tag and title gone; an image by its
  alternative text.
- An address on the site is written in full, base path included, as in `[[redirects]]` (feature 15).
- `srcset` is handled address by address.
- `/media/` below the base address becomes a reserved address for items.

**Alternatives**: checking addresses on the site too: a theme or plugin may answer them (spec).

## R7. Anchors

**Decision**: the heading's plain text in composed form, lowercase; each run of other characters than
letters, digits, and combining marks becomes one hyphen; none at the ends; `section` when nothing is
left. Identifiers written in HTML are reserved first, then headings take theirs in order, adding
`-1`, `-2`, … until free. Identifiers of footnotes are `fn-…` and `fnref-…` and are reserved too.
The anchor is the heading's own `id`; no link is added, as that is presentation. Headings written in
HTML get anchors as well.

## R8. Permitting more HTML

**Decision**: in `site.toml`:

```toml
[html]
attributes = ["class"]                       # on every permitted element

[html.elements]
iframe = ["src", "width", "height", "title"] # a new element, with its attributes
p = ["style"]                                # more attributes for one already permitted
```

- Names are checked against the elements HTML has. Refused, with the reason: `script`, `style`,
  `object`, `embed`, `applet`, `param`, `base`, `meta`, `link`, `title`, `head`, `body`, `html`,
  `frame`, `frameset`, `noframes`, `noscript`, `noembed`, `template`, `xmp`, `plaintext`, `svg`,
  `math`, unknown and custom elements; the attributes `on…`, `srcdoc`, `ping`, `http-equiv`.
- **Addresses**: attributes that hold one follow FR-005 by name on any element. `href`, `action`,
  `formaction`, `cite`, and `longdesc` follow the rule of links; `src`, `srcset`, `poster`,
  `background`, and every other one that loads by itself the rule of images.
- **`style`** keeps only properties of text, colour, and box size, and no `url()`. So an inline style
  cannot lay an element over the page or load anything.
- The content of `iframe` and `textarea` is dropped: browsers read it as text, the classic way to
  smuggle a tag past a sanitizer.
- `input` is built in only as the disabled checkbox that task lists need.
- `target` needs no `rel`: browsers open such links without access to the page.
- At most 100 elements and 100 attributes each. `schema` stays 1; a site that sets nothing keeps its
  fingerprint.

## R9. Rendered when asked for, from the index

**No longer holds.** Since 2026-12-24 a rebuild renders each item and stores its final HTML with the moment from which
it is right, and only before that moment a request renders (AD-123, specs/030-site-search research R17).

**Decision**: the index already holds each body. `render_content` reads the item, resolves its links,
and renders. Nothing rendered is stored, and the index schema stays 7.

**Rationale**: the result depends on the moment, because a linked item may become visible later, so a
stored one would need to know when it goes stale. A 10 KB post is well inside 5 ms: parsing and
sanitizing 100 KB of ordinary Markdown took about 6 ms. Keeping
rendered content and reusing it until the served commit or an item's visibility changes is part of
feature 18, whose plan chooses where it is kept. Rendering gives the same result for the same commit,
item, and moment, so it can be added without changing this feature.

## R10. Where the code lives

**Decision**: a new crate, `adapter-markup`, holds `comrak`, `html5ever`, and `ammonia` behind the
port `ContentMarkup` of `application`. The rules (permitted list, link classification, anchors,
outline) are pure types of `domain`.

**Rationale**: the three crates are replaceable, as TOML, YAML, Git, and the storage engine are.
A `markup` category in `banned-core-crates.toml` keeps them out of the core. The crate builds for
Android and iOS without changes (measured), and joins `admin-client-crates`, since previews need it.

`check_content` and `rebuild_index` take the front matter and the markup together as `Formats`, as
`rebuild_index` already has as many arguments as the lints allow.

## R11. Proof

- **SC-001**: the CommonMark 0.31.2 and GFM 0.29 examples are kept as test data in `adapter-markup`,
  with their licence (CC-BY-SA 4.0) named beside them. Each expected HTML goes through the same steps
  2 and 3, and every example whose HTML those steps change is in a list with its reason.
- **SC-002**: a catalogue of at least 100 attacks, and generated bodies and settings. An independent
  reader in the test parses the result and checks every element, attribute, and address.
- **SC-003**: a reference in `testkit` finds each link's item from the files and compares.
- **SC-005**: every pattern of R3 and those of R1, at two sizes, as a timing test.
- **SC-004, SC-006**: timing tests on the 10,000-item sites.

## R12. Telemetry

Span `whisper.content.render`, with the outcome (`rendered`, `not_found`, `too_complex`, or a refusal
of the index), the kind of item, and the number of links. Never a path, an address, or text.
