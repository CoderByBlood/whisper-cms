# Feature Specification: Content Rendering Pipeline

**Feature Branch**: `016-content-rendering`

**Created**: 2026-12-19

**Status**: Approved

**Input**: User description: "Feature 16. Content rendering pipeline. Convert Markdown
(CommonMark/GFM) and permitted raw HTML into safe HTML. This step sanitizes output, resolves
internal links and asset references, and generates heading anchors. Other source formats can be
added later as extensions."

## Clarifications

### Session 2026-12-19

- Q: May a site permit more HTML than the built-in list? → A: Yes, a site may permit any extra
  elements and attributes in its configuration. What would run script or take over the page stays
  impossible to permit (FR-003a), as the constitution allows no weakening of Safety.
- Q: What happens to HTML that is not permitted? → A: `whisper validate` reports it as a problem,
  with its place and a fix, so the site is not indexed until it is fixed. Rendering removes it in
  any case.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Markdown becomes the page's HTML (Priority: P1)

An author writes an item's body in the Markdown they know from GitHub: headings, lists, links,
images, code, tables, task lists, strikethrough, and footnotes. Visitors get the HTML that text
means.

**Why this priority**: Without it no content can be shown. Themes, feeds, search, and previews all
build on it.

**Independent Test**: Render items that use each construct and compare the HTML with the published
examples of CommonMark and GitHub Flavored Markdown.

**Acceptance Scenarios**:

1. **Given** a post whose body has a heading, a list, and a link, **When** it is rendered, **Then**
   the HTML has those elements with the same text.
2. **Given** a body with a table, a task list, struck-out text, a bare web address, and a footnote,
   **When** it is rendered, **Then** each becomes its element, and the footnote and its reference
   link to each other.
3. **Given** a code block marked `rust`, **When** it is rendered, **Then** its text is unchanged and
   its language is marked, so a theme can highlight it.
4. **Given** an item with an empty body, **When** it is rendered, **Then** the result is empty and is
   not an error.

---

### User Story 2 - Nothing in content can harm a visitor (Priority: P1)

An author pastes HTML from elsewhere, or an attacker gets a harmful text into an item. Whatever the
body holds, the result runs no script in the page and does not change the page around it, and it
holds frames, forms, or other additions only where the site permits them.

**Why this priority**: Safety comes before everything else. Stored script in content is the most
common way that visitors and admins of a content management system are attacked.

**Independent Test**: Render a catalogue of known attacks, and generated hostile bodies, and check
that only permitted elements, attributes, and addresses remain.

**Acceptance Scenarios**:

1. **Given** a body with permitted HTML, such as `<details>`, `<kbd>`, or a table with merged cells,
   **When** it is rendered, **Then** that HTML is in the result.
2. **Given** a body with a `<script>` element, an `onclick` attribute, or a link to a `javascript:`
   address, **When** it is rendered, **Then** none of them is in the result, and the rest of the body
   is.
3. **Given** a body with an element that is never closed, or closed twice, **When** it is rendered,
   **Then** the result is well formed and cannot close or swallow what the theme puts around it.
4. **Given** a body with HTML that is not permitted, **When** the site is checked, **Then** each
   such element, attribute, or address is reported with its file, line, column, and a fix.
5. **Given** a site whose configuration permits `iframe` with `src`, `width`, and `height`, **When**
   an item with such a frame from an `https` address is checked and rendered, **Then** it has no
   problem, and the frame is in the result with those attributes only.
6. **Given** a site whose configuration permits `script`, or the attribute `onclick`, **When** the
   configuration is checked, **Then** the setting is refused, with the reason.

---

### User Story 3 - Links between items keep working (Priority: P1)

An author links to another item by its file, such as `[about us](../pages/about.md)`, which also
works in their editor and on GitHub. Visitors get a link to the item's present address, whatever
its slug, its date, or the site's address structure becomes. A link to a file that does not exist
is found before publishing.

**Why this priority**: Addresses come from settings, so a link written as an address breaks when
they change. A link to the file does not.

**Independent Test**: Link items of every kind to each other, render them, change the address
structure, render again, and resolve every link.

**Acceptance Scenarios**:

1. **Given** the post `2026/hello` with a link to `../../pages/about.md#team`, **When** it is
   rendered on a site at `https://example.com/blog/`, **Then** the link leads to
   `/blog/about/#team`.
2. **Given** the same post, **When** the slug of `about` changes and the post is rendered again,
   **Then** its link leads to the new address, though the post did not change.
3. **Given** a link to a file that no item has, **When** the site is checked, **Then** it is reported
   with its file, line, and column, and a fix.
4. **Given** a link to an item visitors do not see at the moment, **When** the linking item is
   rendered for that moment, **Then** the link's text is shown without a link, so nothing tells that
   the item exists or where it will be.
5. **Given** an image written `![A soup](../../media/2026/soup.jpg)`, **When** the post is rendered,
   **Then** the image's address is `/blog/media/2026/soup.jpg`, with its alternative text.

---

### User Story 4 - Linking to a section (Priority: P2)

A visitor or author links straight to a section. Every heading has an anchor made from its text, and
themes get the list of headings to show a table of contents.

**Why this priority**: Expected of documentation and long posts, but content can be read without it.

**Independent Test**: Render bodies with equal, empty, and non-Latin headings, and follow each
anchor.

**Acceptance Scenarios**:

1. **Given** the heading `## Getting started`, **When** the item is rendered, **Then** its anchor is
   `getting-started`.
2. **Given** two headings `Example`, **When** the item is rendered, **Then** their anchors are
   `example` and `example-1`.
3. **Given** the heading `## Überblick & Ziele`, **When** it is rendered, **Then** its anchor is
   `überblick-ziele`.
4. **Given** a rendered item, **When** a theme asks for its outline, **Then** it gets each heading's
   level, text, and anchor, in order.

---

### User Story 5 - Seeing what an item renders to (Priority: P3)

An operator or author prints the HTML of an item from the command line, as visitors would get it at
a chosen moment, to check it before a theme exists. Components are printed in their plain form,
which a theme may replace (since 2026-12-26, feature 36, AD-147).

**Why this priority**: Useful for checking and for tools, but nothing depends on it.

**Independent Test**: Render an item in human and JSON form and check the JSON against its published
schema.

**Acceptance Scenarios**:

1. **Given** an indexed site, **When** the operator renders `posts/2026/hello`, **Then** its HTML is
   printed.
2. **Given** the JSON form, **When** the operator renders an item, **Then** the output holds the HTML
   and the outline, with the commit and the moment they are for.
3. **Given** an item that does not exist, **When** it is asked for, **Then** the command says so and
   fails.

### Edge Cases

- Text that looks like HTML, such as `Vec<String>` outside code, is read by Markdown as an element.
  It is reported as any HTML that is not permitted, and the fix shows how to write it as text.
- An HTML comment, such as those WordPress leaves around blocks, is never in the result. It is not
  reported, as no reader would miss it.
- HTML that is permitted but not well formed, such as an element never closed, is completed and is
  not reported.
- A site stops permitting an element that its items use: those items are reported at the next check.
- A very long body, or one nested thousands of levels deep or built to make parsing slow, is rendered
  or refused in time that grows in step with its size. It never stops the server.
- A link to a file differs from its name only in how an accent is stored: it is the same item. If it
  differs in capitals, it is reported with the right name, since it fails on GitHub and on Linux.
- A link leads out of the content and media folders, such as `../../site.toml`: it is reported, and
  rendered as its text without a link.
- A relative link to something that is neither a content file nor in `media/`, such as
  `team/` or `photo.jpg`: it would break whenever an address changes, so it is reported, and
  rendered as its text without a link.
- A link to an item's own file, or only to an anchor (`#team`), stays on the item.
- A link to an item that was renamed: the file is gone, so the link is reported. The old address
  still redirects for visitors who have it (feature 15).
- A heading with no letters or digits gets the anchor `section`, numbered like any other.
- An identifier that the author wrote in HTML equals a heading's anchor: each identifier is given
  only once in an item; the author's own one keeps it.
- A heading that holds a link, code, or emphasis: the anchor and the outline use its plain text.
- A link that contains an image, where the link cannot be kept: the image stays.
- A body with Windows line endings, or characters that are not allowed in HTML, gives the same
  result as one without them.
- An item's address would lie below `/media/`, where the files of `media/` are: it is reported, as
  other reserved addresses are.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The system MUST turn an item's body into HTML as CommonMark defines, with GitHub's
  tables, task lists, strikethrough, and bare addresses, and with footnotes.
- **FR-002**: The result MUST hold only permitted elements, attributes, and addresses, whether they
  come from Markdown or from HTML in the body. What is not permitted MUST be removed, with its
  content when that content is not text for a reader, such as a script or a style.
- **FR-003**: Permitted HTML MUST cover text structure, tables, quotes, lists, figures, images,
  details, abbreviations, and code. Frames, forms, audio, video, classes, and styles are not
  permitted unless the site permits them.
- **FR-003a**: The site configuration MUST let a site permit more HTML elements, each with the
  attributes it may have, and more attributes on elements already permitted. It MUST refuse, with
  the reason, what would run script in the page or change the page as a whole: script and style
  elements, event handlers, documents written inside an attribute, plug-in objects, the elements
  that belong in a page's head, elements HTML does not have, and tracking of clicks (`ping`). A
  permitted inline style MUST keep only properties of text, colour, and size, and load nothing. An
  address in any attribute a site permits MUST follow FR-005, with the rule of images for everything
  the page loads by itself, such as a frame.
- **FR-004**: The result MUST be well formed on its own, so that nothing in a body can end or enclose
  what surrounds it.
- **FR-005**: A link MUST lead only to a web address (`https` or `http`), an email address, a phone
  number, an address of the site, an anchor, or a medium of a library that the site names, written
  `library:<name>/<medium>`. An image MUST come from the site, an `https` address, or such a library.
  No address may hold a user name or password. (Libraries since 2026-12-26, feature 37, AD-149.)
- **FR-006**: A link to a content file, written as a path from the linking item's file and with an
  optional anchor, MUST lead to the present public address of the item in that file.
- **FR-007**: A link to a content file whose item visitors do not see at the moment, or that has no
  address, MUST be rendered as its text alone.
- **FR-008**: A link or image written as a path from the item's file to a file in `media/` MUST lead to
  the address of that file on the site: `/media/` and its path there, below the site's base address.
- **FR-009**: A link or image written as an address on the site, starting with `/`, MUST be
  kept as written: the whole path, the base address's included, as in a declared redirect. It is not
  checked, since a theme, a plugin, or a media provider may answer it.
- **FR-010**: Checking a site MUST report, with file, line, column, and fix: a link to a content file
  that no item has; a relative link or image that is neither a content file nor in `media/`; an
  address FR-005 does not allow; an element or attribute that is not permitted; and, since
  2026-12-26 (feature 37, AD-151), a file in `media/` that does not exist, a library that the site
  does not name, and a picture that has neither a text nor an empty `alt` written in HTML. It MUST
  check every item, also those visitors do not see.
- **FR-011**: Every heading MUST have an anchor, unique in the item, made from its text: lowercase
  letters and digits of any script, with hyphens between words, numbered when it repeats. The same
  body MUST always give the same anchors.
- **FR-012**: Rendering MUST also give the item's outline: the level, plain text, and anchor of each
  heading, in order.
- **FR-013**: The result MUST depend only on the commit, the item, and the moment. Two servers MUST
  give the same bytes.
- **FR-014**: Rendering MUST need no network, no extension, and no model, and reading other items'
  addresses MUST NOT read their files.
- **FR-015**: No body may make rendering fail the process or take time out of proportion to its size.
  A body over a documented limit (nesting, attributes of one element, formatting left open, or very
  dense text) MUST be reported when the site is checked, and MUST be refused rather than rendered in
  part.
- **FR-016**: The safety rules MUST apply to the HTML itself, after conversion, so that a source format
  added later cannot pass them by.
- **FR-017**: Operators MUST be able to print an item's HTML and outline for any moment, in human and
  JSON form, the JSON following a published schema. It MUST work for an item visitors do not see,
  since operators may see every item.
- **FR-018**: Problems, logs, and traces MUST NOT hold text of a body, as before; they name the place.
- **FR-019**: The Markdown supported, the permitted HTML, how to permit more and what each common
  addition lets content do to visitors, the ways to write links and images, and every
  problem MUST be documented.

### Key Entities

- **Rendered Content**: The safe HTML of an item's body at a moment, with its outline.
- **Outline**: The headings of an item, in order, each with its level, plain text, and anchor.
- **Permitted HTML**: The elements, the attributes of each, and the kinds of address that a result may
  hold: the built-in ones and those the site adds.
- **Internal Link**: A link to an item by its file, or to a file in `media/`, with an optional anchor.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100 % of the published CommonMark and GitHub Flavored Markdown examples of the supported
  constructs give the published HTML, other than differences that the safety rules and anchors make,
  each of which is listed.
- **SC-002**: For a catalogue of at least 100 known attacks and at least 10,000 generated bodies, no
  result holds an element, attribute, or address that is not permitted, and passing the result through
  the safety rules a second time changes nothing. This holds for every generated set of additions that
  a site may make, and none of them lets a result run script in the page.
- **SC-003**: After any change of slugs, dates, parents, or address structure in a tested site, 100 %
  of links between visible items lead to the linked item without a redirect, and no link
  written as a file gives away the address of an item that visitors do not see.
- **SC-004**: A 10 KB post with 20 internal links is rendered in under 5 ms on the 2 GHz 4-core
  baseline, on a site of 10,000 items.
- **SC-005**: Every body in a catalogue built to make parsing slow takes at most 3 times as long when
  it is made twice as large, up to the largest file allowed.
- **SC-006**: Checking the links of 10,000 items keeps a full index rebuild under 60 seconds on that
  baseline.
- **SC-007**: Every mistake in a catalogue covering each way of FR-010 is reported at its line and
  column, and sites without them report none.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: content cannot attack visitors (FR-002 to FR-005, FR-016) and links
  reveal nothing hidden (FR-007). A site that permits more does so in its signed, reviewed
  configuration, and cannot permit what runs script in the page (FR-003a). Performance: rendering is
  bounded (SC-004, SC-005). UX: authors use plain Markdown, and broken links are found before
  publishing.
- **Platforms**: Both. Servers on macOS, Windows, and Linux render for visitors; admin clients on
  every platform, including Android, iOS, and iPadOS, use the same rendering for previews.
- **Core or extension**: Core primitive: every theme, feed, and preview needs the same safe HTML, and
  the safety of visitors cannot be left to an extension. It is not on the out-of-core-scope list.
  Other source formats are for extensions.
- **Offline behavior**: Everything works offline.
- **Extensions, agents, and models**: N/A in this feature. No model is needed.
- **Quality targets affected**: request latency (SC-004), rebuild time (SC-006), and deterministic
  delivery (FR-013).

## Assumptions

- Only an item's body is rendered. Titles, excerpts, and custom fields stay plain text, which themes
  escape.
- Headings keep the level the author wrote. The title is not part of the body.
- Excerpts made from the body, syntax highlighting, mathematics, typographic quotes, and emoji
  shortcodes are out of scope: themes or extensions can add them.
- Components inside content, the equivalent of shortcodes and blocks, are feature 36.
- A site that permits frames permits them from any `https` address: limiting them to named hosts is
  left to the content security policy a server or theme sends.
- SVG and MathML written inside a body are not HTML elements, so they cannot be permitted. An SVG file
  can be shown as an image.
- Serving the files of `media/`, checking that they exist, and requiring alternative text are feature
  37. This feature only settles the address such a file has.
- When rendering happens, on request or ahead of it, and whether results are kept, is decided in
  planning. Whatever it is, FR-013 holds.
- Links to other sites are kept as written. Whether they exist is not checked, as that needs the
  network.
- An anchor in a link is not checked: a theme or plugin may add its own, such as `#comments`.
- Content is committed only by authorized signers, but is still treated as hostile: an account can be
  taken over, and text is pasted from elsewhere.
