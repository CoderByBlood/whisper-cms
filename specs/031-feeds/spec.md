# Feature Specification: Feeds

**Feature Branch**: `031-feeds`

**Created**: 2026-12-25

**Status**: Approved

**Input**: User description: "Feature 31. Feeds — Provide RSS and Atom feeds: site-wide, per taxonomy term, and per author, respecting publishing states."

**Terms**: *Visible* and *moment* are those of feature 11; *listing*, *archive*, and *address* are those of feature 14; a *theme*, a *template*, and a *built-in page* are those of feature 25. A *feed* is a list of the newest items of a listing or an archive, in a form that programs read. A *reader* is a program that asks for a feed again and again and shows what is new. An *entry* is an item in a feed. The *identity* of an entry is what a reader knows it by. The *format* of a feed is RSS 2.0 or Atom 1.0. The *built-in feed* is the one that WhisperCMS makes by itself, as it makes the built-in pages. *Proposal*, *insertion*, and the *rules* by which a theme accepts them are those of feature 26; *quarantine* is that of feature 21.

## Clarifications

### Session 2026-12-25

- Q: Which listings have feeds? → A: The site, each term, each author, and the listing of each declared type. The site's own feed has only posts.
- Q: May a theme change what is in a feed? → A: Feeds work as content in Markdown does. Themes and plugins have the same flexibility for feeds that they have for such content, and there is a fallback when one of them fails or is replaced, as there is for such content.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A visitor follows the site (Priority: P1)

A visitor likes the site and gives its address to their reader. From then on each new post appears there, and they can read it without looking for it.

**Why this priority**: This is the feature. The other stories narrow it down or shape it.

**Independent Test**: Serve a site with a few posts, without any theme. Ask for its feed in both formats, and give the site's address to a reader. The newest posts are there, with title, link, date, author, and text.

**Acceptance Scenarios**:

1. **Given** a site with posts, **When** a reader asks for the site's feed, **Then** it gets the newest posts, newest first, each with title, address, date, author, categories and tags, and text, together with the title, the description, and the address of the site.
2. **Given** the same site, **When** a reader asks for the feed in the other format, **Then** it gets the same entries with the same identities.
3. **Given** the address of any page of the site, **When** a visitor gives it to a reader that looks for feeds, **Then** the reader finds the site's feed.
4. **Given** a post whose text has links and images with addresses inside the site, **When** a reader shows it, **Then** they work there too.
5. **Given** a site without posts, **When** a reader asks for its feed, **Then** it gets a valid feed without entries.

---

### User Story 2 - A feed never tells what visitors may not see (Priority: P1)

An editor has a draft, a private post, and a post scheduled for Monday. Readers ask every few minutes, day and night, and keep what they get. Nothing may arrive too early.

**Why this priority**: What a reader has fetched cannot be taken back, so a mistake here is worse than on a page.

**Independent Test**: Ask for the feeds of a site at moments before and after a scheduled post appears. Compare with a site that does not have the hidden posts at all.

**Acceptance Scenarios**:

1. **Given** a draft, a private, or a not yet visible post, **When** a reader asks for any feed, **Then** the answer is the same, byte for byte, as if the post did not exist.
2. **Given** a scheduled post, **When** its moment comes, **Then** it is in the next answer, first in order, without anything being done.
3. **Given** a post that is withdrawn, **When** a reader asks again, **Then** it is not in the feed any more.

---

### User Story 3 - A visitor follows one subject or one author (Priority: P1)

A visitor cares about sailing, and not about the rest of the site. Another one reads everything that Ana writes.

**Why this priority**: The feature names both. On a site with many subjects, the feed of the whole site is too much for most.

**Independent Test**: Ask for the feeds of a category, a tag, a term of a declared taxonomy, and an author. Each has exactly the newest entries of the archive with the same address.

**Acceptance Scenarios**:

1. **Given** a term of any taxonomy, **When** a reader asks for its feed, **Then** it gets the newest items of the archive of this term, and the feed names the term.
2. **Given** an author, **When** a reader asks for their feed, **Then** it gets the newest items of their archive, and the feed names the author.
3. **Given** the page of an archive, **When** its address is given to a reader that looks for feeds, **Then** the reader finds the feed of this archive as well as that of the site.
4. **Given** a term or an author that does not exist, **When** its feed is asked for, **Then** there is nothing, as at the address of its archive.
5. **Given** a declared type with a listing, such as recipes, **When** a reader asks for the feed of this listing, **Then** it gets the newest recipes. They are not in the feed of the site.

---

### User Story 4 - Readers keep what they know (Priority: P1)

A site corrects the title of an old post, moves its posts to other addresses, or comes from WordPress. Its followers should not get twenty old posts as new, and should not lose the feed.

**Why this priority**: Followers were won over years. A flood of old posts or a silent end loses them, and nobody tells the owner.

**Independent Test**: Change titles, slugs, and the structure of addresses, and compare the identities. Ask for the addresses of feeds that WordPress has.

**Acceptance Scenarios**:

1. **Given** a post in a feed, **When** its title, text, slug, date, or terms change, or the structure of the site's addresses, **Then** its identity stays the same.
2. **Given** a post with a date of its last update, **When** a reader asks for the feed, **Then** the entry tells this date too, and keeps its place by its date of publication.
3. **Given** a site that came from WordPress, **When** a reader asks for `/feed/`, `/feed/atom/`, `/category/<name>/feed/`, `/tag/<name>/feed/`, or `/author/<name>/feed/`, **Then** it gets the feed there. The other addresses that WordPress has for these feeds, such as `/?feed=rss2` and `/feed/rss2/`, lead there.
4. **Given** a term whose address changed, **When** a reader asks for the feed at the old address, **Then** it is led to the present one, as visitors of the archive are.

---

### User Story 5 - Many readers cost little (Priority: P2)

A thousand readers ask for the feed every ten minutes, and most of the time nothing is new.

**Why this priority**: Feeds are asked for far more often than they change, by programs that never tire.

**Independent Test**: Ask for a feed, then again with what the first answer said about its version. The second answer has no content. After a new post it has.

**Acceptance Scenarios**:

1. **Given** a reader that has the present version of a feed, **When** it asks again and says so, **Then** it is told that nothing changed, without the content.
2. **Given** a feed that changed, by a new commit or because the moment of a post came, **When** the reader asks again, **Then** it gets the new version.
3. **Given** a site with 10,000 posts, **When** many readers ask at once, **Then** those who read pages do not notice.

---

### User Story 6 - The owner decides what a feed gives (Priority: P2)

One owner wants readers to come to the site and gives only summaries. Another publishes often and wants thirty entries. A third has a site of five pages and no use for feeds.

**Why this priority**: The defaults suit most sites; these are the settings that WordPress has for feeds, and a way to have none.

**Independent Test**: Change each setting on its own, and look at the feeds.

**Acceptance Scenarios**:

1. **Given** a site that says nothing about feeds, **When** a feed is asked for, **Then** it has the 10 newest entries with their full text.
2. **Given** a site that chooses summaries, **When** a feed is asked for, **Then** each entry has its excerpt, and its full text is nowhere in the answer.
3. **Given** a site that chooses another number, **When** a feed is asked for, **Then** it has at most this number of entries.
4. **Given** a site that turns feeds off, **When** the address of a feed is asked for, **Then** there is nothing, as at any unknown address, and no page names a feed.
5. **Given** a site whose own content has the address of a feed, **When** the site is validated, **Then** the report names both, and the owner can give the feeds another address.

---

### User Story 7 - A theme links the feeds (Priority: P2)

A theme's author wants a link to the feed in the footer, and one to the feed of a category on its archive.

**Why this priority**: The default theme (32) needs it, and most sites have a theme.

**Independent Test**: A template shows the addresses of the site's feed and of the feed of the archive that it shows. On a site without feeds it shows neither.

**Acceptance Scenarios**:

1. **Given** any template, **When** it links the feeds, **Then** it can name the addresses of those of the site and, on a listing or an archive that has one, of its own, in both formats, without knowing how the site is set up.
2. **Given** a site that turned feeds off, **When** the same template is shown, **Then** it knows that there are none.

---

### User Story 8 - A theme makes the feeds its own way (Priority: P2)

A site publishes a podcast. Its theme wants each entry to have the audio file that a custom field names, and the feed to have the picture of the show. Another theme only wants a line below each text that leads back to the site.

**Why this priority**: Themes shape every page of the site's content. Without the same for feeds, a podcast or a magazine could not use them.

**Independent Test**: A theme with a route for feeds gives entries a value from a custom field. Then let the theme fail, and take it away. Each time a reader gets a valid feed with the same identities.

**Acceptance Scenarios**:

1. **Given** a theme with a route for feeds, **When** a reader asks for one, **Then** the theme's handler gets what the feed lists, its entries with their identities, texts, and custom fields, and the format, and a template of the theme makes the feed.
2. **Given** a theme that knows nothing of feeds, **When** a reader asks for one, **Then** it gets the built-in feed.
3. **Given** a theme that fails on a feed, takes too long, is in quarantine, or makes a feed that is not valid, **When** a reader asks, **Then** it gets the built-in feed, whole, and the log says why.
4. **Given** a site that changes its theme, or goes back to none, **When** readers ask again, **Then** no entry that they know is new to them.
5. **Given** the test files of a theme, **When** a step asks for the address of a feed, **Then** the answer is the one a server gives.

---

### User Story 9 - A plugin adds to the feeds (Priority: P2)

A plugin for a shop adds a line about the current sale to each entry of the site. Another tells caches how long they may keep a feed.

**Why this priority**: Plugins can do this for pages. A site that adds a notice to its posts expects it for those who read them elsewhere too.

**Independent Test**: A plugin proposes a line for each entry and a header. With a theme that accepts them, the feed has them. With one that does not, or when the plugin fails, the feed is as without them.

**Acceptance Scenarios**:

1. **Given** a plugin that may make proposals, **When** a reader asks for a feed, **Then** the plugin hears of the request as of one for a page, and can propose a status, a redirect, a header, and insertions for the feed or for its entries.
2. **Given** a theme that does not accept a kind of proposal, **When** a plugin makes one for a feed, **Then** it is discarded, by the same rules as for pages.
3. **Given** a plugin that fails, is in quarantine, or is removed, **When** a reader asks, **Then** it gets the feed without what this plugin proposes, and with what the others do.
4. **Given** an insertion that would make the feed invalid or holds what content may not, **When** a plugin proposes it, **Then** it is refused with a reason, and the feed is not harmed.
5. **Given** a plugin made before this feature that inserts HTML into every page, **When** a reader asks for a feed, **Then** the feed does not have it.

### Edge Cases

- **Text that the format cannot hold**, such as control characters, is left out. Characters that mean something in the format are shown as written, in titles too.
- **Sticky posts** have no advantage: a feed is in the order of dates.
- **Posts with the same date** come in the same order each time, as in listings.
- **A very long text**: a feed has a greatest size. An entry whose text would pass it has its excerpt instead, so the feed always arrives and always has all its entries. Of an entry with so many terms that they would pass the size for one entry, the first ones are named.
- **An item without a date**, which only hierarchical types can have, is not in a feed.
- **Too many requests at once**: when there is no place for a feed within a second, the reader is told to come back, and when.
- **A post without an excerpt** has the summary that listings show.
- **An item without a title that the format needs** cannot exist: every item has one.
- **A feed without entries** has a date that depends only on the site's content, not on when it is asked for.
- **Further pages of a feed**, as `/feed/?paged=2` in WordPress, do not exist: a reader gets the newest entries.
- **A feed of a term that has terms below it** has what the archive shows.
- **An address without its last `/`** leads to the one with it, as elsewhere.
- **HTTP `HEAD`** gives the same headers as `GET`. Other methods are refused.
- **A visitor who opens a feed in a browser** sees what the browser makes of it. It runs no scripts there.
- **Authors** are named as on the site. A feed has no e-mail address, although RSS has a place for one.
- **Limits for each visitor** hold for readers too.
- **A theme with a handler for everything else** (`fallback`) and none for feeds: this handler is not asked for feeds, unlike for page kinds that a theme does not know. It makes pages, and every theme made so far would break the feeds.
- **A theme that makes only one format**: the other one is the built-in feed.
- **A theme that leaves out entries, or adds items that it looked up**, may do so. It cannot add an entry with an identity of its own making.
- **An accepted status**, such as 410: the answer has this status and no feed.
- **A site without a theme, or whose theme fails**: proposals of plugins are not used, as on built-in pages. With a working theme that has no route for feeds they are, as this theme's rules decide.
- **A renamed file of an item** can make its entry a new one for readers. The guide says so.

## Requirements *(mandatory)*

### Functional Requirements

**Feeds**

- **FR-001**: Every site MUST have a feed of its newest visible posts, a feed of each term of each taxonomy, of each author, and of the listing of each declared type that has one, each in RSS 2.0 and in Atom 1.0.
- **FR-002**: The feed of an archive or a listing MUST have the newest items that have a date of those that this shows, and MUST exist exactly when it does.
- **FR-003**: The entries of a built-in feed, and those that a theme is given, MUST be ordered by date, newest first, and those with the same date as listings order them. Sticky posts have no advantage.
- **FR-004**: An entry of a built-in feed MUST have its title, address, identity, date of publication, date of its last update if the format has a place for it, the name of its author, the names of its terms, and its full text or its summary (FR-016).
- **FR-005**: A built-in feed MUST have the title of the site and of what it lists, its description if there is one, the address of the page that it belongs to, its own address, the site's language if it is known, and the date of its last change.
- **FR-006**: The text of an entry MUST be the same cleaned text that pages show, and every address in it MUST work outside the site.
- **FR-007**: Every feed that is sent MUST be valid by the published rules of its format, whatever the content holds, whichever theme made it, and whatever plugins propose.

**What stays hidden**

- **FR-008**: An item that visitors do not see at the moment of the request MUST NOT change anything about a feed: not its entries, their number, its dates, its version, or whether it exists.
- **FR-009**: The same content, configuration, extensions, and moment MUST give the same feed, byte for byte, on every platform.

**For readers**

- **FR-010**: The identity of an entry MUST NOT change with its title, text, slug, date, or terms, nor with the structure of the site's addresses, MUST be the same in all feeds and both formats, with any theme and with none, and MUST NOT be that of an item of another site.
- **FR-011**: Feeds MUST be at the addresses that WordPress gives them: `feed/` below the address of the page that they belong to for RSS, and `feed/atom/` for Atom. The other addresses that WordPress has for the same feeds MUST lead there.
- **FR-012**: When the address of an archive changes and visitors are led to the new one, readers of its feeds MUST be too.
- **FR-013**: A reader that has the present version MUST be told so without the content being sent, and any change of the content MUST be a new version.
- **FR-014**: The built-in pages MUST name the feeds in the way that readers look for them: that of the site on every page, and that of a listing or an archive on its own page.
- **FR-015**: A feed MUST have a greatest size. When the texts pass it, entries of a built-in feed MUST have their summary in place of the text, and none may be left out.

**For the owner**

- **FR-016**: The owner MUST be able to choose between the full text and the summary, and the number of entries from 1 to 100. Without a choice there are 10 entries with the full text.
- **FR-017**: The owner MUST be able to choose another word than `feed` for the addresses, and to turn feeds off, for the site as a whole.
- **FR-018**: Validation MUST report content, a listing, an archive, a redirect, or a theme's own address that is in the way of the address of a feed.

**For themes**

- **FR-019**: Every template and every handler MUST be able to name the addresses of the site's feeds and of those of the listing or archive that it shows, or know that there are none.
- **FR-020**: A theme MUST be able to declare a route for feeds. Its handler MUST get what the feed lists, the format, and the entries as it gets those of a listing, each with its identity and its cleaned text with addresses that work outside the site, and MUST be able to look up more, as for a page.
- **FR-023**: Such a handler MUST answer with a template of the theme, whose values are escaped as the format needs. The cleaned text of an item MUST reach it only as a value that WhisperCMS made. What the theme itself adds to a text MUST follow the rules of HTML in content. Status and headers are those of pages.
- **FR-024**: WhisperCMS MUST check the feed that a theme made before anything of it is sent: that it is valid (FR-007), within the greatest size, and that each entry has an identity that WhisperCMS gave for this answer. If not, the theme failed.
- **FR-025**: Whenever the theme has no route for the feed or gives no good answer, for any reason for which a page would be the built-in one, readers MUST get the built-in feed. It MUST NOT need any extension's code or files. A failure MUST count and be logged as one on a page.
- **FR-026**: A theme MUST also be able to answer an address of its own with a feed, under the same rules. There it has no built-in feed, so a failure gives a short error, as for its pages.
- **FR-021**: The starter theme MUST name the feeds as the built-in pages do.
- **FR-022**: The guides MUST explain feeds for owners, for authors of themes, with a podcast as an example that tests run, and for authors of plugins.
- **FR-027**: Both SDKs MUST offer all of this, and test files of themes and plugins MUST be able to use it. They MUST decide as a server does.

**For plugins**

- **FR-028**: Requests for feeds MUST cause the same events as those for pages, in the same order, and MUST say that they are for a feed.
- **FR-029**: With the capability to make proposals, a plugin MUST be able to propose for a feed what it can for a page: a status, a redirect, a header, and insertions. An insertion goes to the feed as a whole or to its entries, before or after their text or beside it. It MAY have the conditions that those of pages have. A script MUST NOT be possible in a feed.
- **FR-030**: What an insertion for a feed may hold MUST be on a fixed, documented list: descriptive elements, with those that podcasts use, and HTML for texts by the rules of HTML in content. It MUST be checked when it is proposed, and MUST NOT replace what the feed already says.
- **FR-031**: The theme's rules MUST decide about proposals for feeds as for pages, and a theme MUST be able to have rules of its own for feeds. Limits, order, conflicts, and what development mode shows MUST be those of pages.
- **FR-032**: Proposals MUST be applied to feeds while the active theme works, whether the feed is the theme's or the built-in one. Without a theme, or when it fails, the built-in feed MUST be sent without them.
- **FR-033**: An insertion made for pages MUST NOT get into a feed, nor one for feeds into a page, so that plugins made before this feature do no harm.

### Key Entities

- **Feed**: The newest entries of the site, of a term, of an author, or of a type, in one format, with the facts about what it lists.
- **Entry**: A visible item in a feed, with its identity.
- **Built-in feed**: The feed that needs no extension, and that readers get whenever no other is good.
- **Feed insertion**: What a plugin suggests to add to a feed or to its entries.
- **Identity**: The name by which readers know an entry, whatever else about it changes.
- **Feed settings**: What the owner chose: whether there are feeds, their word in addresses, the number of entries, and full text or summary.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a site with 10,000 posts of 10 KB, 95 % of requests for a feed are answered in under 50 milliseconds with 50 readers at once, on the machine of the other timing checks, both for built-in feeds and for those that a theme makes.
- **SC-002**: While 50 readers ask for the largest feed that the settings allow without a pause, 95 % of the pages that others read are still answered in under 50 milliseconds.
- **SC-003**: An answer to a reader that has the present version is under 1 KB.
- **SC-004**: In 10,000 random sites, every built-in feed is valid by the rules of its format, has exactly the entries that a plain comparison of every item with the archive gives, and does not change when hidden items are added.
- **SC-005**: Three widely used readers find the site's feed from the address of its front page, and show its entries with working links and images.
- **SC-006**: After changes of title, slug, date, terms, and the structure of addresses, no entry of the three readers' feeds appears a second time.
- **SC-007**: On a site that turns feeds off, no page, start, or build of the index costs more than before this feature, within the tolerance of the benchmarks.
- **SC-008**: Somebody who knows how to change a template adds a link to the feed of a category in under five minutes, with the guide alone.
- **SC-009**: In 10,000 random answers of themes and proposals of plugins, damaged ones among them, every feed that is sent is valid, and none has a script or an identity that WhisperCMS did not give.
- **SC-010**: When a theme or a plugin fails at any step of a feed, or is replaced, 100 % of requests still get a whole, valid feed, and no entry has another identity than before.
- **SC-011**: The podcast example of the guide is accepted by a widely used podcast directory's checker, apart from what only the owner can supply.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: visitors follow a site without coming back to look. Safety comes first in three places: hidden items change nothing (FR-008), the text is the cleaned one of the pages (FR-006), and what extensions add is checked before it is sent (FR-024, FR-030). Performance has targets of its own (SC-001 to SC-003, SC-007).
- **Platforms**: the server on macOS, Windows, and Linux.
- **Core or extension**: both, as for pages. The core decides which items are visible, gives identities, and has a built-in feed that outlives every theme. Themes own the presentation, and plugins propose. Feeds of other sites are not read: that is out of scope of the core.
- **Offline behavior**: everything here works without a network. No reader or service is told of a change.
- **Extensions, agents, and models**: no change proposals and no model. Themes answer feeds and plugins make response proposals, with the capabilities that they need for pages.
- **Determinism (X, XI)**: a feed depends only on the content, the configuration, and the moment (FR-009).
- **Quality targets affected**: request latency, determinism, optional features, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `/feed/`, `/feed/atom/` | The same |
| `/category/sailing/feed/`, `/tag/…/feed/`, `/author/ana/feed/` | The same |
| `/feed/rss2/`, `/feed/rss/`, `/?feed=rss2`, `/?feed=atom` | Lead to the addresses above |
| `/feed/rdf/` (RSS 1.0) | Leads to the RSS 2.0 feed, which readers of RSS 1.0 understand too |
| *Syndication feeds show the most recent* | The number of entries |
| *For each post in a feed, include* full text or excerpt | The same choice, and the same default |
| `automatic-feed-links` of a theme | The starter theme and the built-in pages name the feeds |
| The `guid` of a post stays when its address changes | The identity of an entry |
| `do_feed_rss2`, `add_feed()`, and a theme's own `feed-rss2.php` | The theme's route for feeds, and feeds at addresses of its own |
| `the_content_feed`, `the_excerpt_rss`, `rss2_head`, `rss2_item` | A plugin's insertions for a feed and for its entries |
| Feeds of comments | With comments (62) |
| Feeds of dates and of searches | None, see *Assumptions* |

## Assumptions

- Feeds of dates and of searches, which WordPress has, are not part of this feature: a past month does not change, and what is searched for is not to be recorded (feature 30), while readers store addresses.
- The site's feed has posts, as in WordPress. Pages are not news.
- In a built-in feed, images appear in the text of an entry. Attachments and preview pictures come from a theme or a plugin, which know which field they are in.
- An insertion of a plugin for entries depends on what it knows from events, settings, conditions, and, if the site grants `read-content`, from lookups of published content (changed on 2026-12-27 by feature 38, AD-157; plugins could not read content before). A theme can use custom fields.
- JSON Feed, telling services about news at once (WebSub), and feeds for signed-in people are not part of this feature. A plugin can offer other formats at an endpoint of its own.
- Taking over the identities of entries from a WordPress site belongs to the migration tool.
- A site that moves to another host name may have its entries shown as new once. Moving from `http` to `https` does not.
- Taking up changed content while a server runs is feature 39, for feeds as for pages.
- The default theme (32) shows visible links to the feeds; this feature gives it the addresses.
