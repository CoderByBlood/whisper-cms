# Feature Specification: Theme Regions and Widgets

**Feature Branch**: `035-theme-regions-widgets`

**Created**: 2026-12-26

**Status**: Approved

**Input**: User description: "Feature 35. Theme regions and widgets — Let themes declare regions, the equivalent of WordPress sidebars and widget areas. Site configuration places widgets into them. Plugins provide widget content as response proposals, and the theme decides what is rendered. Core widgets cover recent posts, category list, tag cloud, search box, archives, and custom HTML, and the default theme provides a sidebar region."

**Terms**: *Visible*, *moment*, and *address* are those of features 11 and 14; an *archive* is that of feature 14; a *theme* and a *built-in page* are those of feature 25; a *proposal* of a plugin, and what a theme *accepts*, are those of feature 26; the *default theme* is that of feature 32; a *child theme* and its *parent* are those of feature 33; a *menu* and an *entry* are those of feature 34. A *region* is a place in a theme where widgets can be shown. A *widget* is a small part of a page beside its main content, such as a list of the latest posts. The owner of a site *places* widgets: they write which widgets a region has, in which order.

## Clarifications

### Session 2026-12-26

- Q: Who decides where a plugin's widget is: the owner, or the plugin? → A: The owner places it like any other widget. The plugin says which widgets it offers, and nothing of a plugin is in a region unless the owner placed it.
- Q: Do built-in pages show widgets? → A: No, none.
- Q: Which changes did planning bring? → A: Four, approved with the plan: *recent posts* only for what has dates (FR-005); at most 500 categories (FR-006); no `id` in the HTML of widgets (FR-010, FR-029); plugins give a widget before the page is made (FR-029).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Fill the sidebar (Priority: P1)

An owner wants the latest posts, the categories, and a line about opening hours beside every article. They write these three widgets for the region that the theme calls *sidebar* in the site's configuration, and commit.

**Why this priority**: It is the feature. Until now an owner needs a theme of their own for anything beside the content.

**Independent Test**: Give a site with the default theme one widget of each kind, and open every page kind.

**Acceptance Scenarios**:

1. **Given** widgets placed in the sidebar, **When** a visitor opens a page, **Then** they see them in the order that the owner wrote.
2. **Given** a widget with a title of its own, **When** it is shown, **Then** it has that title as its heading. **Given** none, **Then** it has the usual one of its kind.
3. **Given** the recent posts, **When** a new post is published, **Then** it is at the top of the list, and nobody edits the widget.
4. **Given** the categories, **When** a visitor follows one, **Then** they get its archive, and the number beside it is that of the posts they find there.
5. **Given** the same kind of widget twice, such as the latest posts and the latest recipes, **When** a page is shown, **Then** both are there, each with its own settings.

---

### User Story 2 - Widgets show only what visitors may see (Priority: P1)

An editor makes a post a draft again and plans another for noon. No list, count, month, or tag tells a visitor of either before they may see it.

**Why this priority**: Widgets are on many pages. A title or a count there tells of hidden content everywhere.

**Independent Test**: A site with published, draft, private, and scheduled items. Compare all widgets with those of a site that never had the hidden items.

**Acceptance Scenarios**:

1. **Given** a draft, private, or scheduled post, **When** a page is shown, **Then** no widget names or counts it, or a category, tag, or month that only it has.
2. **Given** a post scheduled for noon, **When** a visitor opens the site after noon, **Then** the widgets have it, without a restart.
3. **Given** a widget with nothing to show, **When** a page is shown, **Then** it is not there, and neither is its heading.
4. **Given** a region whose widgets all have nothing to show, **When** a page is shown, **Then** it is as if the region were empty.

---

### User Story 3 - A site without widgets (Priority: P1)

An owner updates WhisperCMS and has placed no widget.

**Why this priority**: Every site that exists now has none, and must not get worse by an update.

**Independent Test**: Every page kind of a site without widgets, with the default theme, a theme made before, and on the built-in pages, before and after this feature.

**Acceptance Scenarios**:

1. **Given** a site without widgets, **When** a page is shown with the default theme, **Then** it looks as before, with no empty column.
2. **Given** a theme made before this feature, **When** it is active, **Then** every page is as before.

---

### User Story 4 - A theme says where widgets go (Priority: P2)

The author of a theme gives it a region beside articles and one in the footer, and shows the latest posts in a way of its own. The owner of a site sees which regions there are and fills them.

**Why this priority**: Owners need it only when they use another theme than the default one.

**Independent Test**: A theme with two regions, which shows one kind of widget in its own way, and a site that changes to a theme with other regions and back.

**Acceptance Scenarios**:

1. **Given** a theme with regions, **When** an owner looks at it, before or after they install it, **Then** they see the name of each and what it is for.
2. **Given** a theme that says nothing of how a kind of widget looks, **When** such a widget is placed, **Then** it is shown in a plain and complete form.
3. **Given** a theme with a form of its own for a kind, **When** such a widget is placed, **Then** it has that form.
4. **Given** widgets for a region that the active theme does not have, **When** the owner validates the site, **Then** they are told so and the site is valid. When they change back, the widgets are there again.
5. **Given** a child theme, **When** it is active, **Then** it has the regions of its parent and those that it adds.

---

### User Story 5 - A widget of a plugin (Priority: P2)

A shop's plugin has a widget *Offers*. The owner sees that the plugin offers it, and places it in the sidebar between the search and the latest posts, like any other widget.

**Why this priority**: The core widgets are complete without it. It builds on all of the others.

**Independent Test**: A plugin with a widget, with a theme that accepts it, one that refuses it, and with the plugin failing, missing, or not granted the right.

**Acceptance Scenarios**:

1. **Given** a placed widget of a plugin and a theme that accepts widgets of plugins, **When** a page is shown, **Then** the widget is where the owner placed it, with what the plugin gave for this page.
2. **Given** a plugin that fails, is late, or gives nothing, **When** a page is shown, **Then** every other widget is there, and no heading or gap tells of the missing one.
3. **Given** a theme that refuses widgets of plugins, **When** a page is shown, **Then** the widget is not there, and the owner can find out why.
4. **Given** a widget with HTML that content may not have on this site, **When** the plugin proposes it, **Then** it is refused, and the reason is recorded as for every proposal.
5. **Given** a plugin with a widget that the owner has not placed, **When** a page is shown, **Then** nothing of the widget is there.
6. **Given** a placed widget of a plugin that is not there, or that does not offer it, **When** the owner validates the site, **Then** they are told so.

---

### User Story 6 - See what is wrong, and why something is missing (Priority: P2)

An owner misspells a category in a widget, and wonders why another widget is not on the page.

**Why this priority**: A widget that is silently missing costs an owner more time than one that was never there.

**Independent Test**: A configuration with one mistake of each sort, checked, served, and listed.

**Acceptance Scenarios**:

1. **Given** a widget of an unknown kind, with an unknown setting, or with a value out of its limits, **When** the owner validates the site, **Then** they are told so at its place, with what to do.
2. **Given** placed widgets, **When** the owner asks for them on the command line for a moment, **Then** they see each region, its widgets in order, and for each that visitors do not see, the reason.

### Edge Cases

- A region without widgets, or a region with only a search box on a site without a search.
- Two widgets of one kind in one region, or in two.
- The visitor is on a post that is in the list of the latest posts, or on the archive that a list of categories links.
- A list of the latest items of a type that is not declared, or that has no item.
- A category that has no post, but has one below it that has.
- A tag cloud in which every tag has as many posts, or with more tags than are shown.
- A month with posts at its very start or end in the site's time zone, and a site whose posts go back 30 years.
- HTML of a custom widget that is not closed, has an element that the site does not permit, or a script.
- Headings within a custom widget, and an `id` that the content of the page has too.
- A title with characters of HTML, or in a script written from right to left.
- The page for *not found*, the search page, an archive, and a landing page: all may have regions.
- More widgets or settings than allowed.
- A new version of a theme without a region that it had. A child theme that declares a region that its parent has too.
- A plugin whose widget is placed is removed, in quarantine, or not granted the right to propose.
- The site's base address has a path.

## Requirements *(mandatory)*

### Functional Requirements

**Placing widgets**

- **FR-001**: The site configuration MUST be able to give each region a list of widgets, each with a kind and its settings, in an order that the owner chooses. The same kind MAY be there several times.
- **FR-002**: Every widget MUST be able to have a title of up to 200 characters, or say that it has none. If it says nothing, it MUST have the usual title of its kind, in the languages that the default theme has words for, and otherwise in English.
- **FR-003**: What is placed MUST stay when the site changes its theme.
- **FR-004**: The limits MUST be: 16 regions, 32 widgets in each, and 16 KiB for the HTML of one widget. What exceeds them MUST be reported.

**The core widgets**

- **FR-005**: *Recent posts* MUST show the newest visible posts, or the newest items of a declared type whose items have dates, each as a link with its title: 5, or as many as the owner says, up to 20. The owner MUST be able to show the date of each, and to limit the list to a term.
- **FR-006**: *Categories* MUST show the terms of the categories, or of another taxonomy with levels, that have a visible item, or have one below them, each as a link to its archive: at most 500, the first in their order. The owner MUST be able to show how many items each has, and whether the terms are nested or in one list.
- **FR-007**: *Tag cloud* MUST show the terms of the tags, or of another taxonomy, with the most visible items: 45, or as many as the owner says, up to 100, in the order of their names. Each MUST say, also to those who do not see its size, how many items it has.
- **FR-008**: *Search* MUST show a form that leads to the site's search page. On a site without a search it MUST NOT be shown.
- **FR-009**: *Archives* MUST show the months that have visible posts, the newest first, each as a link to its archive: 12, or as many as the owner says, up to 120. The owner MUST be able to show years instead, and how many posts each has. Months are those of the site's time zone.
- **FR-010**: *Custom HTML* MUST show what the owner wrote in the configuration, by the same rules as HTML in content on this site, but without `id`, which could be on the page already. If it has anything that the rules do not permit, that MUST be reported, and the widget MUST NOT be shown.
- **FR-011**: *Menu* MUST show one of the site's menus, with every rule of feature 34.
- **FR-012**: A widget that names a type, taxonomy, term, or menu that is not there MUST be reported, and never keep a server from starting or a page from being shown.

**What visitors get**

- **FR-013**: Names, counts, months, and the order of terms MUST come only from what visitors see at the moment of the request. Nothing that a visitor gets may tell of hidden items.
- **FR-014**: A widget MUST follow the content by itself: when the moment of an item comes, and with every change of content that the server takes over.
- **FR-015**: A widget with nothing to show MUST be left out with its heading. A region with no widget to show MUST be as an empty one.
- **FR-016**: A link to the page that the visitor is on MUST be marked as the current one, as in menus.
- **FR-017**: The same commit, moment, and address MUST always give the same core widgets, on every platform and for every visitor.

**Regions**

- **FR-018**: A theme MUST be able to declare up to 16 regions, each with a name for the configuration and a description for people. Owners MUST be able to see both when they check or install a theme, and when a server starts with it.
- **FR-019**: Every template of a theme MUST be able to show each declared region, and to tell whether it has anything to show, without code in the theme and without a further capability.
- **FR-020**: Every widget MUST have a plain and complete form that needs nothing from the theme. A theme MUST be able to show each kind in a form of its own, for which it gets the title, the settings that matter for the form, and the items, terms, or months with their addresses.
- **FR-021**: Titles and names MUST be escaped like every text, and addresses MUST be safe where a template puts them into a link.
- **FR-022**: A template that shows a region that its theme does not declare MUST be reported to the author when the theme is checked.
- **FR-023**: A child theme MUST have its parent's regions, MUST be able to add its own, to describe a parent's region anew, and to give a kind of widget another form. It MUST NOT take a region away.
- **FR-024**: A theme that was made before this feature MUST work as before.

**The default theme**

- **FR-025**: The default theme MUST have a region *sidebar* on every page kind but the landing page. With it, a wide screen shows it beside the content, and a narrow one after it. All of it MUST meet WCAG 2.2 AA, work by keyboard, touch, and without scripts, and be usable from a width of 320 pixels.
- **FR-026**: Without a widget to show, the pages of the default theme MUST be as before.
- **FR-027**: A new project for a theme MUST have the same region, and a child of the default theme MUST be able to change the form of one kind of widget by a small partial of its own.

**Beyond the theme**

- **FR-028**: Built-in pages, which visitors get without a theme and while it fails, MUST NOT show widgets. They MUST be as before.

**Plugins**

- **FR-029**: A plugin MUST be able to declare up to 16 widgets, each with a name and a description, which owners see when they check or install it, and when a server starts with it. The owner MUST be able to place each like a widget of the core, in any region, at any position, several times, and with a title of their own, which wins over the plugin's. If the site grants the plugin to propose changes to answers, it MUST be able to give the content of its widgets, as a title and HTML by the rules of feature 26, but without `id`, for the page that is asked for. It MUST do so before the page is made, as with entries of menus.
- **FR-030**: The theme decides (IX.6): it MUST be able to refuse widgets of plugins, and accepts them if it says nothing, as with other proposals. A child theme MUST be able to say otherwise than its parent.
- **FR-031**: A plugin MUST NOT place a widget, and MUST NOT change, move, or remove one of the core or of another plugin. What it proposes for a widget that is not placed MUST have no effect on the page.
- **FR-032**: When a plugin fails, is not there, or is refused, the page MUST have every other widget.
- **FR-033**: Administrators and authors MUST be able to see which plugin a widget is from and what became of it, as for every proposal, and tests of plugins and themes MUST be able to expect it.

**Checks**

- **FR-034**: `whisper validate` MUST report, at the widget's place, an unknown kind or setting and everything that breaks a rule above, and it MUST say what to do.
- **FR-035**: It MUST tell, without calling the site invalid, of widgets for a region that the active theme does not have, and of a widget that visitors do not see at the moment and why. A placed widget of a plugin that is not there, or does not offer it, MUST be reported as in FR-012.
- **FR-036**: Owners MUST be able to have the regions shown on the command line with their widgets at a given moment, with what is left out and why.
- **FR-037**: The documentation MUST explain widgets to owners, with an example that tests run; regions to authors of themes; widgets to authors of plugins; and to those who come from WordPress what is different.

### Key Entities

- **Region**: a name and a description, declared by a theme.
- **Widget**: a kind, a title or none, and the settings of its kind.
- **Placement**: the widgets of a region in their order; kept by the site, not by the theme.
- **Kind**: one of the core's, or one that a plugin declares with a name and a description.
- **Shown widget**: what a page gets at a moment: the title, what is in it, and its plain form.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner who has never placed a widget of WhisperCMS gives a site with the default theme a sidebar with three widgets in under 10 minutes, by the guide alone.
- **SC-002**: Everything that visitors get from a site with hidden items is, in every widget and on every page kind, the same as from a site that never had them.
- **SC-003**: In 10,000 random sites with random widgets and moments, each core widget shows what a plain reading of the rules gives.
- **SC-004**: Every link in every core widget leads to its target with status 200 and no redirect.
- **SC-005**: Every page kind of the default theme with one widget of each kind passes the accessibility checks, with no finding, in light and in dark, at 320 and at 1,280 pixels.
- **SC-006**: On a site with 10,000 posts and one core widget of each kind in the sidebar, 95 % of pages are answered within 50 ms, for 50 visitors at once.
- **SC-007**: A site without widgets answers and starts as fast as before, within the tolerance of the benchmarks.
- **SC-008**: Changing the theme and changing back alters nothing that is placed.
- **SC-009**: In every combination of plugins that give content, are refused, or fail, each core widget that has something to show is on the page once, in the owner's order.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: visitors find more, and owners decide what is beside the content without a theme of their own. Safety: hidden content stays hidden (FR-013), and HTML follows the rules of content (FR-010, FR-029). Performance: SC-006 and SC-007.
- **Platforms**: the server, and the tools of owners and authors, on macOS, Windows, and Linux.
- **Core or extension**: core. Regions are what themes and plugins of different authors meet at, only the host knows what visitors may see, and the core widgets are those that WordPress has in its core. How a widget looks is the theme's.
- **Offline behavior**: everything here works without a network.
- **Extensions, agents, and models**: no change proposals and no model. Plugins only propose, the theme decides (IX.6), and the owner grants or withholds the right (FR-029, FR-030).
- **Git (X)**: what is placed is site configuration, in a readable file, versioned, signed, and checked against a schema.
- **Determinism (XI)**: core widgets depend only on the commit, the moment, and the address (FR-017).
- **Quality targets affected**: request latency, startup time, determinism, error transparency, extension API, and accessibility of the default theme.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| *Appearance → Widgets*, in the database | Widgets in the site's configuration, in Git |
| `register_sidebar()` | Regions that the theme declares |
| `dynamic_sidebar()`, `is_active_sidebar()` | The region in every template, and whether it has anything to show |
| `before_widget`, `before_title`, and the like | The theme's own form of a widget |
| Recent Posts, Categories, Tag Cloud, Search, Archives, Custom HTML, Navigation Menu | The same (FR-005 to FR-011) |
| Text, Image, Gallery, Audio, Video | Custom HTML; media by reference comes with 37 |
| Pages | A menu |
| Recent Comments | With comments (62) |
| Calendar, Meta, RSS of another site | No: months are in *Archives*, there is no login for visitors, and other sites are for plugins |
| Custom HTML with scripts | No: the rules of HTML in content. Scripts come from plugins that the site grants |
| `register_widget()` of a plugin | Widgets that the plugin declares and the owner places (User Story 5) |

## Assumptions

- Widgets are in `site.toml`, like menus. So those whom the policy lets change that file can change them, as in WordPress, where it is for administrators.
- Widgets are changed by a commit and a restart until servers take over configuration by themselves (40). What they show follows the content.
- The sidebar of the default theme is empty until the owner places something, as its header has no menu until one is assigned (34). A new site is not given any widget.
- A region has the same widgets on every page that shows it. Which pages show it is for the theme. Conditions for single widgets, which WordPress's core has none of, can be added later without changing widgets made for it.
- *Menu* is a core widget although the description does not name it: feature 34 left *menus as widgets* to this one, and WordPress has it.
- The right to propose is the one of feature 26, not a new one.
- Placing widgets in an admin client comes with the customizer (54), and the import from WordPress with 71.
- The default theme gets a new version, and the project's owner signs it again. Its children keep working: no template, block, or asset that it has now goes away.
