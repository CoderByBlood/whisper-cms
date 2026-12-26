# Feature Specification: Child Themes

**Feature Branch**: `033-child-themes`

**Created**: 2026-12-25

**Status**: Approved

**Input**: User description: "Feature 33. Child themes — Allow a theme to declare a parent and override only selected templates, partials, assets, and configuration defaults. Everything else is inherited. Inheritance is resolved at startup."

**Terms**: A *theme*, a *template*, a *partial*, an *asset*, a *route*, and a *built-in page* are those of features 23 and 25; *publisher*, *signature*, and *package* are those of feature 20; a *setting*, its *default*, and its *value* are those of feature 29; the *template hierarchy* and an *offered template* are those of feature 32. A *child theme* is a theme that names another one as its *parent* and has only what differs. To *override* is to have a file or a default in the place of the parent's of the same name. The *resolved theme* is what results from both.

## Clarifications

### Session 2026-12-25

- Q: Can a child theme have code of its own? → A: No. A child is only files and defaults; the parent's code answers every request.
- Q: How many levels of inheritance are there? → A: One. The parent of a child is never a child itself.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Change one thing, and keep the rest (Priority: P1)

An owner likes the default theme, but wants another footer, a logo, and other colours. Today they must copy the whole theme and look after the copy for ever. With a child theme they write the three files that differ.

**Why this priority**: It is the feature. Everything else makes it safe or comfortable.

**Independent Test**: Give a site a child of the default theme with one partial, one asset, and one new template. Compare every page kind with that of the parent.

**Acceptance Scenarios**:

1. **Given** a child theme with nothing but its parent's name, **When** the site names it as its theme, **Then** every page is that of the parent.
2. **Given** a child with a partial of the parent's name, **When** any page is shown, **Then** it has the child's partial wherever a template of the parent or the child uses it, and nothing else differs.
3. **Given** a child with an asset of the parent's name, **When** a page that loads it is shown, **Then** visitors get the child's file, also where they had kept the parent's.
4. **Given** a child with a template for one category that the parent does not have, **When** that category is shown, **Then** the child's template shows it, and the parent's templates show all others.
5. **Given** a child template that wants to change only one block of the parent's template of the same name, **When** it builds on that template, **Then** the page has the new block and the rest of the parent's.

---

### User Story 2 - Take the parent's new version (Priority: P1)

The parent's publisher repairs a fault. The owner installs the new version and has the repair, with their own changes kept.

**Why this priority**: This is why people make children instead of copies. A new version that silently breaks the child would be worse than a copy.

**Independent Test**: Install a newer parent that changes an inherited template, one that drops a partial that the child uses, and one outside the versions that the child names.

**Acceptance Scenarios**:

1. **Given** a child and a newer parent that fits, **When** the parent is replaced, **Then** everything inherited is that of the new version, and what the child has stays.
2. **Given** a newer parent without something that the child needs, **When** the owner installs it or validates the site, **Then** they are told what is missing, in which file of the child, before visitors notice.
3. **Given** a parent whose version the child does not accept, **When** the site is validated, **Then** the owner is told both versions, and how to put it right.
4. **Given** a file of the child that overrides nothing any more, because the parent renamed its own, **When** the site is validated, **Then** the owner can see that the file is new and overrides nothing.

---

### User Story 3 - Start a child theme with one command (Priority: P1)

An owner who knows HTML and CSS, and no programming language, makes a child theme, sees it, signs it, and installs it.

**Why this priority**: People who need a small change are those who have no tools of an author. If a child needs a compiler, they will copy files or give up.

**Independent Test**: On a computer with only `whisper`, Git, and a key, go from nothing to a site that shows a changed footer.

**Acceptance Scenarios**:

1. **Given** a site with a theme, **When** its owner runs the command for a new child of it, **Then** they have a small project that is valid, changes nothing yet, and says what to do next.
2. **Given** the project, **When** they ask what can be overridden, **Then** they see every template, partial, asset, and default of the parent, and which ones the child overrides already.
3. **Given** a file of the parent that they want to change, **When** they take it over into the child, **Then** the child has a copy to edit, and nothing else.
4. **Given** the changed project, **When** they check it, **Then** mistakes are reported at their place in the child's own files, as for any theme.
5. **Given** the project, **When** they test it, **Then** they see any page of a test site as a server would show it.

---

### User Story 4 - Other defaults for settings (Priority: P2)

The parent has a setting for its accent colour. The author of a child wants another default. An owner who has chosen a colour keeps it.

**Why this priority**: The feature asks for it. It matters less until themes with settings are common; the default theme has none yet.

**Independent Test**: A parent with three settings and a child that changes the default of one and adds one. Look at the values with and without those of the site.

**Acceptance Scenarios**:

1. **Given** a child that gives a parent's setting another default, **When** the site has no value for it, **Then** the resolved theme has the child's default, in the parent's code and in every template.
2. **Given** the same, **When** the site has a value, **Then** the site's value counts.
3. **Given** a site that changes from the parent to its child or back, **When** it is served, **Then** the values that it gave the parent's settings still count, without moving anything.
4. **Given** a child default that the parent's rules for this setting do not allow, **When** the child is checked, **Then** its author is told the rule.

---

### User Story 5 - Know what comes from where (Priority: P2)

Something looks wrong. The administrator wants to know whether the child or the parent is the cause, and whom to ask.

**Why this priority**: Two packages from two publishers make one page. Without an answer, each one blames the other.

**Independent Test**: For every page kind, ask which template showed it and which theme it is from. Make the parent's code fail, then a template of the child, and read the log.

**Acceptance Scenarios**:

1. **Given** a site with a child theme, **When** a server starts, **Then** its report names the child, its parent, and their versions.
2. **Given** a mistake in a template, **When** it is reported or logged, **Then** the report names the theme whose file it is.
3. **Given** a child without its parent, **When** the site is validated or served, **Then** the administrator is told which theme is missing, and visitors get the built-in pages.

### Edge Cases

- A theme names itself as its parent, or a theme that has a parent.
- A parent's new version has become a child of another theme.
- A child's package has a module, or a theme without a parent has none.
- The parent is a plugin, or is not installed, not signed, changed after it was signed, by a publisher that the site does not trust, without a grant that it requires, or in need of a newer WhisperCMS.
- Parent and child are from different publishers, or have the same name below different publishers.
- A child overrides the parent's layout, and a template of the parent fills a block that the child's layout does not have.
- A child's template builds on the parent's template of the same name, and the new parent has none.
- Two files that differ only in capitals, one in each theme.
- A child overrides a style sheet that loads a picture of the parent, or the reverse.
- A child wants to be rid of a template or an asset of its parent, not to replace it.
- An item names a template that only the parent offers, or that the child offers too.
- The parent fails so often that it is in quarantine.
- A site has parent, child, and a second child of the same parent installed, and changes between them.
- Together, the two packages have more files or templates than one theme may have.

## Requirements *(mandatory)*

### Functional Requirements

**Parent and child**

- **FR-001**: A theme MUST be able to name one parent, by its full name, and the versions of it that it works with. A theme that names none MUST behave exactly as before.
- **FR-002**: The site MUST choose a child theme in the same setting as any theme. The parent MUST be installed in the site too, and nothing MUST choose it but the child.
- **FR-003**: Inheritance MUST have one level: a theme that has a parent MUST NOT be the parent of another, and no theme can be its own parent. Checking, installing, and validating MUST report a theme that breaks this, and name both themes.
- **FR-004**: Parent and child MUST each be a package of its own, signed by its own publisher and checked as any other, at install and at every load. Neither MUST gain trust or a grant through the other.

**What is inherited and overridden**

- **FR-005**: The resolved theme MUST have every template, partial, and asset of the parent, but where the child has one of the same name, that one instead, for every template of both themes. What the child has besides MUST be added.
- **FR-006**: A child's template MUST be able to build on the parent's template that it overrides, and to change only some of its blocks. The same MUST work for every other template of the parent, and a child's template MUST be able to include the parent's own partial, so that it can wrap one that it overrides.
- **FR-007**: The template hierarchy MUST look among the names of both themes at once: the most specific name wins, whichever theme has it, and the child's file wins for the same name.
- **FR-008**: Templates that the parent offers for single items MUST be offered by the child too. The child MUST be able to offer more, and to change the name and the kinds of the parent's.
- **FR-009**: The address of an asset MUST change when the resolved theme has another file for it, so that no visitor sees the parent's file after the child's is there, or the reverse.
- **FR-010**: A child MUST inherit what the parent accepts of plugins, and MUST be able to say otherwise.
- **FR-011**: A child MUST NOT be able to take a template or an asset away without a replacement. An empty file is a replacement where the parent's use of it allows that.

**Settings**

- **FR-012**: A child MUST be able to give a setting of its parent another default, within the parent's own rules for it, and MUST NOT change the rules. A default for a setting that the parent does not have MUST be reported.
- **FR-013**: A child MUST be able to declare settings of its own. A template MUST see those of both. A name that both declare as their own MUST be reported.
- **FR-014**: The values of a setting MUST be those of the theme that declares it, in that theme's own place in the site, so that they stay when a site changes between parent and child. The order MUST be: the value for the environment, the shared value, the child's default, the parent's default.

**Code**

- **FR-015**: Every route MUST be answered by the parent's code, with the parent's identity, grants, and settings, and in the sandbox under the same limits as without a child.
- **FR-016**: A child MUST NOT have code, and so neither routes nor capabilities that only code uses. A package with a parent and with any of these MUST be refused, with the reason. A theme without a parent MUST have code, as before.
- **FR-017**: A child MUST be a complete package that is made, checked, tested, signed, and installed without the tools of a programming language, on every platform where authors work.

**Start and failure**

- **FR-018**: A server MUST resolve the inheritance once, at its start, and MUST NOT look for a parent or compare names while it answers a request.
- **FR-019**: The same commit MUST always give the same resolved theme, on every platform.
- **FR-020**: When a child or its parent is missing, refused, or does not fit, the server MUST start, warn with the reason and the theme concerned, and show the built-in pages. It MUST NOT show the parent alone or a mixture with parts missing.
- **FR-021**: A fault of the parent's code MUST count for the theme whose code it is. While that is in quarantine, visitors MUST get the built-in pages, as before.
- **FR-022**: No other theme's code MUST run, and no other theme's files be served, than those of the active theme and its parent.
- **FR-023**: The limits of one theme MUST hold for the resolved theme, and what exceeds them MUST be reported when the two are checked together.

**Checks and reports**

- **FR-024**: Checking a child MUST check the resolved theme: every template of both must be usable with the others, and every asset that a template names must be there. Each problem MUST be at its place in the file of the theme concerned.
- **FR-025**: When the parent is not at hand, checking a child MUST say so, and check what can be checked without it. It MUST NOT report the package as good.
- **FR-026**: Installing a theme that is the parent of an installed one MUST check, before anything is written, whether the child still fits. If it does not, the parent MUST be refused, with what no longer fits and the way out, and nothing be written. A child MUST be installable before a parent that fits it, with a notice of what is still needed, so that new versions of both can be installed one after the other.
- **FR-027**: `whisper validate` MUST report a parent that is missing or does not fit, at the setting's place, and list the files of the child that override something and those that are new.
- **FR-028**: The report of a server's start, traces, logs, and the command that explains which template shows a page MUST name the theme of each part. Visitors MUST NOT see it.

**For authors**

- **FR-029**: One command MUST write the project of a new child for a given parent, without network and without the tools of a programming language. The project MUST be valid and show every page as the parent does.
- **FR-030**: Authors MUST be able to list what a parent has to override, and to take one file over into the child to edit it. A file that the child has already MUST NOT be overwritten.
- **FR-031**: Tests of a child MUST run as those of any theme do, against the resolved theme, and MUST be able to say which theme a template must be from.
- **FR-032**: The documentation MUST explain to owners how to change the default theme by a child, with the footer, the colours, and one category as an example that tests run; to authors of parents what a new version may change without breaking children; and to those who come from WordPress what is different.

### Key Entities

- **Child theme**: a theme with a parent: its name, the versions that fit, and the files and defaults that differ.
- **Parent theme**: a theme that another one names. It needs nothing special for that, and does not know its children.
- **Resolved theme**: the templates, assets, offered templates, defaults, and routes of both, each with the theme that it is from; made once at a start.
- **Override**: a file or default of the child that takes the place of the parent's of the same name.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner who knows HTML but no programming language gets from a site with the default theme to one with another footer in under 10 minutes, by the guide alone.
- **SC-002**: A child that changes one partial of the default theme has at most 3 files that a person writes or edits.
- **SC-003**: For every page kind, a child that overrides nothing gives the same page as its parent, byte for byte, but for addresses that name the theme's version.
- **SC-004**: In 10,000 random pairs of a parent and a child, every template, asset, and default of the resolved theme is the one that a plain reading of the rules gives.
- **SC-005**: A site with a child theme answers as fast as with its parent alone, within the tolerance of the benchmarks, and its start takes at most 10 % longer.
- **SC-006**: Every way in which a parent can be unusable is reported by `whisper validate` with the name of the theme and what to do, and in none of them does a visitor get an error or half a page.
- **SC-007**: A site without a child theme answers and starts as fast as before, within the tolerance of the benchmarks.
- **SC-008**: Replacing a parent by any later version that keeps its names changes no file of the child, and no value of the site.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX and DX: small changes stay small. Safety: each package keeps its own signature, publisher, and grants (FR-004, FR-015), so a child gives nobody more power. Performance: inheritance costs nothing while requests are answered (FR-018).
- **Platforms**: the server and the tools of authors on macOS, Windows, and Linux.
- **Core or extension**: core, as only the host loads packages and chooses files. Every theme is an extension.
- **Offline behavior**: everything here works without a network.
- **Extensions, agents, and models**: no change proposals and no model.
- **Determinism (XI)**: the resolved theme depends only on the site's commit (FR-019) and is fixed until the server ends.
- **Quality targets affected**: request latency, startup time, determinism, extension isolation, error transparency, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `Template:` in the child's `style.css` | The parent's name and versions in the child's manifest |
| A template file in the child replaces the parent's | The same, also for partials that the parent's templates use |
| `get_template_part()` finds the child's file first | The same, for every partial |
| Copying a whole template to change one part | Also possible; or building on the parent's template and changing one block |
| `get_stylesheet_directory_uri()` and `get_template_directory_uri()` | One address for an asset; the resolved theme knows whose file it is |
| `functions.php` of the child, loaded before the parent's | None: a child has no code (FR-016). Other behaviour is for a plugin, or for a theme of one's own |
| A child of a child is not possible | The same (FR-003) |
| `theme.json` of the child merged with the parent's | Defaults of settings |
| Theme settings are lost when changing to a child | They stay (FR-014) |
| No check whether a new parent fits | Versions, and a check before the parent is replaced |

## Assumptions

- A child theme must be signed like every package (constitution IX.10). An owner who makes one for their own site is its publisher, with a key of their own, as the guide for extensions explains.
- The site's policy trusts each publisher and grants each theme what it requires. A child needs no grant for the parent's work.
- A child uses its parent's template language, as feature 23 decided.
- Code in child themes, and more levels, can be added later without changing what children made for this feature do.
- Installing a child does not fetch its parent: nothing is loaded from a network, and there is no marketplace yet (79).
- The default theme is the first parent. Its layout gets two blocks here, one for further style sheets and one around the site's name, so that colours and a logo need no copy of a large file. Its pages stay the same, byte for byte. The project's owner signs the package again.
- Colours and a logo without a child theme come with the customizer (54), menus with 34, and regions with 35. What themes declare for these can be inherited by the same rules when they come.
- Seeing changes at once while editing is part of the preview in admin clients (48) and not of this feature.
