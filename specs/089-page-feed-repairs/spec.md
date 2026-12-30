# Feature Specification: Repairs to Pages and Feeds

**Feature Branch**: `089-page-feed-repairs`

**Created**: 2026-12-30

**Status**: Approved

**Input**: User description: "Feature 89. Repairs to pages and feeds — Close the gaps in the guard of theme templates (23), with each case as a test: names of tags that are split by a comment or `set` or put together by an `if`, `super()` in a nested block, a `<script>` that a comment keeps open, `<script/>` inside `<svg>` and `<math>`, addresses in two parts, and `<meta http-equiv="refresh">`. Values are also refused in attributes that HTMX runs as code, such as `hx-on:click` and `hx-vals`, and addresses in those such as `hx-get` are checked as links are, each also with `data-` before it. Cleaning of HTML (16) knows the comment end `--!>` and the exact end of `<style>` and its like, and refuses an insertion whose comment never ends. The index is built once after each update of WhisperCMS, as cleaning may have changed. A feed of content with parents reads the full text only of the entries that it shows. The check that no document names the former engine of the index goes, as it has done its work. Two speeds come close to their limits on the machines of CI, and went over them at times: a feed to which a plugin adds (50 ms), and building the index with categories and tags (a fifth longer than without). The plan measures where their time goes and spares some of it; the limits stay. (VII, IX)"

**Terms**: The *guard* is the check of a theme's templates (feature 23), which decides for each *value* that a template shows how it is escaped, or refuses the template. A *value* is what a page shows that the template does not say itself, such as a title, a field, or a setting; whoever writes content decides it. *Code* is what a browser runs. A *code attribute* is one whose text a browser or HTMX runs, such as `onclick` or `hx-on:click`. *Cleaning* is what feature 16 does with the HTML of content and of plugins' insertions.

## Clarifications

### Decided before, 2026-12-29 (review of pull request 109, and feature 114)

- Q: Are the gaps that the review names closed all at once, and how? → A: Yes, in one feature of repairs, each case with a test.
- Q: What about attributes of HTMX? → A: Values are refused in those that it runs as code, and addresses in the others are checked as links are, also with `data-` before the name.
- Q: When is the index built again because cleaning may have changed? → A: Once after each update of WhisperCMS.

### Decided before, 2026-12-30

- Q: Two speed tests come close to their limits on CI. Are the limits raised, or the tests repeated? → A: Neither. The time is spared in the program.

### Found on 2026-12-30, by trying every case with `whisper theme render`

- Twenty of the cases tried are let through today, among them a value in `onclick`, in a `javascript:` address, and inside a `<script>`. Three are refused already: a tag name that a comment splits (`<scr{# #}ipt>`), one that an `if` puts together, and an attribute name whose end an `if` writes right before `=`.
- Not named by the review, but let through too: a scheme that is not permitted and that the template writes itself, wholly or in part, as in `href="javascript:{{ x }}"` and `href="java{{ x }}:y"`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A value never becomes code, however a template is written (Priority: P1)

A site uses a theme from somebody else. An author writes a title, a field, or a link that would be code in the wrong place. Wherever the theme shows it, visitors get text or a harmless link, or the theme was refused before anybody could see it.

**Why this priority**: This is the promise of the guard. Each gap lets whoever writes content run code in the browsers of all visitors, and of editors later.

**Independent Test**: Check a theme for each case of the list in FR-001 to FR-008; each is refused at its line and column, or shows the value harmlessly. Compare the guard's reading of random templates with that of an independent reader of HTML that follows the browsers' standard.

**Acceptance Scenarios**:

1. **Given** a template whose attribute name is split by a template comment or a `set`, such as `<div on{# #}click="{{ x }}">`, **When** the theme is checked, **Then** the name is read as the browser gets it, `onclick`, and the value is refused.
2. **Given** a template in which an `if` writes part of a name, such as `<div {% if a %}on{% endif %}click="{{ x }}">`, **When** the theme is checked, **Then** it is refused, with the advice to write the whole name in each branch.
3. **Given** a template with whole attributes in an `if`, such as `<option value="a"{% if a %} selected{% endif %}>`, **When** the theme is checked, **Then** it is accepted as before.
4. **Given** a layout with a block inside a block, and a template that puts the inner block into another place, such as inside a `<script>`, **When** it uses `super()` there, **Then** it is refused.
5. **Given** a `<script>` with `<!--<script>` in it, which a browser does not end at the next `</script>`, **When** a value follows that end tag, **Then** it is refused as inside a script.
6. **Given** `<script/>` in a place inside `<svg>` or `<math>` where browsers read HTML again, or after an element that ends the drawing, **When** a value follows, **Then** it is refused as inside a script.
7. **Given** an address in two parts, such as `href="{{ x }}:{{ y }}"` or `href="{{ x }}&colon;alert(1)"`, **When** the theme is checked, **Then** it is refused, or the page never has an address with a scheme that is not permitted, whatever the values are.
8. **Given** `<meta http-equiv="refresh" content="0;url={{ x }}">`, **When** the theme is checked, **Then** it is refused.
9. **Given** the default theme, the example themes, and every template of the guide, **When** they are checked, **Then** each is accepted and its pages are the same as before, byte for byte.

---

### User Story 2 - A theme with HTMX is as safe as any other (Priority: P1)

A theme author builds a "Load more" button with HTMX. The guard knows its attributes: the address of the next page works as a link does, and a value in an attribute that HTMX runs is refused with the advice to put it elsewhere.

**Why this priority**: Themes can bring HTMX as a script today. Its attributes look harmless to the guard, but HTMX runs some of them.

**Independent Test**: Check a template for each HTMX attribute in FR-009 and FR-010, with and without `data-` before it.

**Acceptance Scenarios**:

1. **Given** a value in `hx-on:click`, `hx-on::after-request`, `hx-vals`, `hx-vars`, `hx-headers`, `hx-request`, or `hx-trigger`, **When** the theme is checked, **Then** it is refused, and the message says what to do instead.
2. **Given** `hx-get="{{ next }}"` with the value `/blog/page/2/`, **When** the page is shown, **Then** it has that address.
3. **Given** the same with the value `javascript:alert(1)`, **When** the page is shown, **Then** it has the harmless address that a link would have.
4. **Given** each of them written with `data-` before it, such as `data-hx-on:click`, **When** the theme is checked, **Then** it is treated the same.
5. **Given** HTMX attributes without a value in them, such as `hx-trigger="click"` or `hx-on:click="toggle()"`, **When** the theme is checked, **Then** they are accepted.

---

### User Story 3 - Cleaned HTML is read as browsers read it (Priority: P1)

A contributor's post or a plugin's insertion has an odd comment or an odd end tag. WhisperCMS reads it as the browser will, so nothing hides behind it: neither a tag nor work without end for the server.

**Why this priority**: The first look at HTML, which protects the server from tags that cost it much work, can be led past such a tag today. The cleaning after it still removes forbidden tags.

**Independent Test**: Give content and insertions with each such comment and end tag, followed by what must be found; see that it is found, and that the time stays in step with the length.

**Acceptance Scenarios**:

1. **Given** HTML with a comment that ends with `--!>`, or at once with `<!-->` or `<!--->`, **When** a tag with too many attributes follows, **Then** it is refused as without the comment.
2. **Given** a `<style>` or its like whose text has an end tag of a longer name, such as `</stylesheet>`, **When** it is read, **Then** the element ends only at its own end tag.
3. **Given** an insertion of a plugin with a comment that never ends, **When** it is proposed, **Then** it is refused, and the page is the same as without it.
4. **Given** content with a comment that never ends, **When** it is shown, **Then** it is treated as before: what follows is part of the comment and not shown.
5. **Given** ordinary content, **When** it is shown, **Then** it is the same as before, byte for byte.

---

### User Story 4 - An update of WhisperCMS also repairs what was cleaned before (Priority: P2)

An operator installs a new version that cleans HTML better. After the start, every page has the better cleaning. They did not have to know that the index keeps cleaned HTML, or run a command.

**Why this priority**: Without this, a repair of cleaning reaches only content that changes later.

**Independent Test**: Start another version of the program on the site directory of an earlier one; see that the index is built once, that the report says why, and that the next start uses it again.

**Acceptance Scenarios**:

1. **Given** an index that another version of WhisperCMS built, **When** the server starts, **Then** it builds the index again before it answers visitors, and the report says that the program was updated.
2. **Given** an index of the same version, **When** the server starts, **Then** it uses the index as before.
3. **Given** an older version that is installed again, **When** it starts, **Then** it also builds its own index.
4. **Given** commands that need the index, such as a check or a rendering, **When** they find one of another version, **Then** they do what they do today with one that is out of date.

---

### User Story 5 - A feed of a large manual costs as little as one of a blog (Priority: P2)

A site has a manual with thousands of pages below each other, and a reader asks for its feed. The server reads the text of the twenty newest entries, and not of all pages.

**Why this priority**: Today every such request reads the whole text of all pages of that kind, so few readers can keep a server busy and its memory full.

**Independent Test**: Count the full texts that are read for a feed of content with parents; compare the entries with those of today for random sites.

**Acceptance Scenarios**:

1. **Given** 10,000 dated pages with parents, **When** the feed with 20 entries is asked for, **Then** the full text of exactly those 20 is read.
2. **Given** any site, **When** a feed is made, **Then** it has the same entries in the same order as before.
3. **Given** pages that are hidden or without a date, **When** the feed is made, **Then** they are left out as before, and nothing tells of them.

---

### User Story 6 - Two speeds keep a margin to their limits (Priority: P2)

Whoever works on WhisperCMS gets a red check only when something is wrong. Readers get feeds to which plugins add as quickly as promised, also on a slower machine.

**Why this priority**: Both checks failed at times without a mistake in the change that they checked. That hides real mistakes, and nothing can be merged meanwhile.

**Independent Test**: Measure both on one machine before and after, and see both in several runs of CI.

**Acceptance Scenarios**:

1. **Given** the check of feeds that a plugin adds to, **When** it runs on CI, **Then** it stays under its limit of 50 ms with the margin of SC-006.
2. **Given** the check of the index with categories and tags, **When** it runs on CI, **Then** it takes at most a fifth longer than without, with the margin of SC-006.
3. **Given** both, **When** the feature is finished, **Then** feeds and index have the same content as before, and neither limit, amount of data, nor number of readers in the checks was changed.

### Edge Cases

- A name that is split more than once, or by a comment and a `set` one after the other: it is read whole.
- An `if` without `else` that ends right before the space or `>` after a whole attribute: accepted.
- A `for`, `with`, or block that begins or ends inside a name: refused as an `if` is.
- An attribute name that is whole before a template comment and followed by a space: accepted as today.
- `super()` in a nested block that stands in the same place as in the layout: accepted as today.
- Layouts of several levels: `super()` is checked against each level whose content it can show.
- An address whose first part is the template's own and names a permitted scheme, such as `https://{{ host }}/`: accepted.
- An address that begins with a value followed by `/`, `?`, or `#`: accepted; what follows cannot become a scheme.
- A `<meta>` with a value in `content` and another `http-equiv`, or whose `http-equiv` comes after `content` or from a value: refused if it could be a refresh.
- `<meta name="description" content="{{ x }}">`: accepted as today.
- Attributes of HTMX that hold no code and no address, such as `hx-target`: values are escaped as in any attribute.
- An address attribute of HTMX that also takes `true` and `false`, such as `hx-push-url`: these stay possible.
- A theme that is in use and is refused after the update: the site treats it as any theme with problems, and the report names each place and what to do.
- A start that is stopped while it builds the index after an update: the next start builds it again.
- A feed of a site with several kinds of content, some with parents: the newest of all kinds together, as today.

## Requirements *(mandatory)*

### Functional Requirements

**The guard of templates**

- **FR-001**: The guard MUST read the names of tags and attributes as the browser gets them, whatever template comments, `set`, or removed whitespace are between their parts.
- **FR-002**: A template MUST be refused in which an `if`, a loop, a `with`, or a block begins or ends inside a name so that the name depends on it. Whole attributes inside them MUST stay possible.
- **FR-003**: `super()` MUST be refused in every block, also a nested one, whose place in the HTML differs from the place for which the shown content of a layout was checked.
- **FR-004**: The guard MUST know when a comment inside `<script>` keeps the script open after an end tag, as browsers do.
- **FR-005**: Inside `<svg>` and `<math>`, the guard MUST read HTML again where browsers do, and MUST know the elements that end a drawing or a formula. Where it cannot be sure, it MUST refuse the value.
- **FR-006**: No page MUST have an address with a scheme that is not permitted because of a value, also when the address is put together from several values, from values and text of the template, or with character references. A template MUST be refused that writes such a scheme itself before a value.
- **FR-007**: A value MUST be refused in the `content` of a `<meta>` that is or can be a refresh.
- **FR-008**: The guard MUST never take a place for harmless that a browser reads as code, an address, or a style. Random templates MUST be compared with an independent reader of HTML that follows the browsers' standard.
- **FR-009**: A value MUST be refused in the attributes that HTMX runs, or whose text it runs in part: `hx-on` with all its forms, `hx-vals`, `hx-vars`, `hx-headers`, `hx-request`, and `hx-trigger`. The same holds for `hx-sse` and `hx-ws` of HTMX 1, whose text is a list of instructions with addresses in it.
- **FR-010**: A value in the attributes of HTMX that hold an address (`hx-get`, `hx-post`, `hx-put`, `hx-patch`, `hx-delete`, `hx-push-url`, `hx-replace-url`, `sse-connect`, and `ws-connect`) MUST be checked and escaped as in `href`.
- **FR-011**: FR-009 and FR-010 MUST also hold with `data-` before the name, and in capitals.
- **FR-012**: Each refusal MUST name the file, line, and column, say why, and say what to write instead. The guide MUST list the new rules.
- **FR-013**: A site's list of permitted HTML MUST NOT be able to permit the attributes of FR-009 in content, as it cannot permit `onclick`.

**Cleaning**

- **FR-014**: Every reading of HTML MUST know all ends of a comment that browsers know: `-->`, `--!>`, `<!-->`, and `<!--->`.
- **FR-015**: An element whose content is not read as HTML, such as `<style>`, MUST end only at an end tag of exactly its name.
- **FR-016**: An insertion of a plugin with a comment that never ends MUST be refused.
- **FR-017**: The work of cleaning MUST stay in step with the length of the HTML for every input.

**The index and feeds**

- **FR-018**: An index MUST name the version of WhisperCMS that built it. A start with another version MUST build it again, once, before visitors are answered, and MUST say why.
- **FR-019**: A feed MUST read the full text only of the entries that it shows, for every kind of content, and MUST have the same entries as before.
- **FR-020**: The time of making a feed to which a plugin adds, and the time that categories and tags add to building the index, MUST be measured part by part and shortened. What they give MUST stay the same.
- **FR-021**: No limit, amount, or number of rounds in a check of speed MAY be made easier.
- **FR-022**: The check that no document names the former engine of the index MUST be removed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: All cases of the review and of this specification are tests, and none of them lets a value become code, a style, or an address with a scheme that is not permitted.
- **SC-002**: In 100,000 random templates, the guard and an independent reader of HTML never disagree on a place that the guard takes for safe.
- **SC-003**: Every page of the default theme, of the example themes, and of the guide is the same as before, byte for byte.
- **SC-004**: After an update, the first start builds the index once and the second start not at all; both are seen in the report.
- **SC-005**: A feed with 20 entries of 10,000 pages with parents reads 20 full texts, and is answered in under 50 ms for 95 % of the requests of 50 readers at once.
- **SC-006**: On the machines of CI, feeds that a plugin adds to are answered in at most 40 ms (limit 50 ms), and categories and tags add at most 16 % to building the index (limit 20 %), in five runs one after the other.
- **SC-007**: Checking a theme takes at most a tenth longer than before.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety first (VII): values cannot become code, and hostile HTML cannot keep a server busy. Performance second: feeds and the index become faster. Some templates that were accepted are refused now, which costs theme authors a change; safety comes before that.
- **Platforms**: Both. The guard and cleaning are the same in the server and in the commands for authors, on every platform.
- **Core or extension**: Core primitive. It repairs the guard, cleaning, the index, and feeds, which the core has already. Nothing on the list outside the core's scope is touched, and WhisperCMS does not bring HTMX itself.
- **Offline behavior**: Unchanged. Nothing here needs a network.
- **Extensions, agents, and models**: Themes and plugins stay untrusted (IX), and get no new right. A server writes only its own index, which is derived from Git. No model is involved.
- **Quality targets affected**: Request latency of feeds improves. The first start after an update takes as long as building the index, about 5 seconds for 10,000 posts; every other start is unchanged.

## Assumptions

- The review's text (pull request 109) was read as a report of cases, and each was tried again here. Its proposal of a stricter rule for scripts on every page is feature 94.
- As in a link, a value may name an address on another site in `hx-get` and its like, and in the `src` of a script, as today. Which hosts a script may come from is decided by feature 94, and HTMX 2 asks only the site itself unless a theme changes that.
- Attributes of other frameworks for the browser that run text, such as those of Alpine, are not covered. The guide says that the guard knows HTMX, and that a value belongs in a `data-` attribute that no framework runs.
- The attributes are those of HTMX 1 and 2 and of its extensions for server events and web sockets.
- "Update" means any other version of the program, also an older one. A new build with the same version number uses the index as before.
- A theme that is refused after the update is reported and treated as today. No outside site is known that could be affected.
- The start with 20 extensions, whose speed is also close to its limit, belongs to feature 91.
- The removal of the check of FR-022 loses nothing: no document that describes the present system names that engine.
