# Feature Specification: Navigation Menus

**Feature Branch**: `034-navigation-menus`

**Created**: 2026-12-25

**Status**: Approved

**Input**: User description: "Feature 34. Navigation menus — Define named menus in site configuration, with links to content, taxonomy archives, custom URLs, and nested items. Themes declare menu locations and render the assigned menus; the default theme provides a primary and a footer location."

**Terms**: *Visible*, *moment*, and *address* are those of features 11 and 14; a *listing* and an *archive* are those of feature 14; a *theme* and a *built-in page* are those of feature 25; the *default theme*, the *front page*, and the *posts page* are those of feature 32; a *child theme*, its *parent*, and the *resolved theme* are those of feature 33; a *proposal* of a plugin, and what a theme *accepts*, are those of feature 26. A *menu* is a named, ordered list of *entries* that the owner of a site writes. An entry has a *target*, which it leads to, or none, and may have entries *below* it. A *location* is a place in a theme where a menu can be shown.

## Clarifications

### Session 2026-12-25

- Q: What does the header of the default theme have when no menu is chosen for it? → A: No navigation, as now.
- Q: Do the built-in pages have a menu? → A: Yes, that of the location *primary*, as a plain list.
- Q: Have plugins a part in menus? → A: Yes. They can propose entries, and the theme accepts or refuses them.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Give the site a menu (Priority: P1)

An owner wants *Boats*, *Recipes*, and *About us* at the top of every page. They write a menu with these three in the site's configuration, assign it to the place that the theme calls *primary*, and commit.

**Why this priority**: It is the feature. Until now, visitors find most pages only by the search, by links in texts, or in the footer, which has at most 20 pages.

**Independent Test**: Give a site with the default theme a menu with one entry of each kind of target, assign it, and open every page kind.

**Acceptance Scenarios**:

1. **Given** a menu assigned to the primary location, **When** a visitor opens any page of the site, **Then** they see its entries in the order that the owner wrote, and each leads to its target.
2. **Given** an entry for a page without a label of its own, **When** it is shown, **Then** it has the title of the page. **Given** a label, **Then** it has that.
3. **Given** an entry for a page, **When** the page gets another slug, parent, or title, **Then** the menu has the new address and title, and nobody edits the menu.
4. **Given** an entry for a category, **When** a visitor follows it, **Then** they get the category's archive.
5. **Given** a visitor on a page that is in the menu, **When** they look at the menu, or have it read to them, **Then** they can tell which entry is the page they are on.
6. **Given** a second menu assigned to the footer, **When** a page is shown, **Then** each menu is at its own place.

---

### User Story 2 - Menus never lead astray (Priority: P1)

An editor makes a page that is in the menu a draft again, plans another for next week, and deletes a third. Visitors never meet a dead link, and never learn of a page that they may not see.

**Why this priority**: Menus are on every page. A wrong entry there is wrong everywhere, and the title of a hidden page would be told to all.

**Independent Test**: Assign a menu with targets that are published, drafts, private, scheduled, and missing. Compare the pages before and after each change, and what validation says.

**Acceptance Scenarios**:

1. **Given** an entry whose page is a draft, private, or scheduled, **When** a page is shown, **Then** the entry is not there, and nothing tells of it.
2. **Given** a page scheduled for noon, **When** a visitor opens the site after noon, **Then** the entry is there, without a restart.
3. **Given** an entry for a page that does not exist, **When** the owner validates the site, **Then** they are told so at the entry's place, with what to do.
4. **Given** the same entry on a running server, **When** a page is shown, **Then** all other entries are there.

---

### User Story 3 - Entries below entries (Priority: P1)

The owner of a larger site groups its pages: below *Recipes* are *Soups* and *Stews*, and below *Soups* is *Cold soups*.

**Why this priority**: Beyond about seven entries a flat menu cannot be used. The feature asks for it.

**Independent Test**: A menu with three levels, used on a wide and a narrow screen, with a mouse, a keyboard, and a screen reader, with scripts and without.

**Acceptance Scenarios**:

1. **Given** entries below others, **When** the menu is shown in the primary location, **Then** visitors can open each group and reach each entry, on wide and narrow screens, by mouse, touch, and keyboard, also without scripts.
2. **Given** a group that only has a label and no target, **When** it is shown, **Then** it opens what is below it and is no link.
3. **Given** a visitor on a page that is below others in the menu, **When** they look at the menu, **Then** they can tell the groups that the page is in.
4. **Given** a group without a target whose entries are all hidden, **When** it is shown, **Then** the group is not there either.

---

### User Story 4 - A theme says where menus go (Priority: P2)

The author of a theme gives it a place beside the logo and one below each article. The owner of a site sees which places there are and fills them.

**Why this priority**: Owners need it only when they use another theme than the default one.

**Independent Test**: A theme with two locations and a site with three menus. Assign them, change to a theme with other locations, and change back.

**Acceptance Scenarios**:

1. **Given** a theme with locations, **When** an owner looks at it, before or after they install it, **Then** they see the name of each location and what it is for.
2. **Given** a theme without code of its own for menus, **When** its templates show a location, **Then** the assigned menu is there, with every label escaped.
3. **Given** a menu assigned to a location that the active theme does not have, **When** the owner validates the site, **Then** they are told so and the site is valid. When they change back to the theme that has it, the menu is there again.
4. **Given** a child theme, **When** it is active, **Then** it has the locations of its parent, and those that it adds.
5. **Given** a theme made before this feature, **When** it is active, **Then** every page is as before.

---

### User Story 5 - A site without menus (Priority: P2)

An owner has chosen no menu yet, or their theme fails for a moment. Visitors still get around.

**Why this priority**: Every site that exists now has no menu, and must not get worse by an update.

**Independent Test**: Every page kind of a site without menus, with the default theme and on the built-in pages, before and after this feature.

**Acceptance Scenarios**:

1. **Given** a site without a menu for the primary location, **When** a page is shown with the default theme, **Then** the header is as before, with no empty frame of a menu.
2. **Given** a site without a menu for the footer, **When** a page is shown with the default theme, **Then** the footer links the listings and the first 20 pages at the top, as before.
3. **Given** a menu for the footer, **When** a page is shown, **Then** it is there in the place of those links.
4. **Given** a theme that fails, **When** a visitor gets a built-in page, **Then** it has the menu that the site assigned to *primary*, as a plain list, with the same entries.

---

### User Story 6 - A plugin adds an entry (Priority: P3)

A shop's plugin wants a link *Cart* at the end of the menu, and only below `/shop/`. The owner has granted it to propose changes, and the theme accepts entries. Nobody edits the menu, and when the plugin goes, the link goes.

**Why this priority**: Menus are complete without it. It builds on all of the others.

**Independent Test**: A plugin that proposes an entry at the start and one at the end, with a theme that accepts entries, one that refuses them, and with the plugin failing.

**Acceptance Scenarios**:

1. **Given** a plugin that may propose and a theme that accepts entries, **When** the plugin proposes one for the end of a location, **Then** visitors see it after the owner's entries, which are unchanged.
2. **Given** a theme that refuses entries, **When** the same is proposed, **Then** the menu is as its owner wrote it, and the owner can find out why.
3. **Given** a plugin that fails, **When** a page is shown, **Then** the menu has every entry of its owner.
4. **Given** a location without a menu, **When** a plugin proposes an entry for it, **Then** the entry is there, and the footer of the default theme also keeps its own links.

### Edge Cases

- A menu without entries, or one whose entries are all hidden: nothing is shown in its place, no heading and no empty list.
- One menu is assigned to two locations, or is assigned to none.
- The same target is twice in one menu, or in two menus.
- An entry leads to the front page, whose page has a former address, or to the posts page.
- An entry leads to the archive of a term that no visible item has, or to a term or taxonomy that is not declared.
- An entry leads to the listing of a type that has none.
- An entry leads to an address on the site that a redirect leads away from.
- A hidden page has visible pages below it in the menu.
- The visitor is on the second page of an archive that is in the menu, on a post in a category that is in the menu, or on a page for *not found*.
- A label with characters of HTML, in a script written from right to left, or as long as is allowed.
- An address with a script, a user name, or a password.
- A menu with more entries or levels than allowed.
- The site's base address has a path.
- A theme changes the names of its locations with a new version.
- A child theme declares a location that its parent has too.
- Two plugins propose entries for the same end of one location, or the same entry.
- A plugin proposes an entry for a location that the theme does not have, with an address that is not allowed, or with more entries than allowed.
- A site has no theme, or one without a location *primary*, and has assigned a menu to *primary*.

## Requirements *(mandatory)*

### Functional Requirements

**Menus**

- **FR-001**: The site configuration MUST be able to hold menus, each with a name that is unique in the site, and entries in an order that the owner chooses.
- **FR-002**: An entry MUST be able to lead to each of these: the front page; a post, a page, or an item of a declared type; the archive of a term of any taxonomy; the listing of the posts or of a declared type; an address on the site, with a query and a section if wanted; and an address elsewhere.
- **FR-003**: Content MUST be named by its file and a term by its taxonomy and path, never by their addresses, so that a menu stays right when an address changes.
- **FR-004**: An entry MUST be able to have a label. Without one, it MUST have the title of the item, the name of the term, the name of the type, or, for the front page, the title of the site. An entry with an address or without a target MUST have a label.
- **FR-005**: An entry MUST be able to have no target, as a heading for those below it. One that has neither a target nor anything below it MUST be reported.
- **FR-006**: Entries MUST be able to have entries below them, to a depth of 5 levels.
- **FR-007**: Addresses MUST follow the rules for links in content: on the site, `https`, `http`, `mailto`, and `tel`. Anything else, and any user name or password, MUST be refused.
- **FR-008**: The limits MUST be: 32 menus, 500 entries in each, and 200 characters for a label. What exceeds them MUST be reported.

**What visitors get**

- **FR-009**: An entry whose target visitors do not see at the moment of the request MUST be left out, with everything below it. Nothing that a visitor gets, the order and number of other entries aside, may tell of it.
- **FR-010**: An entry MUST appear and vanish with its target by itself: when its moment comes, and with every change of content that the server takes over.
- **FR-011**: A heading without a target MUST be left out when nothing below it is shown.
- **FR-012**: A term's archive, a listing, and an address on the site MUST be shown as entries whenever visitors can open them, also when they have no items yet. An address on the site is kept as written and not checked, as in content.
- **FR-013**: For each page, the entry that leads to it MUST be marked as the current one, and those above it as containing it. Every page of a listing or archive MUST count as that listing or archive. A post MUST NOT mark the categories that it is in as current. An entry with a section, such as `/about/#team`, MUST NOT be marked, as it leads to a part of a page; one with a query MUST be marked only for a request with the same query.
- **FR-014**: The same commit and moment MUST always give the same menus, on every platform and for every visitor, but for what plugins propose.

**Locations**

- **FR-015**: A theme MUST be able to declare up to 16 locations, each with a name for the configuration and a description for people. Owners MUST be able to see both when they check, install, or list a theme.
- **FR-016**: The site configuration MUST be able to assign to each location one menu. One menu MAY be assigned to several locations. The assignment MUST stay when the site changes its theme.
- **FR-017**: Every template of a theme MUST be able to show the menu of each declared location, without code in the theme and without a further capability, as a menu has only what every visitor may see. A template MUST be able to show every level without repeating its markup for each, by a loop that calls itself, which the template language (feature 23) gets for this. It MUST get for each entry its label, its address if it has one, whether it is current or contains the current one, and the entries below it.
- **FR-018**: Labels MUST be escaped like every text, and addresses MUST be safe where a template puts them into a link.
- **FR-019**: A template that shows a location that its theme does not declare MUST be reported to the author when the theme is checked.
- **FR-020**: A child theme MUST have its parent's locations, MUST be able to add its own, and MUST be able to describe a parent's location anew. It MUST NOT take one away.
- **FR-021**: The code of a theme MUST be able to see which locations have a menu, and to look at what is in them, so that it can answer accordingly. The first needs no capability; looking inside needs the one for reading content, as every lookup.
- **FR-022**: A theme that was made before this feature MUST work as before.

**The default theme**

- **FR-023**: The default theme MUST have the locations *primary*, in the header, and *footer*. All of it MUST meet WCAG 2.2 AA, work by keyboard, touch, and without scripts, and be usable from a width of 320 pixels.
- **FR-024**: Without a menu for *primary*, the header of the default theme MUST have no navigation, as now, unless a plugin's entries are accepted for it.
- **FR-025**: Without a menu for *footer*, the footer MUST have the links that it has now. With one, the menu MUST take their place. Entries of plugins alone MUST NOT take their place, but come after them.
- **FR-026**: A new project for a theme MUST show both locations in the same way, and a child of the default theme MUST be able to change each menu by a small partial of its own.

**Beyond the theme**

- **FR-027**: Built-in pages, which visitors get without a theme and while it fails, MUST show the menu that the site assigned to the location named *primary*, as a plain nested list with every rule of *What visitors get*, whether or not the active theme has a location of that name. Without such an assignment they MUST be as before.

**Plugins**

- **FR-028**: A plugin that the site grants to propose changes to answers MUST be able to propose entries for the start or the end of a location, for every page or under the conditions that other insertions have. An entry MUST have a label and an address by the rules of FR-007, or entries below it, within the depth of FR-006. It MUST propose them before the page is made; after that they MUST be refused as too late, as the menu is on the page by then.
- **FR-034**: Such entries MUST only add. A plugin MUST NOT change, move, or remove an entry of the owner or of another plugin, and MUST NOT be told of an entry that visitors do not see.
- **FR-035**: A theme MUST be able to refuse entries of plugins, and accepts them if it says nothing, as with other proposals. A child theme MUST be able to say otherwise than its parent.
- **FR-036**: Entries of several plugins MUST come in the order of the plugins. A plugin MUST be able to propose at most 20 entries for one page. What exceeds this or breaks a rule MUST be refused to the plugin at once, with the reason.
- **FR-037**: When a plugin fails or its entry is refused, the page MUST have the menu without it. Built-in pages MUST ignore proposals, as before.
- **FR-038**: Templates MUST get accepted entries as part of the menu, so that a theme needs nothing for them. Administrators and authors MUST be able to see which plugin an entry is from and what became of it, as for every proposal, and tests of plugins and themes MUST be able to expect it.

**Checks**

- **FR-029**: `whisper validate` MUST report, at the entry's place, a target that does not exist, a location that is assigned twice, an assignment of a menu that does not exist, and everything that breaks a rule above; and it MUST say what to do.
- **FR-030**: It MUST tell, without calling the site invalid, of an entry that visitors do not see at the moment and why, of a menu that no location of the active theme shows, and of an assigned location that the active theme does not have; for *primary*, that only the built-in pages show it then.
- **FR-031**: A server MUST start and answer when a target does not exist, without that entry, and MUST warn once with its place.
- **FR-032**: Owners MUST be able to have a menu shown on the command line as visitors would see it at a given moment, with what is left out and why.
- **FR-033**: The documentation MUST explain menus to owners, with an example that tests run; locations to authors of themes; and to those who come from WordPress what is different.

### Key Entities

- **Menu**: a name, unique in the site, and entries in order.
- **Entry**: a label or none, a target or none, and entries below it.
- **Target**: the front page, an item, a term's archive, a listing, or an address.
- **Location**: a name and a description, declared by a theme.
- **Assignment**: which menu a location shows; kept by the site, not by the theme.
- **Proposed entry**: an entry that a plugin suggests for one page: a location, its start or end, a label, an address, and entries below it.
- **Shown menu**: what a page gets at a moment: the entries that visitors see and those accepted of plugins, with labels, addresses, and marks for the current page.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner who has never seen a menu of WhisperCMS gives a site with the default theme a menu of five entries, two of them below another, in under 10 minutes, by the guide alone.
- **SC-002**: After any change of slug, parent, title, date, or permalink settings, every entry for content or a term leads to its target with status 200 and no redirect, and no menu was edited.
- **SC-003**: For every hidden or missing target, everything that visitors get, on every page kind, is the same as if the menu did not have the entry.
- **SC-004**: In 10,000 random menus with random content and moments, what is shown is what a plain reading of the rules gives.
- **SC-005**: A site of any size whose menus and listings reach every visible item can be browsed from the front page to each of them by links alone.
- **SC-006**: Every page kind of the default theme with menus of three levels passes the accessibility checks, with no finding, in light and in dark, at 320 and at 1,280 pixels.
- **SC-007**: With a menu of 100 entries in both locations, 95 % of pages are answered within 50 ms, for 50 visitors at once.
- **SC-008**: A site without menus answers and starts as fast as before, within the tolerance of the benchmarks.
- **SC-009**: Changing the theme and changing back alters no menu and no assignment.
- **SC-010**: In every combination of plugins that propose, are refused, or fail, each entry of the owner that visitors may see is on the page once, in the owner's order.
- **SC-011**: While a theme fails, visitors reach from every built-in page each target that the menu for *primary* has.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: visitors find their way, and owners decide it. Safety: hidden content stays hidden (FR-009), and addresses and labels cannot carry scripts (FR-007, FR-018). Performance: SC-007 and SC-008.
- **Platforms**: the server, and the tools of owners and authors, on macOS, Windows, and Linux.
- **Core or extension**: core. Menus are part of what WordPress has in its core, themes and widgets (35) build on them, and only the host knows what visitors may see. How a menu looks is the theme's alone.
- **Offline behavior**: everything here works without a network. Addresses elsewhere are not visited.
- **Extensions, agents, and models**: no change proposals and no model. Plugins only propose, the theme decides (IX.6), and the owner grants or withholds the right (FR-028, FR-035).
- **Git (X)**: menus are site configuration, in a readable file, versioned, signed, and checked against a schema.
- **Determinism (XI)**: an owner's menus depend only on the commit and the moment (FR-014). A change of a menu is a change of configuration; a change of what it leads to is one of content.
- **Quality targets affected**: request latency, startup time, determinism, error transparency, extension API, and accessibility of the default theme.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| Menus of *Appearance → Menus*, in the database | Menus in the site's configuration, in Git |
| `register_nav_menus()` | Locations that the theme declares |
| `wp_nav_menu()` with a location | The menu of the location, in every template; the template writes the markup |
| Entries for posts, pages, types, categories, tags, and custom links | The same, and also for the front page and for listings |
| An entry keeps its page when the address changes | The same (FR-003) |
| A custom link `#` as a heading | An entry without a target |
| `current-menu-item`, `current-menu-ancestor` | The entry says whether it is current or contains the current one |
| *Automatically add new top-level pages* | No: a menu has what its owner wrote |
| CSS classes, link relationship, and *open in a new tab* for each entry | No: the look is the theme's |
| `wp_nav_menu_items` and other filters, which can change everything | Plugins propose entries for the start or the end, and the theme accepts them (FR-028) |

## Assumptions

- Menus are in `site.toml`, like every other choice for the site. So those whom the policy lets change that file can change menus, as in WordPress, where editing menus is for administrators.
- A menu is changed by a commit and a restart until servers take over configuration by themselves (40). Titles, addresses, and visibility follow the content.
- An entry that is left out takes those below it with it, as they are part of its group. An owner who wants them kept gives the group a label and no target.
- Plugins never learn who a visitor is (feature 26). So one can add a link *Cart*, but not the number of things in it; only a script that the site grants could show that, in the browser.
- The right to propose is the one of feature 26, not a new one. An owner who trusts a plugin with HTML on every page trusts it with a link.
- WhisperCMS has one language for each site. Menus for several languages are out of scope (constitution, *Out of core scope*).
- Editing menus in an admin client comes with the customizer (54), menus as widgets with 35, and the import from WordPress with 71.
- The default theme gets a new version, and the project's owner signs it again. Its children keep working: no template, block, or asset that it has now goes away.
- Pictures, descriptions, and other details of entries are not part of this feature, and can be added later without changing menus made for it.
