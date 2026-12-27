# Feature Specification: Default Theme and Template Hierarchy

**Feature Branch**: `032-default-theme`

**Created**: 2026-12-25

**Status**: Approved

**Input**: User description: "Feature 32. Default theme and template hierarchy — Ship a first-party default theme. It implements the WordPress-equivalent template hierarchy: front page (latest posts or a static page); single post and page; category, tag, custom taxonomy, author, and date archives; pagination; search results and the 404 page. It links the feeds, meets WCAG 2.2 AA, and doubles as the theme starter template in the SDK."

**Terms**: *Visible* and *moment* are those of feature 11; *listing*, *archive*, and *address* are those of feature 14; a *theme*, a *template*, a *page kind*, and a *built-in page* are those of feature 25; *publisher* and *signature* are those of feature 20. The *default theme* is the one that the WhisperCMS project makes. The *front page* is what is at the site's home address. The *posts page* is where the latest posts are when the front page is something else. The *template hierarchy* is the order in which a page looks for its template, from the most specific name to the most general. The *starter* is the project that `whisper extension new` makes.

## Clarifications

### Session 2026-12-25

- Q: How does the default theme get onto a site? → A: With every new site. `whisper init` puts it into the repository, names it, and trusts its publisher, unless told not to; one command adds it to a site that exists.
- Q: Can an editor choose a template for a single post or page? → A: Yes, as in WordPress: in the file of the item, from those that the theme offers.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A new site looks finished (Priority: P1)

An owner has a new site and has written three posts and a page. They have no designer and write no code. They want to show it to somebody today.

**Why this priority**: This is the feature. Until now a site without a theme of its own has only the plain built-in pages.

**Independent Test**: Take a site with content of every kind, use the default theme by the guide alone, and visit every kind of address on a phone and on a wide screen.

**Acceptance Scenarios**:

1. **Given** a site with the default theme, **When** a visitor opens the front page, a post, a page, an item of a declared type, the archive of a category, a tag, a custom taxonomy, an author, or a date, the listing of a type, a search, or an address where nothing is, **Then** each has a page made for it, with a heading that says what it is.
2. **Given** any of these pages, **When** it is opened on a phone or a wide screen, in light or dark, **Then** everything can be read and used without scrolling sideways.
3. **Given** an owner without knowledge of programming, **When** they follow the guide, **Then** their site has the default theme without any tool but `whisper` and Git.
4. **Given** a site on the default theme, **When** the theme fails or is taken away, **Then** visitors get the built-in pages, as with every theme.

5. **Given** somebody who makes a new site, **When** the command has ended, **Then** the site has the default theme, and they were told which files name it, trust its publisher, and grant what it needs.
6. **Given** somebody who wants none, **When** they say so to the command, **Then** the new site has no theme and trusts no publisher.
7. **Given** a site that exists, **When** its owner runs one command, **Then** it has the default theme after their next signed commit. **And** if it names another theme, that stays in use, and the command says which line changes it.

---

### User Story 2 - The owner chooses the front page (Priority: P1)

A sailing school wants visitors to land on a page that says what it offers. Its news is a page further.

**Why this priority**: The feature names it, and most sites that are not blogs need it. No theme can do it alone, as what is at an address is decided by the site.

**Independent Test**: Name a page as the front page and another as the posts page. Visit the home address, the posts page, its second page, the old addresses of both, and the feed, with the default theme, another theme, and none.

**Acceptance Scenarios**:

1. **Given** no choice, **When** a visitor opens the home address, **Then** they see the latest posts.
2. **Given** a page named as the front page, **When** a visitor opens the home address, **Then** they see that page, and its own address leads there.
3. **Given** a page named as the posts page too, **When** a visitor opens its address, **Then** they see the latest posts under the title of that page, with all further pages.
4. **Given** a front page and no posts page, **When** a visitor looks for posts, **Then** the archives, search, and feeds still have them, and nothing on the site leads to a listing that is not there.
5. **Given** a front page that visitors may not see at the moment, **When** a visitor opens the home address, **Then** they see the latest posts, as if no page had been named, and nothing tells of the hidden page.
6. **Given** a new site without a visible post, **When** a visitor opens the home address, **Then** they find the front page saying that there is nothing yet, not an error.
7. **Given** a setting that names a page that does not exist, or the same page twice, **When** the site is validated, **Then** the mistake is reported at its place.

---

### User Story 3 - Another look for one part, by adding a file (Priority: P1)

An author builds a theme from the starter. The category *News* should look unlike the others, and so should one page. In WordPress they would add `category-news.php` and `page-contact.php`.

**Why this priority**: The hierarchy is what the feature is named after, and what authors who come from WordPress know. Child themes (33) build on it.

**Independent Test**: In a new starter project, add and remove one template for each step of the table in *Template hierarchy*, without touching code. Ask each time which template shows the page.

**Acceptance Scenarios**:

1. **Given** a theme from the starter, **When** its author adds a template with a more specific name, **Then** the pages with that name use it, and no others change, without a line of code.
2. **Given** several templates that fit a page, **When** it is shown, **Then** the most specific one is used, always in the order of the table.
3. **Given** only the most general template, **When** any page is shown, **Then** that one shows it.
4. **Given** a template whose name can fit nothing, such as that of a category with a spelling mistake in its first part, **When** the theme is built or checked, **Then** its author is told.
5. **Given** any page, **When** its author asks why it looks as it does, **Then** they can see which names were tried and which template was used.

6. **Given** a theme that offers a template *wide*, **When** an editor names it in the file of a post, a page, or an item of a declared type, **Then** that item is shown with it, before every name of the table.
7. **Given** an item that names a template that the active theme does not offer, **When** the site is validated, **Then** the editor is told at its place which there are, **And** when it is served anyway, such as after a change of theme, the names of the table decide.

---

### User Story 4 - Everybody can use the site (Priority: P1)

A visitor reads with a screen reader. Another one uses only the keyboard, a third has enlarged the text to 200 %, and a fourth becomes ill from moving pictures.

**Why this priority**: The constitution and the feature demand WCAG 2.2 AA, and every theme that starts from this one inherits what it does well or badly.

**Independent Test**: Check every page kind in light and dark with an automated checker, then by hand with the keyboard alone, at 320 pixels wide, at 200 % text size, and with two screen readers.

**Acceptance Scenarios**:

1. **Given** any page, **When** a visitor uses only the keyboard, **Then** they can skip to the content, reach everything in a sensible order, and always see where they are.
2. **Given** any page, **When** a screen reader reads it, **Then** its parts, headings, links, forms, and the language are named, and links that look the same can be told apart.
3. **Given** a visitor without scripts, **When** they use the site, **Then** everything works but the switch between light and dark, which is then not shown.
4. **Given** a device that asks for light, dark, more contrast, or less movement, **When** a page is shown, **Then** it follows.

---

### User Story 5 - Find more of the site (Priority: P2)

A visitor has read a post and wants more: the next one, others on the same subject, others by the same author, or news when there is any.

**Why this priority**: The pages of the first story are of use without it, but a visitor would stop at the first.

**Independent Test**: Start at any post and reach every other visible item and a feed by links alone.

**Acceptance Scenarios**:

1. **Given** a listing or an archive with more than one page, **When** a visitor is on any of them, **Then** they can go to the one before, the one after, the first, and the last, and see where they are.
2. **Given** a post, **When** a visitor has read it, **Then** links lead to its categories, tags, and terms of custom taxonomies, its author, and the posts before and after it.
3. **Given** a page below another, **When** a visitor opens it, **Then** links lead to the pages above it.
4. **Given** a site with feeds, **When** a visitor looks at a front page that shows the posts, an archive, or a listing, **Then** they see a link to its feed. Programs find the site's feed on every page, also on a fixed page at the front.
5. **Given** a site without a search or without feeds, **When** any page is shown, **Then** nothing leads to them.
6. **Given** an address where nothing is, **When** a visitor opens it, **Then** they are told so in plain words, with a search and a link to the front page.

---

### User Story 6 - Start a theme from the default one (Priority: P2)

An author wants to make a theme. They run the command for a new theme, and what they get is the default theme itself: complete, tested, and theirs to change.

**Why this priority**: It is what keeps the starter and the default theme from drifting apart. The starter exists already, so this improves it.

**Independent Test**: Make a new theme project in each language, build it, and compare its pages with those of the default theme.

**Acceptance Scenarios**:

1. **Given** a new theme project in either language, **When** it is built unchanged, **Then** its pages are those of the default theme, apart from its name.
2. **Given** the new project, **When** its tests are run, **Then** they pass, and ask for every page kind and every step of the hierarchy.
3. **Given** a change of the default theme, **When** it is not made in the starter, or the reverse, **Then** the project's own checks fail.

### Edge Cases

- A title of 200 characters without a space, a post without a title picture, a term without a description, 100 tags on one post: the page stays within the screen.
- Wide tables, long lines of code, and large pictures in a text: they scroll or shrink by themselves, and the page does not scroll sideways.
- Texts from right to left, and a site whose language is not that of the theme's own words.
- An item, term, or author whose name equals a word that the hierarchy uses, such as a category `archive`: it fits only names made for it.
- Two terms with the same slug below different parents: a template named after the slug fits both, and one with the whole path fits one.
- Slugs in other scripts: a template's file name has only ASCII letters, so it has the slug as domain names write it, `xn--…`. A command shows the names for a page. Slugs have no capitals, so a template whose name has some after a step's word never fits, and is reported.
- The page named as the front page has pages below it, or is itself below another: their addresses do not change.
- The front page is named and then renamed, moved, or deleted: validation reports it.
- The posts page has a text of its own: it stands above the posts on the first page only.
- A second page of the front page when that is a static page: nothing is there.
- A page number beyond the last: not found, as before.
- A status that a plugin proposed, such as 410: the page says that the content is gone, not that it is missing.
- A site without `read-content` or other grants for the theme: what needs them is left out, and the page is whole.
- The site is at an address with a path, such as `https://example.com/blog/`: every link stays below it.

## Requirements *(mandatory)*

### Functional Requirements

**The default theme**

- **FR-001**: The WhisperCMS project MUST make a theme that has a page for every page kind of a site: the front page, post, page, item of a declared type, listing of a declared type, archive of categories, tags, each custom taxonomy, authors, and dates, search, and *not found*.
- **FR-002**: It MUST be an extension like any other: signed, in the sandbox, with only the capabilities that its manifest requests and the site grants, and without any way that other themes do not have.
- **FR-003**: An owner MUST be able to use it with `whisper` and Git alone, without a network and without the tools of an author, on every platform where a server runs.
- **FR-004**: Every version of the theme MUST belong to the site that uses it: a new `whisper` MUST NOT change how a site looks until its owner takes the new version. The guide MUST say how.
- **FR-032**: A new site MUST have the default theme: its package in the repository, its name in the site configuration, its publisher and that publisher's key among the trusted ones, and the grants that it needs. The command MUST name each, and MUST have an option that leaves all of them out.
- **FR-033**: One command MUST add the same to a site that exists, or bring its default theme to the version that `whisper` has. It MUST change only files of the working copy, for the owner to review, sign, and commit, and MUST NOT overwrite a package that was changed. If the site names another theme, that stays, and the command MUST say which line changes it.
- **FR-034**: Trust in the publisher MUST be what it is for others: written in the policy, taken back by deleting it, and never assumed by a server.
- **FR-005**: Every page MUST show the site's title with a link to the front page, a search where the site has one, and a footer. A listing MUST show for each item its title, date, author, and excerpt; an item its title, date, author, picture, text, and terms, as far as it has them.
- **FR-006**: Every page MUST work at every width from 320 pixels, follow the device's light or dark mode with a switch that the browser remembers, print legibly, and load nothing from another site.
- **FR-007**: Everything but the switch between light and dark MUST work without scripts.
- **FR-008**: The theme MUST show items of declared types and terms of custom taxonomies of any site without being changed for them.

**The front page**

- **FR-009**: The site configuration MUST be able to name a page as the front page and another as the posts page. Without a choice the latest posts are the front page.
- **FR-010**: What is at the home address, at the posts page, and at the former address of a front page MUST be decided by the site, for every theme and for the built-in pages alike. The named page's own address MUST lead to the home address for good.
- **FR-011**: The posts page MUST be at the address of the page that is named for it, with its further pages below that, and links and automatic redirects MUST know the listing there.
- **FR-012**: The home address MUST be found also when there is no visible post.
- **FR-013**: When the named page is hidden at the moment of the request, the answer MUST be the same, byte for byte, as when no page is named, but for what the visible posts page says.
- **FR-014**: Validation MUST report a named page that does not exist, one page named for both, and a posts page without a front page, at the setting's place, and MUST warn of a named page that visitors do not see.
- **FR-015**: A theme MUST be able to tell the front page from other pages, and the posts page from other listings. A theme made before this feature MUST keep working.

**The template hierarchy**

- **FR-016**: A page MUST be shown by the first template that the theme has, in the order of the table in *Template hierarchy*.
- **FR-017**: Adding, renaming, or deleting such a template MUST take effect without a change of code, in every theme that uses the hierarchy. A theme MUST still be able to choose a template itself for a route, as before.
- **FR-035**: A theme MUST be able to offer templates for single items, each with a name for editors and the kinds that it is for. An item of any kind MUST be able to name one, which then comes first.
- **FR-036**: Validation MUST report a named template that the active theme does not offer or that is not for this kind, with those that are, as a warning. Serving MUST go on with the names of the table. Without an active theme it MUST NOT be looked at.
- **FR-037**: The default theme MUST offer at least one such template, for pages without a heading and details around their text, as a landing page needs.
- **FR-018**: The same theme, commit, and request MUST always choose the same template, on every platform.
- **FR-019**: Building or checking a theme MUST report a template whose name looks like a step of the hierarchy and can never fit, and a theme that uses the hierarchy and lacks its last step.
- **FR-020**: An author MUST be able to see, for any page of their test site, the names that were tried and the template that was used. A visitor MUST NOT.
- **FR-021**: Looking for a template MUST NOT read a file while a request is answered, and names from content MUST NOT reach any file outside the theme's templates.

**Getting around**

- **FR-022**: Lists of more than one page MUST have links to the first, previous, next, and last page, and say which page of how many this is. Archives of terms with a parent and pages below others MUST link what is above them.
- **FR-023**: A post MUST have links to the posts published before and after it that visitors see. Themes MUST be able to know them without looking through a listing.
- **FR-024**: Where the site has feeds, every page MUST name them for programs, and a front page that shows the posts, archives, and listings MUST show a link to theirs. A fixed page at the front has no feed of its own, and shows no link. Where it has none, there MUST be no link.
- **FR-025**: The page for *not found* MUST have the status 404, or the one that a plugin proposed, and offer the search and the front page.

**For everybody**

- **FR-026**: Every page of the theme MUST meet WCAG 2.2 at level AA, in light and in dark, with the content of the test site. The merge gates MUST check by machine what a machine can check, and the guide MUST list what was checked by hand, when, and with what.
- **FR-027**: Pages MUST name their language, that of the site. The theme's own words are English; where the site has another language, they MUST be marked as English, and an author MUST find all of them in one place.
- **FR-028**: Colours MUST have the contrast that WCAG asks for in both modes, nothing MUST move by itself, and a device that asks for more contrast MUST get it.

**The starter**

- **FR-029**: The project that `whisper extension new` makes for a theme MUST be the default theme, in both languages, with its tests. A check MUST fail when they differ in more than their name and publisher.
- **FR-030**: The pages that the theme shows MUST be the same in both languages, byte for byte.
- **FR-031**: The guides MUST explain the default theme to owners, and the hierarchy to authors, with the table, the names from WordPress, and an example that tests run. A person who changed the former starter MUST find what is new.

### Template hierarchy

For each page, the names from left to right; the first that the theme has is used. For an item, the template that its file names comes before all of them, but after `front-page`. `<…>` stands for a slug or a name. `<path>` is only for a term below others: its whole path, as folders, such as `category-guides/boats`.

| What is shown | Names |
| ------------- | ----- |
| The front page, a static page | `front-page`, then those of the page |
| The front page, latest posts | `front-page`, `home`, `index` |
| The posts page | `home`, `index` |
| A post | `single-post-<slug>`, `single-post`, `single`, `singular`, `index` |
| An item of a declared type | `single-<type>-<slug>`, `single-<type>`, `single`, `singular`, `index` |
| A page | `page-<slug>`, `page`, `singular`, `index` |
| A category | `category-<path>`, `category-<slug>`, `category`, `archive`, `index` |
| A tag | `tag-<path>`, `tag-<slug>`, `tag`, `archive`, `index` |
| A term of a custom taxonomy | `taxonomy-<taxonomy>-<path>`, `taxonomy-<taxonomy>-<slug>`, `taxonomy-<taxonomy>`, `taxonomy`, `archive`, `index` |
| An author | `author-<name>`, `author`, `archive`, `index` |
| A year, a month, a day | `date`, `archive`, `index` |
| The listing of a declared type | `archive-<type>`, `archive`, `index` |
| A search | `search`, `index` |
| Not found | `404`, `index` |

### Key Entities

- **Default theme**: the theme of the WhisperCMS project, a signed package with its versions.
- **Offered template**: a template of the theme that an editor may choose for a single item, with its name and its kinds.
- **Front page setting**: the page at the home address, and the page at whose address the latest posts are.
- **Template hierarchy**: for each page, the ordered names of the templates that may show it.
- **Neighbours**: the visible posts before and after a post.
- **Starter**: the source of the default theme under another name.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Somebody who has never used WhisperCMS gets from a site with content to the same site with the default theme in under 5 minutes, by the guide alone.
- **SC-002**: On a site with 10,000 posts of 10 KB, 95 % of the pages of the default theme are answered in under 50 milliseconds with 50 visitors at once, on the machine of the other timing checks.
- **SC-003**: For every page kind, in light and in dark, at 320 and 1,280 pixels, an automated checker of WCAG 2.2 AA reports nothing, and the check by hand finds nothing open.
- **SC-004**: The front page of the test site, without the site's pictures, is under 50 KB with everything that it loads.
- **SC-005**: An author who knows WordPress gives one category another look in under 5 minutes, without a line of code.
- **SC-006**: In 10,000 random sites, themes, and requests, the template that is used is the one that a plain reading of the table gives.
- **SC-007**: From the front page of the test site, every visible item is reached by links alone. This holds for any site with at most 20 pages at the top whose posts have a listing, until menus (34) come.
- **SC-008**: For every hidden item, one that is named as the front page and the neighbour of a post among them, everything that visitors see is the same as if it did not exist.
- **SC-009**: Every page of the default theme is the same, byte for byte, from the Rust and the AssemblyScript starter, and on every platform.
- **SC-010**: A site that names no front page and has another theme answers as fast, and starts as fast, as before, within the tolerance of the benchmarks.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX first: a site looks finished, and everybody can use it. Safety: the project's own theme gets no trust that others lack (FR-002), and hidden items stay hidden (FR-013). Performance has its target (SC-002). DX: the hierarchy works by names, and the starter is the real thing.
- **Platforms**: the server and the tools of authors on macOS, Windows, and Linux. Previews in admin clients (48) will show the same theme.
- **Core or extension**: both. What is at the home address and the neighbours of a post are the core's, as every theme and the built-in pages need them. How a site looks is the theme's, an extension.
- **Offline behavior**: everything here works without a network. Pages load nothing from elsewhere.
- **Extensions, agents, and models**: a theme with the capability `read-content` at most. No change proposals and no model.
- **Determinism (XI)**: the template depends only on the theme, the commit, and the request (FR-018), and the theme only on the site's commit (FR-004).
- **Quality targets affected**: accessibility, request latency, startup time, determinism, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| A default theme such as *Twenty Twenty-Five* | The default theme |
| *Your homepage displays*: latest posts or a static page, and the posts page | The front page setting; to be edited in the admin client with 55 |
| The template hierarchy | The same steps and names, see the table |
| *Template* of a page or a post, `Template Name:` | The template that an item's file names, from those that the theme offers |
| `page-<id>.php`, `category-<id>.php`, `author-<id>.php` | None: WhisperCMS has no numbers for content |
| Attachment and embed templates, `privacy-policy.php` | None here: media has no pages (37, 51), and embeds are feature 75 |
| `single_template`, `template_include` filters | The theme's handler may choose a template itself |
| `the_posts_pagination()`, `the_post_navigation()` | The page links of listings, and the neighbours of a post |
| `is_front_page()`, `is_home()` | What a theme is told about the front page and the posts page |
| Editing templates in the block editor | None: templates are files of the theme |

## Assumptions

- The front page setting belongs to the site configuration, as `site.theme` does. It was foreseen for feature 55 (TD-28), which will edit it.
- The default theme has no settings yet. Colours, a logo, and a header come with the customizer (54), and a site that wants another look starts from the starter.
- Menus (34), regions with widgets (35), site icon and data for search engines (38), comments (62), and child themes (33) come with their features and extend this theme. Until 34 there is no menu; the header has the title and the search.
- The theme does not show declared custom fields, whose meaning only the site knows.
- Translating a theme's words is not part of this feature. FR-027 keeps them in one place for later.
- That a new site trusts the WhisperCMS project as a publisher changes the decision that a new site trusts nobody (AD-075), which the plan records. The rest of it stays: trust is a line in a signed commit.
- Every package must be signed, with no exception for the project's own (constitution IX.1 and IX.10). The project signs the default theme with a key of its own, whose private half is with the project's owner and never in the repository. Releases (78) will carry it; before the first release the guide says that versions may change.
- Checks by hand with screen readers and with people (SC-001, SC-003, SC-005) are done by the project owner, as in earlier features.
