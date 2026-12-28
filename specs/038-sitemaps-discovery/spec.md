# Feature Specification: Sitemaps, robots.txt, and Discovery Metadata

**Feature Branch**: `038-sitemaps-discovery`

**Created**: 2026-12-26

**Status**: Approved

**Input**: User description: "Feature 38. Sitemaps, robots.txt, and discovery metadata — Provide an XML sitemap, robots.txt, a site icon, and canonical and discovery metadata that themes render. These match what WordPress core provides." Extended by the user on 2026-12-26: plugins can read published content, and their code can filter the sitemap.

**Terms**: *Visible* and *moment* are those of feature 11; *listing*, *archive*, and *address* are those of feature 14; an *environment* is that of feature 02; a *theme*, a *template*, and a *built-in page* are those of feature 25; *proposal* and the *rules* by which a theme accepts them are those of feature 26; the *base address* is where the site is, as its configuration says. A *crawler* is a program that reads sites for a search engine or for something else. A *sitemap* is a list of a site's addresses for crawlers, in one file or in several with an index. The *public environment* is the one that search engines may list. *robots.txt* is the file at the top of a host that tells crawlers what they may read. The *site icon* is the small picture that browsers show in tabs, bookmarks, and on home screens. The *canonical address* of a page is the one address at which it wants to be known. A page is *kept out* of search engines if it tells them not to list it.

## Clarifications

### Session 2026-12-26

- Q: Are test copies of a site kept out of search engines? → A: Only one environment is public; all others are kept out automatically. The public one is `production`, or the only one if there is just one. A setting can name another. If there are several and none is clearly public, checking the site reports an error.
- Q: Can an author keep a single page out of search engines? → A: No, that is left to plugins, as in WordPress core.
- Q: What may themes and plugins change in the sitemap and in robots.txt? → A: They can add to these files and leave addresses out of the sitemap. WhisperCMS writes the files.

### Changes after the first approval, 2026-12-26

- Q: Can code of plugins look at each item, as with filters of WordPress? → A: Yes, in this feature and not later. Their code can filter the sitemap, and for this and for pages they can read more of an item than its type and address.
- Q: When is the sitemap written? → A: Only when something changes that it depends on, never because somebody asks for it. It is stored in the content index and not kept in memory.
- Approved with the plan on 2026-12-27: a failed filter is left out as a whole (FR-027); what extensions can add (FR-027); rules of extensions cannot shut out all crawlers (FR-036); rules for all crawlers hold for named ones (FR-011); `favicon.ico` only at the top of a host (FR-025); very long addresses are left out (FR-002).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Search engines find everything that is published (Priority: P1)

An owner publishes a site with a thousand posts. Old ones are many pages deep in the archives. A search engine still learns of each of them, and of a change to one, without the owner doing anything.

**Why this priority**: This is the reason for the feature. A page that nobody finds might as well not exist.

**Independent Test**: Serve a site with posts, pages, a declared type, terms, and authors, without any theme. Read the sitemap from the address that robots.txt names, and compare it with the addresses that visitors can open.

**Acceptance Scenarios**:

1. **Given** a site with published content, **When** a crawler reads robots.txt, **Then** it finds the address of the sitemap there.
2. **Given** the sitemap, **When** a crawler follows it, **Then** it finds the front page, each visible item, each listing, and each archive of a term or an author that has something in it, each once and at its canonical address.
3. **Given** an item, **When** a crawler reads its entry, **Then** the entry has the date of its last change, if the item has one.
4. **Given** a site with more addresses than one file may have, **When** a crawler reads the sitemap, **Then** it gets an index of several files that together have all of them.
5. **Given** a site that came from WordPress, **When** a crawler asks for `/wp-sitemap.xml`, **Then** it is led to the sitemap.

---

### User Story 2 - A sitemap never tells what visitors may not see (Priority: P1)

An editor has a draft about a merger, a private page, and a post scheduled for Monday. Even an address can give a secret away.

**Why this priority**: What a crawler has read cannot be taken back.

**Independent Test**: Compare the sitemap of a site with hidden items with that of the same site without them, before and after the moment of a scheduled post.

**Acceptance Scenarios**:

1. **Given** a draft, a private, or a not yet visible item, **When** a crawler reads any file of the sitemap, **Then** the answer is the same, byte for byte, as if the item did not exist.
2. **Given** a term or an author that has only hidden items, **When** a crawler reads the sitemap, **Then** neither is in it.
3. **Given** a scheduled post, **When** its moment comes, **Then** it is in the sitemap within a minute, without anything being done, and never before.

---

### User Story 3 - A site that search engines leave alone (Priority: P1)

An owner builds a new site in the open and does not want it listed before it is ready. Another has a test copy of the site, `staging`, on a server that anyone can reach.

**Why this priority**: WordPress has this as a setting, and a test copy that turns up in search results beside the real site harms both.

**Independent Test**: Turn search engines away, and read pages, feeds, media, robots.txt, and the address of the sitemap, with a theme, without one, and with one that fails.

**Acceptance Scenarios**:

1. **Given** a site that turns search engines away, **When** a crawler reads any answer of it, **Then** the answer tells it not to list this, whatever the theme does.
2. **Given** the same site, **When** a crawler asks for the sitemap, **Then** there is nothing, and robots.txt does not name one.
3. **Given** the same site, **When** a crawler reads robots.txt, **Then** it may read the pages, as otherwise it would never learn that it must not list them.
4. **Given** a site with the environments `production` and `staging`, **When** `staging` is served, **Then** it is kept out in the same way without any setting, and `production` is not.
5. **Given** a site with one environment, whatever its name, **When** it is served, **Then** search engines may list it.
6. **Given** a site whose setting names `live` as the public environment, **When** any other is served, `production` too, **Then** that one is kept out.
7. **Given** a site with several environments, none called `production`, and no setting, **When** the site is checked, **Then** the report has an error that names the environments and the setting to choose one.

---

### User Story 4 - One address for each page (Priority: P1)

A post is linked with tracking words behind its address, and the site can be reached by two names. Search engines should see one page, not five.

**Why this priority**: WordPress names the canonical address of each post. Without it, copies compete with the original.

**Independent Test**: Open an item, a listing, its second page, and an archive with extra words in the query, on the built-in pages and with the default theme.

**Acceptance Scenarios**:

1. **Given** an item, a listing, or an archive, **When** it is opened with any query, **Then** the page names its canonical address: complete, with the scheme and host of the base address, and without the query.
2. **Given** the second page of a listing, **When** it is opened, **Then** its canonical address is its own, not that of the first page.
3. **Given** the search page, an error page, or a page that a theme makes at an address of its own, **When** it is opened, **Then** it has no canonical address that WhisperCMS made up.
4. **Given** a plugin that proposes another canonical address, which the theme accepts, **When** the page is opened, **Then** it names only that one.

---

### User Story 5 - The site has an icon (Priority: P2)

An owner puts a square picture into `media/` and names it in the site's configuration. Their site is now easy to spot among twenty tabs.

**Why this priority**: WordPress has it, visitors see it, and it is small. No site depends on it.

**Independent Test**: Name an icon, and look at the tab of a browser, with the default theme and on the built-in pages. Name wrong ones and check the site.

**Acceptance Scenarios**:

1. **Given** a site with an icon, **When** any page is opened, **Then** browsers and telephones learn where it is.
2. **Given** the same site, **When** a program asks for `/favicon.ico`, as many do without reading a page, **Then** it is led to the icon.
3. **Given** an icon that is missing, no picture, not square, or too small, **When** the site is checked, **Then** the report says which it is and what is needed.
4. **Given** a site without an icon, **When** a page is opened, **Then** it says nothing about one.

---

### User Story 6 - A theme shows it, in one line (Priority: P2)

A theme's author wants all of this in the head of each page and does not want to know how search engines work.

**Why this priority**: Themes own the page. What they have to put together themselves, many get wrong or forget.

**Independent Test**: Add the line to a layout, and compare the head with that of the built-in pages. Then use the single values.

**Acceptance Scenarios**:

1. **Given** a theme, **When** its layout has the one documented line, **Then** each page has the canonical address, the icon, and the words for search engines that belong to it, and nothing where there is nothing to say.
2. **Given** a theme that wants to write them itself, **When** it uses the single values, **Then** it has each of them.
3. **Given** a theme that was made before this feature, **When** it is used unchanged, **Then** it works as before, and User Stories 1 to 3 hold all the same.

---

### User Story 7 - The owner says more to crawlers (Priority: P2)

An owner does not want a certain company's crawler on the site, and keeps another out of a folder of large files.

**Why this priority**: The defaults suit most sites. Who needs more has no other place for it, as robots.txt is one file.

**Independent Test**: Add rules, read robots.txt, and give it to a checker.

**Acceptance Scenarios**:

1. **Given** a site that says nothing about crawlers, **When** one reads robots.txt, **Then** it may read everything but the server's own addresses, `/_whisper/`.
2. **Given** rules in the site's configuration, **When** a crawler reads robots.txt, **Then** they are there, together with what WhisperCMS says itself.
3. **Given** a rule that is not valid, **When** the site is checked, **Then** it is reported with its place.

---

### User Story 8 - A plugin decides what the sitemap has (Priority: P1)

An SEO plugin leaves out every item that its author marked as `unlisted`, every post without a text of its own, and every tag with a single post. A theme adds its page at `/shop/`, which is not content.

**Why this priority**: WordPress lets plugins filter all of this, and SEO plugins are among the most used of all. A list of addresses that somebody has to keep by hand is no replacement.

**Independent Test**: A plugin that decides by a custom field, by the text, and by the number of posts of a term; a theme that adds an address; then the same ones failing or taken away.

**Acceptance Scenarios**:

1. **Given** a plugin with a filter, **When** the sitemap is written, **Then** the plugin is asked about each entry, knows of an item what visitors can know, and decides whether it stays.
2. **Given** a draft, a private, or a scheduled item, **When** the sitemap is written, **Then** no extension is asked about it or can find it.
3. **Given** a theme or a plugin that adds an address of the site, **When** a crawler reads the sitemap, **Then** it is there.
4. **Given** an extension whose filter fails or takes too long, or that is removed, **When** a crawler reads the sitemap, **Then** it is complete and valid without its part, and the log says why.
5. **Given** an extension that adds an address outside the site, a hidden item, or what the owner left out, **When** the sitemap is written, **Then** it is not there, and the log says why.
6. **Given** a filter that is slow, **When** visitors open pages meanwhile, **Then** they wait no longer than otherwise.

---

### User Story 9 - The sitemap is written once (Priority: P1)

Ten crawlers visit a site every day, and it changes once a week. The work is done once a week.

**Why this priority**: Work for each request costs the owner money and slows readers down, for a file that is the same each time.

**Independent Test**: Count how often files are written and filters are asked, with a thousand requests, a restart, and each sort of change.

**Acceptance Scenarios**:

1. **Given** a site that does not change, **When** crawlers ask a thousand times, **Then** nothing is written and no extension is asked.
2. **Given** a server that is restarted without a change, **When** it answers, **Then** it has the sitemap from before.
3. **Given** a change of content, of configuration, of an extension or its settings, or a scheduled post whose moment comes, **When** it is in force, **Then** the sitemap is written anew, once.
4. **Given** a site whose content was changed, **When** a crawler asks before the new sitemap is ready, **Then** it is told to come again shortly, and never gets the one from before the change.

---

### User Story 10 - A plugin knows the content of a page (Priority: P1)

An SEO plugin gives each page a description for search results and a preview for social networks, made of the item's title, summary, author, and picture. For posts that an author marked, it asks search engines to stay away.

**Why this priority**: Of 30 of the most used plugins for WordPress, the SEO plugins, the shop, and those for fields and forms read the content of items. With only the type and the address, none of them can be made.

**Independent Test**: The plugin of the guide, in both languages, on items with and without each value, and next to drafts.

**Acceptance Scenarios**:

1. **Given** a plugin that may read content, **When** a visitor opens an item, **Then** the plugin can know its title, summary, plain text, author, dates, terms, custom fields, and picture before it proposes something for the page.
2. **Given** the same plugin, **When** it looks for other published items by address, type, term, author, date, field, or words, **Then** it finds what a theme finds.
3. **Given** an endpoint of a plugin, **When** it is called, **Then** it can read published content in the same way.
4. **Given** a site that does not grant this, **When** the plugin asks, **Then** it is told so, and everything else of it works.
5. **Given** a plugin from before this feature, **When** it is used unchanged, **Then** it gets what it got before.

---

### User Story 11 - Extensions add rules for crawlers (Priority: P3)

A plugin knows the crawlers that collect texts for AI and keeps them out.

**Why this priority**: A known sort of plugin, and small. robots.txt is useful without it.

**Independent Test**: A plugin with rules, then one with rules that take something away.

**Acceptance Scenarios**:

1. **Given** a plugin with rules for crawlers, **When** one reads robots.txt, **Then** they are there.
2. **Given** a rule that is not valid, or that takes away what the owner or WhisperCMS says, **When** robots.txt is written, **Then** it is not there, and the report on the site says why.

### Edge Cases

- **A single page that should not be listed**, such as a page of thanks after a form, is the work of a plugin, as with WordPress: its code leaves the item out of the sitemap (FR-027) and proposes the words for search engines for the page (feature 26), both by the same custom field if it likes. WhisperCMS has no field of its own for it.
- **A setting that names an environment that the site does not have** is an error too.
- **A public environment whose owner turned search engines away** is kept out like the others: the setting for the site wins.
- **A base address with a path**, such as `https://example.com/blog/`: crawlers read only the robots.txt at the top of the host, which is not this site's. The sitemap is below the base address. Checking the site says that the host's own robots.txt should name it, and gives the line.
- **Other host names that lead to the site**: their robots.txt leads to that of the base address, as their pages do.
- **The page of a front page or of the posts page** is in the sitemap once, at the address it is shown at.
- **Further pages of listings and archives** are not in the sitemap: their items are.
- **An item at an address outside the site**: every address in the sitemap is below the base address.
- **An item without a date** has an entry without a date.
- **An item whose terms, theme, or neighbours changed** keeps the date that its author gave: a date that changes without the text makes search engines distrust all of them.
- **A site without visible content** has a sitemap with its front page.
- **Content, a redirect, or a theme's own address at `/sitemap.xml` or `/robots.txt`**: checking the site reports it, as for feeds.
- **A file `robots.txt` or `favicon.ico` in `media/`** has its address below `/media/` as before and means nothing here.
- **The sitemap is not ready**, after a start with changed content or while filters run for the first time: pages, media, and robots.txt are answered already; the sitemap answers that it is not available yet and when to come again.
- **The moment of a scheduled post passes while the server is down**: the sitemap is written after the start.
- **A new sitemap cannot be stored**, as the disk is full: the one from before stays if only a moment passed. The log says so, and it is tried again.
- **A filter that gives another answer each time**: its answer is used as it was when the sitemap was written.
- **A filter that leaves everything out**: the front page stays. The log says how many entries each extension left out.
- **Two extensions**: an entry stays only if none leaves it out.
- **A sitemap that changes while a crawler reads its files**: each file is right at the moment it is read. An item may then be in two or in none until the next visit.
- **A page number that does not exist** in the sitemap: there is nothing.
- **A server that starts or fails**: crawlers take an error on robots.txt as "read nothing". It is therefore answered as soon as the server answers at all, and does not depend on the index or on any extension.
- **Limits for each visitor** hold for crawlers too.
- **Search pages** are kept out already (feature 30), and stay so.
- **An icon from a library** (feature 37) is possible. Its size cannot be checked without a network, so it is not.

## Requirements *(mandatory)*

### Functional Requirements

**Sitemap**

- **FR-001**: Every site MUST have a sitemap at `sitemap.xml` below its base address, valid by the published protocol, unless the owner turned it off or turned search engines away.
- **FR-002**: It MUST have, each exactly once and at its canonical address: the front page, every visible item of every kind, every listing, and every archive of a term or an author that has a visible item. It MUST NOT have anything else of the site, such as archives of dates, further pages, searches, or feeds, unless an extension adds it. An address that is too long for the protocol (2,048 characters or more) MUST be left out, and the log MUST say so.
- **FR-003**: An item that visitors do not see yet MUST NOT change anything about the sitemap: not its entries, their number, their dates, or its version. An item whose moment has come MUST be in it within a minute.
- **FR-004**: The entry of an item MUST have the date of its last update, or that of its publication if it was never updated, or none if it has neither. Listings and archives MUST have none. The entries MUST NOT have the values that search engines are known to ignore (`priority`, `changefreq`).
- **FR-005**: When a site has more addresses than fit into one file, `sitemap.xml` MUST be an index of further files, each within the limits of the protocol.
- **FR-006**: The same content, configuration, extensions, and moment MUST give the same files, byte for byte, on every platform, whether the server ran all the time or was just started, as long as each filter gives the same answer to the same question.
- **FR-007**: A crawler that has the present version of a file MUST be told so without the content being sent.
- **FR-008**: The addresses that WordPress has for its sitemap (`wp-sitemap.xml` and the files below it) MUST lead to the sitemap.
- **FR-009**: The owner MUST be able to leave kinds, taxonomies, and authors out of the sitemap, and to turn it off.

**robots.txt**

- **FR-010**: A site at the top of its host MUST have a robots.txt that names the sitemap, if there is one, by its complete address, and asks crawlers to stay out of the server's own addresses.
- **FR-011**: The owner MUST be able to add rules for all crawlers or for named ones, as typed settings that are checked with the site. The rules for all crawlers MUST hold for named ones too, although the standard lets a named crawler ignore them. The owner MUST NOT be able to make the file invalid.
- **FR-012**: It MUST be answered without the index and without any extension being needed.
- **FR-013**: Its size MUST stay below what every crawler has to read (500 KiB).

**Kept out of search engines**

- **FR-014**: The owner MUST be able to turn search engines away from the whole site with one setting. Every answer of the server MUST then say so in a way that needs no theme, and there MUST be no sitemap. robots.txt MUST still let crawlers read, so that they learn of it.
- **FR-015**: Exactly one environment of a site MUST be public. It is the one that a setting names; without the setting, the one called `production`; or the only one if there is just one. Every other environment MUST be kept out of search engines automatically, in the way of FR-014. If a site has several environments and none is public by these rules, or the setting names one that does not exist, checking the site MUST report an error.
- **FR-016**: WhisperCMS MUST NOT have a setting for single items. A plugin MUST be able to keep one out, with FR-027 and the proposals of feature 26, and the guide for authors of plugins MUST show how.
- **FR-017**: The guide MUST say plainly that this is a request that honest crawlers follow, and no protection of anything secret.

**Metadata of pages**

- **FR-018**: Every item, listing, and archive, and each further page of these, MUST have a canonical address: complete, from the base address, without a query. Search pages, error pages, and pages at a theme's own addresses MUST have none, unless the theme gives one.
- **FR-019**: The built-in pages MUST name the canonical address and the icon, and allow large previews of pictures in search results, as WordPress does.
- **FR-020**: Templates MUST be able to show all of this with one documented line, and MUST have each value on its own too. Values MUST be escaped as every other value is.
- **FR-021**: The default theme and the starter theme MUST do so.
- **FR-022**: A page MUST NOT name two canonical addresses because a plugin proposed one: an accepted proposal takes the place of the one that WhisperCMS gave.
- **FR-023**: An unchanged theme from before this feature MUST work as before.

**Site icon**

- **FR-024**: The owner MUST be able to name one picture as the site's icon, by the references of feature 37. Checking the site MUST report a local one that is missing, is not a PNG, is not square, or has fewer than 512 pixels on a side.
- **FR-025**: Pages MUST name the icon for browsers and for the home screens of telephones, and `favicon.ico` MUST lead to it if the site is at the top of its host. Without an icon there MUST be nothing.
- **FR-026**: WhisperCMS MUST NOT make other sizes of the picture: that is the work of media providers. If the site has one for its local pictures, the icon's smaller sizes MUST be offered.

**Extensions and tools**

- **FR-027**: Code of themes and plugins MUST be able to filter the sitemap: it is asked about each entry before the sitemap is written, can leave it out, and can add addresses of the site, with a date if it knows one. It MUST be able to read, of the entry and of other published content, what FR-032 gives. WhisperCMS MUST write the files and MUST check each answer. Extensions MUST NOT be asked about hidden items, and MUST NOT be able to name one, to add an address outside the site, or to bring back what the owner left out. It can only add what visitors find there and what is not in the sitemap by itself, such as a page of the theme, an endpoint of a plugin, or an archive of a date. If an extension fails or takes too long, all of its decisions MUST be left out, also those from before, and it is asked again only when something changes (FR-030).
- **FR-028**: The commands that validate a site MUST report content, listings, redirects, and a theme's addresses that are in the way of these files. The command that resolves an address MUST know them.
- **FR-029**: The guides MUST explain all of this for owners, for authors of themes, and for authors of plugins. Both SDKs and the test files of extensions MUST offer it and decide as a server does. The guide MUST have a whole SEO plugin in both languages: descriptions, previews for social networks, and pages kept out by a custom field, also of the sitemap.

**When the sitemap is written**

- **FR-030**: The sitemap MUST be written when something changes that it depends on: content, configuration, extensions and their settings, or what visitors see at the moment. It MUST NOT be written, and no extension MUST be asked, because of a request or of a restart without a change. The former sitemap MUST NOT be sent once content, configuration, or extensions have changed.
- **FR-031**: The finished files MUST be stored beside the content index, in one of their own (changed by feature 39), and MUST NOT be kept in memory. They can be made again at any time, like the rest of the index. Writing them MUST NOT delay the start of the server or the pages of visitors.

**Published content for plugins**

- **FR-032**: A plugin that is granted it MUST be able to read published content while it handles a request before the answer is sent, answers at an endpoint, or filters the sitemap: the title, summary, plain text, author, dates, terms, custom fields, and media of the item that is shown, and other items, listings, and their numbers by the lookups that themes have.
- **FR-033**: It MUST find only what visitors see at that moment, and what is hidden MUST look like what does not exist. It MUST get the text of an item without markup, and MUST NOT be able to change content.
- **FR-034**: The owner MUST grant it, as they do for themes, and MUST be told what it allows. Without the grant the plugin MUST be told so when it asks.
- **FR-035**: Reading MUST be within the limits that hold for the work of plugins today. A plugin that does not read MUST cost no more than before.
- **FR-036**: Themes and plugins MUST be able to add rules to robots.txt. They declare them, as robots.txt does not wait for code (FR-012). The rules can only forbid, and MUST NOT take away what the owner or WhisperCMS says. They can shut a named crawler out of the whole site, but not all crawlers.

### Key Entities

- **Sitemap**: The list of a site's addresses for crawlers, as one file or an index of several.
- **Entry**: One address in it, with the date of its last change if that is known.
- **Filter**: Code of an extension that is asked about each entry before the sitemap is written.
- **Crawler rules**: What the owner says to all or to named crawlers.
- **Site icon**: One square picture that stands for the site.
- **Page metadata**: The canonical address, the icon, and the words for search engines of one page.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 10,000 random sites, every file is valid by the protocol, the sitemap has exactly the addresses that a plain comparison of every item gives, each of them opens without being led elsewhere, and none changes when hidden items are added.
- **SC-002**: On a site with 10,000 posts, 95 % of requests for any file of the sitemap are answered in under 50 milliseconds with 50 crawlers at once, on the machine of the other timing checks, and 95 % of the pages that others read meanwhile too.
- **SC-003**: The sitemap of a site with 100,000 items is complete, and the server keeps none of it in memory between requests, and sending it takes no more memory for a large sitemap than for a small one.
- **SC-004**: robots.txt is accepted without a warning by a widely used checker, for the defaults and for the example in the guide.
- **SC-005**: With search engines turned away, and in every environment that is not public, 100 % of the answers of the server say so: pages, media, feeds, redirects, and errors, with a theme, without one, and with one that fails.
- **SC-006**: Of 1,000 random pages with random queries and proposals of plugins, none has two canonical addresses, and none has one outside the base address that no extension gave.
- **SC-007**: A page costs no more than before this feature, within the tolerance of the benchmarks.
- **SC-008**: Somebody who has never done it gives a site an icon in under three minutes, with the guide alone.
- **SC-009**: The default theme and the built-in pages pass the project's checks for accessibility and for telephones, as before.
- **SC-010**: In 1,000 requests for each file, and after a restart, nothing is written and no filter is asked. Each sort of change of FR-030 leads to exactly one new sitemap.
- **SC-011**: With a plugin that reads each of 10,000 items to filter them, the sitemap is ready within a minute of the start; the server starts within the same limit as without the plugin, and 95 % of the pages that visitors read meanwhile are answered in under 50 milliseconds.
- **SC-012**: With a plugin that reads the item of every page and proposes a description and a preview, 95 % of pages are answered in under 50 milliseconds with 50 visitors at once.
- **SC-013**: In 1,000 random sites, nothing that a plugin gets, in a page, at an endpoint, or in a filter, changes when hidden items are added.
- **SC-014**: The SEO plugin of the guide works as described in both languages, without anything that is not in the guide.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: what is published is found. Safety comes first in three places: hidden items change nothing (FR-003), no plugin ever learns of one (FR-033), and nothing that extensions say can break the files. Performance has targets of its own (SC-002, SC-003, SC-007).
- **Platforms**: the server on macOS, Windows, and Linux.
- **Core or extension**: core. "SEO and social integrations" are outside the core, and stay there: descriptions, titles for search results, previews for social networks, structured data, and reports to search engines are not part of the core; plugins can now make them. What remains are primitives that only the core can get right: published content for plugins, which addresses exist and are visible, which one is canonical, and one file at the top of the host. WordPress has the same line between its core and its plugins.
- **Offline behavior**: everything here works without a network. No search engine is told of a change.
- **Extensions, agents, and models**: code of extensions runs in its sandbox, within budgets, and through typed events (IX). Plugins read and propose for pages; they write no content (V). No model.
- **Data stores (IV)**: the files are in the content index, which is derived and can be made again from Git.
- **Determinism (X, XI)**: the files depend only on the content, the configuration, the extensions, and the moment (FR-006, FR-030).
- **Quality targets affected**: request latency, startup, large rebuild, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `/wp-sitemap.xml`, an index of files with up to 2,000 addresses | `/sitemap.xml`; the old addresses lead there |
| Posts, pages, declared types, taxonomies, authors, and the front page | The same |
| No dates of changes | Dates, as the content has them |
| `robots.txt` with the sitemap and without `/wp-admin/` | With the sitemap and without `/_whisper/` |
| *Discourage search engines from indexing this site* | One setting, which holds for all answers and not only for pages |
| Test copies of a site need the same box ticked by hand | Every environment but the public one is kept out automatically |
| No setting for single posts; plugins do it | The same |
| `rel="canonical"` on posts and pages | On these, and on listings and archives |
| `max-image-preview:large` | The same |
| *Site Icon*, at least 512 by 512 pixels, and `/favicon.ico` | The same |
| `wp_head()` in a theme | One line in the layout |
| `wp_sitemaps_…`, `robots_txt`, and `wp_robots` filters | Filters by code of extensions (User Story 8), declared rules (User Story 11), and the proposals of feature 26 |
| The sitemap is made at each request | Once for each change, and stored |
| `get_post()`, `get_post_meta()`, `get_the_terms()`, and `WP_Query` in plugins | Published content for plugins (User Story 10) |
| `rel="shortlink"`, the generator, and links for remote editing and embedding | None: there are no short addresses and no remote editing, and the version is nobody's business. Embedding is a matter for plugins. |

## Assumptions

- Search engines are not told of changes (IndexNow, or the former "ping"). A plugin can do so.
- Pictures, videos, and news have extensions of the sitemap protocol; WordPress core has none of them, and neither has this feature.
- Descriptions of pages for search results are left to themes, which have the excerpt, and to plugins.
- A picture that is missing the right form for an icon, such as SVG, is refused rather than used by some browsers only.
- A site that has several environments today, none of them called `production`, has to name its public one after this feature. Before version 1 such changes are allowed.
- The default theme changes, so it has to be signed again by its owner before this feature is finished.
- Taking up changed content while a server runs is feature 39. What it takes up is a change in the sense of FR-030.
- Plugins that write, such as shops and forms, need more than this: data of their own (feature 60) and visitors' submissions (features 58 and 61). The constitution allows writing only through these.
- What themes can look up today is enough for plugins to begin with. The text of an item without markup is new for them.
