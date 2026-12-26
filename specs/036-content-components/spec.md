# Feature Specification: Content Components

**Feature Branch**: `036-content-components`

**Created**: 2026-12-26

**Status**: Approved

**Input**: User description: "Feature 36. Content components — Support typed, declarative components inside content: the equivalent of WordPress shortcodes, blocks, and reusable patterns. Components are validated against the schemas of the extensions that provide them and are rendered by the host from descriptors. Content stays portable Markdown. (Constitution VIII, X)"

**Terms**: *Visible*, *moment*, and *address* are those of features 11 and 14; the *body* of an item and the HTML that it *may have* are those of features 09 and 16; a *plugin*, a *theme*, and what a site *grants* are those of features 20 to 26; a *child theme* is that of feature 33. A *component* is a part of a body that has a name and typed values, such as a notice of the kind *warning*. An author *uses* a component; a plugin *provides* it. Its *values* are what the author gives it, and its *inside* is the Markdown between its beginning and its end. Its *plain form* is the HTML that its provider describes for it. A *pattern* is a piece of content that the site keeps once and shows in many items.

## Clarifications

### Session 2026-12-26

- Q: How is a component written in Markdown? → A: As an HTML-like tag, such as `<acme-shop-notice kind="warning">` … `</acme-shop-notice>`. Its values are the tag's attributes, and its inside is between the two tags.
- Q: Does WhisperCMS have components of its own? → A: No, none. All come from plugins; a new plugin project has one as an example.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Use a component in a post (Priority: P1)

An author writes a recipe. A plugin provides a component *facts* with the time, the servings, and the difficulty. The author puts it into the post with those three values, writes a tip inside a *notice*, and commits. Visitors see both in the look of the site.

**Why this priority**: It is the feature. Until now a body is only text, pictures, and tables.

**Independent Test**: A site with a plugin that provides one component of each sort: with values, with an inside, within a sentence, and within another component. Open the items with each theme.

**Acceptance Scenarios**:

1. **Given** a component in a body, **When** a visitor opens the item, **Then** they see its plain form, or the form of the theme, with the author's values at its place in the text.
2. **Given** a component with an inside, **When** it is shown, **Then** the Markdown in it works as elsewhere in the body, other components included.
3. **Given** a value that the author left out, **When** the component is shown, **Then** it has the value that its provider says for this case.
4. **Given** a body without components, **When** it is shown, **Then** it is as before this feature.

---

### User Story 2 - Learn of a mistake before visitors do (Priority: P1)

An author writes `difficulty` as *esay*. Checking the site tells them the line, that *easy*, *medium*, and *hard* are allowed, and how to fix it.

**Why this priority**: Typed values are what sets components apart from shortcodes, which fail in front of visitors.

**Independent Test**: A body with one mistake of each sort, checked and served.

**Acceptance Scenarios**:

1. **Given** an unknown component, an unknown value, a value of the wrong type or out of its limits, or a required one that is missing, **When** the site is checked, **Then** each is reported with its file, line, and column, what is allowed, and what to do.
2. **Given** the same mistakes on a server, **When** a visitor opens the item, **Then** they get the item with the inside of the component as ordinary content, and nothing of the mistake.

---

### User Story 3 - Content outlives its plugins and its tools (Priority: P1)

An owner removes a plugin whose component is in 200 posts. The posts stay readable. Years later somebody reads the files in an ordinary editor and understands them.

**Why this priority**: Shortcodes that remain as `[facts id=7]` in old posts are the best-known trouble of WordPress. Portable Markdown is a rule of the constitution (X).

**Independent Test**: Read the same files with common Markdown tools; then serve the site without the plugin.

**Acceptance Scenarios**:

1. **Given** a body with components, **When** another Markdown tool shows it, **Then** all text that the author wrote inside components is readable, with its formatting.
2. **Given** a plugin that is gone, not granted, or has problems, **When** a visitor opens an item with its component, **Then** the inside is shown as ordinary content, and no name, value, or sign of the component is seen.
3. **Given** such a site, **When** the owner checks it, **Then** they are told which items use what is missing, and that the site can be served.
4. **Given** that the plugin comes back, **When** the site is served, **Then** the components are shown again, and nobody edited an item.

---

### User Story 4 - Write once, show in many places (Priority: P2)

A newspaper ends 80 articles with the same paragraph on how to send a letter. It keeps the paragraph as a pattern. When the address changes, somebody edits one file.

**Why this priority**: It needs no plugin and saves much work, but a site is complete without it.

**Independent Test**: A pattern in three items, changed once, and one that uses another pattern.

**Acceptance Scenarios**:

1. **Given** a pattern that items use, **When** it is changed, **Then** every one of them shows the change.
2. **Given** a pattern with links to other files, **When** it is shown in items at any depth, **Then** the links lead where the pattern's author meant.
3. **Given** a pattern that is not there, or that contains itself, **When** the site is checked, **Then** that is reported at the place of use. Visitors get the item without it.

---

### User Story 5 - Provide a component (Priority: P2)

The author of a plugin declares a component: its name, what it is for, its values with their types and limits, and its plain form. They write no code for it. Owners see it when they check or install the plugin.

**Why this priority**: Without a provider there is nothing to use; but one plugin provides for thousands of authors.

**Independent Test**: A new plugin project in each language of the SDK with one component; tests of the plugin show it.

**Acceptance Scenarios**:

1. **Given** a plugin with a component, **When** an owner checks or installs it, **Then** they see the component's name, description, and values.
2. **Given** a declaration with a mistake, **When** its author checks the plugin, **Then** they are told so at its place.
3. **Given** a plugin with components and nothing else, **When** a site uses it, **Then** no code of it runs, and it needs no grant beyond being installed.
4. **Given** a new version that changes the values of a component, **When** an owner checks the site with it, **Then** every use that no longer fits is reported before a visitor sees it.

---

### User Story 6 - A theme gives a component its look (Priority: P3)

A theme shows every *notice* with a border in its own colours. It does so by one small template, and a child theme can change it again.

**Why this priority**: The plain form is complete. This makes it beautiful.

**Independent Test**: One theme with a form of its own for a component, one without, and a change between them.

**Acceptance Scenarios**:

1. **Given** a theme with a form for a component, **When** the component is shown, **Then** it has that form, with the values and the inside.
2. **Given** a theme without one, **When** it is shown, **Then** it has the plain form.
3. **Given** a feed, or a built-in page, **When** a component is in it, **Then** it has the plain form.
4. **Given** a form that fails, **When** the item is shown, **Then** the component has its plain form and the rest of the page is there.

### Edge Cases

- A component that is not closed, or closed in another order than opened. An end without a beginning.
- What looks like a component in a block of code, or in a code span: it stays as written.
- A component in a heading, a link, a table cell, a list, or a footnote.
- A component whose inside is empty, or has only another component.
- Values with quotes, line breaks, characters of HTML, or in a script written from right to left.
- A value that is an address: a content file, a file in `media/`, or `javascript:`.
- A link to a hidden item, or a pattern that is a draft.
- Two plugins that provide a component of the same name.
- A heading inside a component or a pattern: its anchor, and the same pattern twice in one item.
- An excerpt that is made from a body that begins with a component. A search for a word that is only inside a component, only in a value, or only in the plain form.
- Components inside each other a hundred deep; a pattern that uses ten that each use ten.
- A renamed item to which a value leads.
- A body from before this feature with a tag whose name has a hyphen: it was refused as HTML that is not permitted, and is now an unknown component.
- A tag with capitals, without quotes around a value, with a value given twice, or spread over several lines.
- An empty line within the inside, and none: the rules of Markdown for HTML decide what is formatted there.

## Requirements *(mandatory)*

### Functional Requirements

**Using components**

- **FR-001**: Authors MUST be able to use a component in the body of an item of every type, written as an HTML-like tag whose name has a hyphen, which no element of HTML that a body may have has. Its values MUST be the attributes of the tag, and its inside what is between its start and its end. One without an inside MUST be able to be written as a single tag. A pattern MUST be used in the same way.
- **FR-002**: A component MUST be able to stand on its own between paragraphs. If its provider allows it, it MUST be able to stand within a sentence, and to have an inside.
- **FR-003**: The inside MUST follow every rule of a body, with components in it included.
- **FR-004**: In code, nothing MUST be taken for a component.
- **FR-005**: The name of a component's tag MUST have the names of the publisher, the plugin, and the component, such as `<acme-shop-notice>`, with `-` for `_` and `.`. If two plugins of a site would give the same tag, neither MUST provide it, and `whisper validate` MUST report that as an error.
- **FR-006**: A body without components and patterns MUST give the same HTML as before.

**Values**

- **FR-007**: A provider MUST be able to declare values of these types: text, whole number, decimal number, yes or no, one of a list, date, and address; each with a description, whether it is required, what it is if left out, and limits of length or size.
- **FR-008**: Values that are addresses MUST follow the rules of links and images in a body: a content file leads to the item's present address, and to nothing while visitors do not see it.
- **FR-009**: Every value MUST be shown as text, never as HTML, and be safe wherever the form puts it.

**Mistakes**

- **FR-010**: `whisper validate` MUST report every use that does not fit the declaration, with its file, line, and column, what is allowed, and what to do; and a name near a known one MUST be suggested. A tag whose plugin the site does not have, a misspelt one included, is a missing component (FR-012).
- **FR-011**: A mistake in the use of a component MUST never keep a server from starting or an item from being shown. Visitors MUST get the inside as ordinary content, and nothing else of the component.
- **FR-012**: The same MUST hold when the plugin is missing, not trusted, or has problems. `whisper validate` MUST then say which component is missing and in how many items, give their places, and suggest the nearest name.

**Providing components**

- **FR-013**: A plugin MUST be able to declare up to 32 components, each with a name, a description, up to 32 values, whether it may have an inside, and a plain form. A declaration MUST be data only: showing a component runs no code of the plugin.
- **FR-014**: The plain form MUST be able to show values and the inside, to leave a part out if a value is not there, and to choose by a value. It MUST consist of the HTML that a body may have on every site, without `id`. The form of a component with an inside MUST show it exactly once, whatever the values are, so that no text of an author is lost. A form that breaks these rules MUST be refused when the plugin is checked.
- **FR-015**: Declaring components MUST need no grant beyond the plugin being trusted and active, as components do nothing that an author did not write.
- **FR-016**: Owners MUST see the components of a plugin when they check or install it, and MUST be able to list all that their site has, with their values and an example of use.
- **FR-017**: The projects and tests of the SDK MUST support components in both languages: a new project has one, and a test can show it with given values.
- **FR-018**: WhisperCMS MUST NOT have components of its own. All come from plugins; what shows a pattern (FR-019) is the only such tag of the core.

**Patterns**

- **FR-019**: A site MUST be able to keep patterns as Markdown files in its repository, and every body and pattern MUST be able to show one by its name.
- **FR-020**: A pattern MUST follow every rule of a body. Its links MUST be read from the place of its own file.
- **FR-021**: A pattern MUST NOT have an address of its own, and MUST NOT be in listings, feeds, or searches but as part of the items that show it.
- **FR-022**: A pattern that is not there, or that shows itself directly or through others, MUST be reported, and be left out for visitors.

**What visitors get**

- **FR-023**: A theme MUST be able to give any component a form of its own, by a template that gets the values and the inside. A child theme MUST be able to do the same. Without one, or if it fails, the component MUST have its plain form.
- **FR-024**: Feeds and built-in pages MUST show the plain form.
- **FR-025**: The search MUST find an item by the words that visitors read in its components and patterns, and an excerpt MUST be made from the same words. These are the words of the plain form; those that only a theme's form adds are not found.
- **FR-026**: Headings in insides and patterns MUST get anchors by the rules of the item that shows them, so that none is there twice.
- **FR-027**: Nothing that visitors get MUST tell of hidden items, through a value, an inside, or a pattern.
- **FR-028**: The same commit, extensions, and moment MUST give the same HTML, on every platform.
- **FR-029**: The effort for one body MUST be bounded: components at most 16 deep, patterns at most 4 deep, at most 1,000 components and patterns in one item, and at most 1 MiB that they add to it. What exceeds this MUST be reported, and treated as a mistake. If the item as a whole then breaks a limit that bodies have, it MUST be shown with the insides alone, and that MUST be reported.

**Documentation**

- **FR-030**: The documentation MUST explain components and patterns to authors, providing them to authors of plugins, and their forms to authors of themes, each with an example that tests run; and to those who come from WordPress what is different.

### Key Entities

- **Component**: a name, its plugin, a description, its values, whether it may have an inside or stand in a sentence, and its plain form.
- **Value**: a name, a type, limits, whether it is required, and what it is if left out.
- **Use**: a place in a body with a component's name, values, and inside.
- **Pattern**: a name and a body, kept by the site.
- **Form**: how a component is shown: the plain one of its plugin, or that of a theme.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An author who has never used a component puts one with three values into a post in under 5 minutes, by the guide alone.
- **SC-002**: In each of three common Markdown tools, every word inside the components of the example site is readable.
- **SC-003**: When a plugin is taken away from a site with 200 items that use it, all 200 are answered with status 200, and none shows the name or a value of a component.
- **SC-004**: Every sort of mistake in the edge cases and in FR-010 is reported at its line and column.
- **SC-005**: In a million random bodies with random components and hostile values, no value adds markup or an address that the rules refuse.
- **SC-006**: On a site with 10,000 posts that each use five components, 95 % of pages are answered within 50 ms, for 50 visitors at once.
- **SC-007**: A site without components answers, starts, and takes in its content as fast as before, within the tolerance of the benchmarks.
- **SC-008**: Every body of the CommonMark and GitHub test suites gives the same HTML as before.
- **SC-009**: Changing a pattern that 1,000 items show changes all of them by one commit.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: authors get richer content without HTML. Safety comes first: values are never HTML (FR-009), hidden items stay hidden (FR-027), and no code of plugins runs (FR-013). Performance: SC-006 and SC-007.
- **Platforms**: the server, and the tools of owners and authors, on macOS, Windows, and Linux.
- **Core or extension**: the core has what all components share: how they are written, checked, and shown. Only the host can do this for content that outlives its plugins. What components there are is for plugins, and their look for themes. It is no visual editor: nothing here edits content.
- **Offline behavior**: everything here works without a network.
- **Extensions, agents, and models**: no change proposals and no model. A component is a declaration and cannot act.
- **Zero cost (VIII)**: a body without components costs nothing more (SC-007), and values are typed, not looked up by free text (VIII.6).
- **Git (X)**: components are in the body and patterns are files: readable, versioned, signed, and checked against a schema.
- **Determinism (XI)**: FR-028.
- **Quality targets affected**: request latency, startup time, determinism, error transparency, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| Shortcodes, `add_shortcode()` | Components, declared with typed values and without code |
| Blocks, `block.json`, `register_block_type()` | The same |
| Blocks inside blocks | The inside of a component |
| Dynamic blocks and shortcodes that run code for each visitor | No: a plugin adds what depends on the visitor by proposals (26) and widgets (35) |
| Synced patterns (reusable blocks) | Patterns |
| Patterns that are not synced, and pattern overrides | No: the first are for an editor to insert (47); a component with values does the second |
| `do_shortcode()` in widgets and themes | No: components are for content |
| A shortcode stays as text when its plugin is gone | The inside is shown, and nothing else (FR-011) |
| Styles for blocks in `theme.json` | A theme's own form of a component (User Story 6) |
| Image, Gallery, Audio, Video | Media by reference (37) |
| Embed of other sites | A plugin's component, within the HTML that a site permits |

## Assumptions

- Only plugins provide components, not themes: content would otherwise lose its components when a site changes its theme. Themes decide how they look.
- A list of values, such as the pictures of a gallery, is written as components inside a component. Values are not nested.
- A component that depends on other content, such as *the latest three posts*, is not part of this feature.
- A mistake in a component makes `whisper validate` fail, as every mistake in content does. A missing plugin is a warning, and so is a misspelt one, so that taking one away does not make a site invalid.
- `patterns` is reserved: no content type can have this name.
- Patterns have no title, date, or status. Who may change them follows from the policy for their folder.
- Custom HTML widgets (35) cannot use components for now.
- Components come into effect with a commit of content; a changed plugin needs a restart, as today, until servers take over changes by themselves (40).
- Inserting components with a form comes with the content editor (47), and turning shortcodes and blocks into components with the import from WordPress (71).
