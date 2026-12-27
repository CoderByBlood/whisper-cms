# Feature Specification: Posts and Pages

**Feature Branch**: `009-posts-and-pages`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "Feature 09. Posts and pages — Define the core content entities: posts
(dated, listed in archives) and pages (hierarchical, standalone). Each is a Markdown file with
schema-checked front matter covering title, slug, status (draft or published), author, dates,
excerpt, featured image reference, sticky flag, and parent page. Invalid content is rejected with a
precise error. (X)"

## Clarifications

### Session 2026-12-17

- Q: Which format is front matter written in? → A: Both TOML (between `+++` lines) and YAML (between
  `---` lines), with the same fields and rules. Saving an item keeps its file's format.
- Q: What may an author refer to? → A: An admin in the site's policy, disabled admins included. An
  unknown author is an error.
- Q: Does this feature add content checks to the command line? → A: Yes, `whisper validate` also
  checks every content file in the working copy.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Write a post as a Markdown file (Priority: P1)

An author creates a file in the site repository's posts folder. At its top, a short front matter
block, in TOML or YAML, gives the title, author, status, and date; the rest is the post in
Markdown. WhisperCMS
recognizes it as a post, with exactly the values the author wrote and documented defaults for
those they left out.

**Why this priority**: Posts are the core of the product. Every later feature that indexes, lists,
renders, or edits content works on this definition.

**Independent Test**: Give WhisperCMS a post with every field, and one with only the required
fields. Each becomes a post with the expected title, slug, status, author, dates, excerpt, featured
image, sticky flag, and body.

**Acceptance Scenarios**:

1. **Given** a file in the posts folder with every post field, **When** it is read, **Then** it is a
   post with those values, and its body is the text after the front matter, unchanged.
2. **Given** a post with only the required fields, **When** it is read, **Then** its slug comes from
   its file name, its status is draft, it is not sticky, and its optional fields are absent.
3. **Given** a published post without a date, **When** it is read, **Then** it is rejected with a
   message that a published post needs a date.
4. **Given** a post whose date is a day, a local time, or has an offset other than UTC, **When** it
   is read, **Then** it is rejected with a message that says to write the time in UTC.
5. **Given** two posts that differ only in the order, spacing, or comments of their front matter,
   **When** they are read, **Then** they are equal.
6. **Given** the same post written once with TOML and once with YAML front matter, **When** both are
   read, **Then** they have the same values.

---

### User Story 2 - Get a precise error for every mistake (Priority: P1)

An author or a site's own CI runs `whisper validate` and gets every problem in the content at once. Each problem names the
file, the line and column, the field, what was found, what was expected, and how to fix it. Invalid
content is never accepted in part.

**Why this priority**: Content is written by hand, so mistakes are normal. Without precise errors a
misspelled field is silently lost, and invalid content would reach a live site (Principle X).

**Independent Test**: Run `whisper validate` on a site with a valid post and page, then on copies
with one defect each. The valid site passes; every copy fails with a message naming the defect and
its place.

**Acceptance Scenarios**:

1. **Given** a post with a misspelled field, **When** it is checked, **Then** it is rejected, the
   problem names the line and column, and the closest valid field is suggested.
2. **Given** a post with three independent defects, **When** it is checked, **Then** all three are
   reported, in file order.
3. **Given** a page with the sticky flag, or a post with a parent page, **When** it is checked,
   **Then** it is rejected with a message saying which kind the field belongs to.
4. **Given** a content file whose front matter is missing or never closed, **When** it is checked,
   **Then** it is rejected with a message showing how front matter starts and ends.
5. **Given** several content files of which two are invalid, **When** they are checked together,
   **Then** the problems of both are reported, in path order, and the valid files are still
   recognized.
6. **Given** a post whose author is not an admin in the policy, **When** it is checked, **Then** it
   is rejected and the closest admin name is suggested.
7. **Given** a valid site, **When** its CI runs `whisper validate` with the path of the repository,
   **Then** it exits 0 and reports how many posts and pages it checked.

---

### User Story 3 - Arrange pages in a hierarchy (Priority: P2)

An author writes an "About" page and a "Team" page that names "About" as its parent. WhisperCMS
knows the hierarchy, whatever folder each file is in, and rejects a parent that does not exist or a
page that is its own ancestor.

**Why this priority**: Hierarchy is what separates pages from posts, and page addresses (feature 14)
and menus (feature 34) depend on it. A site with only top-level pages works without it.

**Independent Test**: Read a three-level set of pages; each page's ancestors are as written. Then
break it with a missing parent, a post as parent, and a loop; each is rejected.

**Acceptance Scenarios**:

1. **Given** a page that names another page as its parent, **When** the pages are read together,
   **Then** the page's ancestors are known, nearest first.
2. **Given** a page whose parent does not exist or is a post, **When** the pages are read together,
   **Then** it is rejected with a message naming the parent it asked for.
3. **Given** pages that are each other's ancestors, **When** they are read together, **Then** each
   page in the loop is rejected, and the message shows the loop.
4. **Given** two pages with the same slug under different parents, **When** they are read together,
   **Then** both are accepted; **Given** the same parent, **Then** the conflict is reported on both
   files.

---

### Edge Cases

- **Empty body**: accepted; a page may exist only to hold child pages.
- **File not in UTF-8, or with a byte-order mark**: rejected with the position of the first bad
  byte; never partly read.
- **Very large file**: a content file over 16 MiB, or front matter over 64 KiB, is refused before it
  is parsed, so a damaged or hostile file cannot exhaust memory.
- **YAML that guesses or expands** (unquoted `no`, aliases, custom tags): unquoted words other than
  `true` and `false` are text, never yes or no; aliases, merges, and tags are refused, so a small
  file cannot expand into a huge one.
- **A value of the wrong type in YAML** (`title: 2026`): rejected with a suggestion to quote it.
- **No `content` folder, or an empty one**: valid, with no posts or pages, as in a new site.
- **The author is a disabled admin**: accepted, so disabling someone keeps their content valid.
  Removing the admin makes it invalid until it is given another author.
- **Windows line endings**: front matter is recognized with either line ending, and the body is kept
  as written.
- **A front matter delimiter inside the body**: only the first block at the very start of the file
  is front matter.
- **File name that cannot be a slug** (spaces, capitals) and no slug in the front matter: rejected
  with a suggested slug.
- **Slug in a non-Latin script**: accepted. A slug whose characters are not in their standard
  composed form is rejected with the composed form as the fix, so two slugs that look the same are
  the same.
- **Updated date before the publication date**: rejected.
- **A published post with a future date**: valid here. Feature 11 decides when it becomes visible.
- **A status that does not exist** (`archived`): rejected, listing the supported ones. `scheduled`
  and `private` are supported (since 2026-12-17, feature 11).
- **A file in a content folder that is not Markdown, or is a link**: reported as a problem and never
  followed.
- **Hidden files** (`.DS_Store`, an editor's own files): ignored, so a site is equally valid on every
  machine.
- **A draft that is incomplete**: follows the same rules, except that a draft post needs no date.

## Requirements *(mandatory)*

### Functional Requirements

**Content files**

- **FR-001**: Content MUST be stored as one UTF-8 Markdown file per item in the site repository:
  posts under `content/posts/`, pages under `content/pages/`. The top folder alone decides the kind.
  Subfolders are allowed and carry no meaning. Files and folders whose name starts with `.` are
  ignored.
- **FR-002**: A content file MUST start with a front matter block, followed by the body. The block is
  TOML between two `+++` lines or YAML between two `---` lines. Both formats MUST have the same field
  names, rules, and errors, and the same content in either gives the same values. Files of both
  formats may be mixed in one site.
- **FR-003**: The body MUST be kept exactly as written. Interpreting Markdown belongs to feature 16.
- **FR-004**: Each item MUST be identified by its kind and its path within the kind's folder, without
  the extension. Changing its title or slug does not change its identity.

**Fields**

- **FR-005**: Posts and pages MUST support these fields, and no others, except the field of each
  custom taxonomy that classifies their kind (feature 12):

  | Field | Post | Page | Rule |
  | ----- | ---- | ---- | ---- |
  | Title | required | required | 1–200 characters, one line |
  | Slug | optional | optional | FR-006; defaults to the file name |
  | Status | optional | optional | draft, published, scheduled, or private (the last two since 2026-12-17, feature 11); defaults to draft |
  | Author | required | required | FR-007 |
  | Date | required unless a draft | required when scheduled | FR-008 |
  | Updated | optional | optional | not before the date; needs a date |
  | Excerpt | optional | optional | 1–1,000 characters of plain text |
  | Featured image | optional | optional | FR-009 |
  | Gallery | optional | optional | at most 200 pictures (since 2026-12-26, feature 37) |
  | Attachments | optional | optional | at most 50 media (since 2026-12-26, feature 37) |
  | Template | optional | optional | one that the site's theme offers (since 2026-12-25, feature 32) |
  | Sticky | optional | not allowed | yes or no; defaults to no |
  | Parent | not allowed | optional | FR-010 |
  | Categories, tags | optional | not allowed | terms (since 2026-12-18, feature 12) |
  | Custom fields | optional | optional | those that the site declares, under `fields` (since 2026-12-18, feature 13) |

- **FR-006**: A slug MUST be 1–100 characters: lowercase letters and digits of any script, and
  single hyphens between them. It MUST be unique among posts, and among pages with the same parent.
  Two files whose paths differ only in case or in Unicode composed form MUST be rejected, because
  they cannot both exist on macOS and Windows.
- **FR-007**: The author MUST identify who the content belongs to, so that policy can decide what
  they may do with their own content. It MUST be the name of an admin in the site's policy, enabled or
  disabled; the closest name is suggested for an unknown one.
- **FR-008**: Dates MUST be stored in UTC, as a date and time ending in `Z`. An offset is not a time
  zone: it gives the distance from UTC at one moment, not the rules for other dates. The site's
  configured time zone gives those rules, and is used only to show dates. A day alone, a local time,
  and another offset MUST be rejected.
  (Changed 2026-12-24 by the user's decision; before, every form was accepted and kept as written.)
- **FR-009**: A featured image MUST be a table that names its file and says what the picture shows,
  with `alt`, or that it tells a reader nothing, with `decorative`. The file is a path relative to
  the repository's `media/` folder that cannot leave it and that exists, an absolute `https`
  address, or a medium of a library that the site names, `library:<name>/<medium>`. Nothing is
  asked of another server. A path or address alone is refused, as it has no text.
  (Changed on 2026-12-26 by feature 37, AD-149 and AD-151; before, it was a path or address alone,
  and only its form was checked.)
- **FR-010**: A parent MUST name an existing page by its identity (FR-004). A page MUST NOT be its
  own ancestor, and a hierarchy MUST be at most 10 levels deep.

**Validation**

- **FR-011**: Each kind MUST have a published, versioned schema giving every field's name, type,
  default, and allowed values, from which the checks and the reference documentation come.
- **FR-012**: Content MUST be rejected for an unknown, duplicate, or missing field, a wrong type, or
  a value outside its rule. Rejected content is never used in part.
- **FR-013**: Every problem MUST name the file, line and column where available, the field, what was
  found, what was expected, and a fix; an unknown field names the closest valid one. At most 50
  problems are reported per file, followed by how many more there are.
- **FR-014**: Rules about one file MUST be checked separately from rules about the whole site
  (unique slugs, authors, and the page hierarchy), so one file can be checked as it is written and
  one invalid file does not hide the problems of others.
- **FR-015**: Problems MUST be reported in the same order, and the same files MUST give the same
  items and problems, on every supported platform.
- **FR-016**: Reported problems and diagnostics MUST NOT include body text, and text quoted from
  front matter MUST be shortened and shown without control characters.
- **FR-017**: An item MUST be writable back to a content file that reads as an equal item, so later
  features can save content without changing its meaning. It keeps the front matter format it was
  read in; comments and formatting of the front matter need not be kept.

**Checking content**

- **FR-018**: `whisper validate` MUST also check every file under `content/` in the site repository's
  working copy, with or without local instance settings, and report content problems as it reports
  configuration and policy problems: in text and machine-readable output, with exit status 78. When
  everything is valid it reports how many posts and pages it checked.
- **FR-019**: Content MUST be checked only when the site configuration is valid, because it says
  which kinds, fields, and addresses content may have. Authors are checked only when the policy is
  valid too; every other content problem is still reported when it is not.
- **FR-020**: Checking content MUST NOT change any file and MUST read nothing outside `content/`,
  `media/`, `extensions/`, the site configuration, and the policy. (`media/` and `extensions/` since
  2026-12-26: features 36 and 37 check components and media.)

**Observability** (feature 03 conventions)

- **FR-021**: Checking content MUST emit a span with the outcome and record the number of items
  checked, by kind and outcome, in the metrics catalogue. No title, excerpt, or body is recorded.

### Key Entities

- **Post**: a dated item, listed in archives, that may be sticky.
- **Page**: a standalone item that may have a parent page, and so belongs to a hierarchy.
- **Content item**: what posts and pages share: identity, title, slug, status, author, dates,
  excerpt, featured image, and body.
- **Content identity**: an item's kind and path; what a parent refers to.
- **Content schema**: the published definition of a kind's fields and its version.
- **Content set**: the items of one version of the site, checked together for unique slugs, known
  authors, and the page hierarchy.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An author can write a valid post from the documented example, with only a text editor,
  in under two minutes.
- **SC-002**: For every rule in FR-001 to FR-012, in both front matter formats, and every edge case that rejects content, at least
  one test shows that the message names the file, the field, and a fix.
- **SC-003**: `whisper validate` checks a site of 10,000 content files of 10 KB each in under 5 seconds on a
  developer laptop.
- **SC-004**: The same files give the same items and problems on macOS, Windows, and Linux, and
  writing an item and reading it back always gives an equal item, verified by generated examples.
- **SC-005**: No input, however malformed, makes checking content crash or exceed its size limits,
  verified by generated examples.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety (invalid content is rejected whole; sizes and paths are bounded) and
  UX (every problem at once, each with its place and fix). Performance is bounded by SC-003.
- **Platforms**: Both. The definitions and rules are the same on servers and in admin clients,
  including Android, iOS, and iPadOS.
- **Core or extension**: Core primitive: structured, versioned content is what the core provides,
  and Principle X requires schema-checked front matter.
- **Offline behavior**: Everything in this feature works offline.
- **Extensions, agents, and models**: N/A. Extensions will change content only through change
  proposals (feature 58), checked by these same rules. No model is needed.
- **Quality targets affected**: startup time, because content is checked when it is read (SC-003);
  determinism (SC-004).

## Assumptions

- Building the content index and reading content from Git commits belong to feature 10. This feature
  defines items and their rules, and reads content only from the working copy, for checking.
- A guest writer who never signs in is added to the policy as a disabled admin.
- Other commands that need a site do not check content; only `whisper validate` does until feature
  10.
- Publishing behavior (scheduled and private states, what sticky and draft mean to visitors) belongs
  to feature 11. This feature only records the values.
- Categories and tags (feature 12), custom types and fields (feature 13), and public addresses
  (feature 14) extend these definitions later; until then their fields are unknown fields.
- Alternative text for images comes with media references (feature 37).
- Multilingual content is out of core scope, so an item has no language field.
- Slugs are unique across all posts, as in WordPress, so a change of permalink structure can never
  make two posts collide.
- Each repository has few enough authors and items to check the whole site at once; SC-003 sets the
  size planned for.
- The schema starts at version 1. A file does not state its version: a change of the content model
  is made by an explicit migration (Principle X.4).
