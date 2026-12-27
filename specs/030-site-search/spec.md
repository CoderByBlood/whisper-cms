# Feature Specification: Site Search

**Feature Branch**: `030-site-search`

**Created**: 2026-12-24

**Status**: Approved

**Input**: User description: "Feature 30. Site search — Provide full-text search over published content, using the index. A search route and query API are available to themes. Ranking is basic: advanced recommendation is out of core scope and is available to extensions through the index."

**Terms**: *Theme*, *route*, *handler*, *lookup*, and *built-in page* are those of feature 25; *visible* and *moment* are those of feature 11; the *index* is that of feature 10; a *kind* of content is a post, a page, or a declared type (13). A *search* is what a visitor asks for in words. Its *words* are what the search is split into. A *result* is a visible item that has them. The *search page* is the page of the site that shows results, at the *search address*. The *site's language* is the one language that the site says it is written in. The *forms* of a word are those that its language makes of it, such as `boat` and `boats`.

## Clarifications

### Session 2026-12-24

- Q: What is searched besides the title, the excerpt, and the text? → A: The names of an item's categories, tags, and other terms, and the custom fields that the owner marks as searchable.
- Q: Which words does a search find? → A: The forms of its words in the site's language. Searching is specific to a language, so the feature is too.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A visitor finds what they look for (Priority: P1)

A visitor remembers that the site once wrote about wooden boats. They type `wooden boats` into the site's search box, and get the posts and pages about them, the best match first.

**Why this priority**: This is the feature. Every other story is about who can shape it.

**Independent Test**: Serve a site with a few posts, without any theme. Ask for the search address with some words. The answer lists exactly the items that have them, in the expected order.

**Acceptance Scenarios**:

1. **Given** a site with content, **When** a visitor searches for words, **Then** they get the visible items that have all of these words, with title, address, date, and excerpt.
2. **Given** an item with the words in its title and another with them only in its text, **When** a visitor searches for them, **Then** the first comes before the second.
3. **Given** more results than one page shows, **When** a visitor goes on, **Then** each further page shows the next ones, with no result twice and none left out, and says how many there are in all.
4. **Given** words that nothing has, **When** a visitor searches for them, **Then** the page says that nothing was found, shows what was searched for, and offers another search.
5. **Given** a search without words, **When** the page is asked for, **Then** it offers the search box and lists nothing.
6. **Given** `CAFÉ` in a search and `cafe` in a post of an English site, or the other way around, **When** a visitor searches, **Then** the post is found.
7. **Given** a post filed under *Sailing* that never uses this word, **When** a visitor searches for `sailing`, **Then** the post is found.

---

### User Story 2 - A search knows the site's language (Priority: P1)

A visitor of an English site searches for `boats` and expects the post that says `boat`. A visitor of a German site searches for `Häuser` and expects the page about a `Haus`.

**Why this priority**: How words change is a matter of their language. Without its rules, a search misses what visitors know to be there.

**Independent Test**: Serve the same words in sites that name different languages, and one that names none. Each finds the forms of its own language, and the last only the words themselves.

**Acceptance Scenarios**:

1. **Given** an English site with a post that says `boat`, **When** a visitor searches for `boats`, **Then** they find it, after the posts that match equally well and say `boats`.
2. **Given** a site in another supported language, **When** a visitor searches for one form of a word, **Then** they find items with its other forms, by the rules of that language.
3. **Given** a Spanish site, **When** a visitor searches for `ano`, **Then** they do not find `año`, because `ñ` is a letter of its own there.
4. **Given** an English site, **When** a visitor searches for `the history of boats`, **Then** an item with `history` and `boat` is found without `the` and `of`.
5. **Given** a site that names no language, or one without rules here, **When** a visitor searches, **Then** they find the words as they are, and validation has told the owner so.
6. **Given** a site that changes its language, **When** its index is built again, **Then** searches follow the new language. An index of the old one is not used.

---

### User Story 3 - A search never tells what visitors may not see (Priority: P1)

An editor has a draft about a merger, a private page, and a post scheduled for Monday. Nobody may learn from a search that they exist.

**Why this priority**: A search looks at everything at once, so it is where a mistake in visibility would show first.

**Independent Test**: Search for a word that only hidden items have, at moments before and after a scheduled one appears. Compare with a site that does not have the hidden items at all.

**Acceptance Scenarios**:

1. **Given** a word that only a draft, a private, or a not yet visible item has, **When** a visitor searches for it, **Then** the answer is the same as if the item did not exist: its results, their number, their order, and their pages.
2. **Given** a scheduled post, **When** its moment comes, **Then** searches find it from this moment on, without anything being done.
3. **Given** a page below one that is not visible, **When** a visitor searches for its words, **Then** it is not found.

---

### User Story 4 - A theme shows the search its own way (Priority: P1)

A theme's author wants a search page in the look of the theme, and a search box in the header of every page.

**Why this priority**: Nearly every site has a theme, and the default theme (32) needs this.

**Independent Test**: A theme with a route for searches shows the results in a template of its own. A theme without one still shows them, with its handler for everything else.

**Acceptance Scenarios**:

1. **Given** a theme with a route for searches, **When** a visitor searches, **Then** its handler gets the search as the visitor typed it, and the results of this page as it gets those of a listing.
2. **Given** a theme that knows nothing of searches, **When** a visitor searches, **Then** its handler for everything else is asked, as for any page kind that it does not know.
3. **Given** a theme that fails on a search, **When** a visitor searches, **Then** they get the results on the built-in page.
4. **Given** any template of a theme, **When** it has a search form, **Then** it can name the search address without knowing how the site is set up.
5. **Given** a search with characters that mean something in HTML, **When** a page shows it, **Then** they are shown as typed and do nothing else.

---

### User Story 5 - A theme searches for itself (Priority: P2)

A theme shows three related recipes below each recipe, and a page of its own that searches only recipes.

**Why this priority**: The feature names a query API. It is also how extensions build recommendations of their own, which the core does not have.

**Independent Test**: A theme's handler asks for the items of one type that have some words and a category. It gets those, best first, and the same nothing for a hidden item as for one that does not exist.

**Acceptance Scenarios**:

1. **Given** a theme that is granted reading published content, **When** its handler asks for items with some words, **Then** it gets a page of them as from any other lookup, best match first or newest first, as it asks.
2. **Given** such a lookup, **When** it is limited to a type, and to a term, an author, a date, or values of fields, **Then** every item that it gives meets the words and the limits.
3. **Given** a theme that is not granted reading published content, **When** its handler asks, **Then** it is told so, and the search page still works.
4. **Given** the test files of a theme, **When** a step asks for the search address or a handler searches, **Then** the answer is the one a server gives.

---

### User Story 6 - The owner decides what is searched (Priority: P2)

A site has a type for internal notices that visitors reach by address and should not find. Another site is a single page, and wants no search at all.

**Why this priority**: The defaults suit most sites; these are the usual exceptions.

**Independent Test**: Leave a type out, and turn searching off, each on its own, and look for what remains.

**Acceptance Scenarios**:

1. **Given** a custom field that the owner marks as searchable, such as the ingredients of recipes, **When** a visitor searches for a word in it, **Then** they find the item. A field without the mark finds nothing.
2. **Given** a type that the owner leaves out of the search, **When** a visitor searches, **Then** none of its items is found on the search page, and everything else about the type is as before.
3. **Given** a site that turns searching off, **When** the search address is asked for, **Then** there is nothing, as at any unknown address, and the site needs no more time or space than one without this feature.
4. **Given** a site whose own content has the search address, **When** the site is validated, **Then** the report says so and names both, and the owner can give the search another address.
5. **Given** a site moved from WordPress, **When** a visitor follows an old link to a search, `/?s=boats`, **Then** they are led to the same search here.

---

### User Story 7 - The administrator sees what visitors find (Priority: P3)

Somebody writes that a post cannot be found. The administrator wants to see what a search gives, without starting a server.

**Why this priority**: It explains a result, but no site depends on it.

**Independent Test**: Run the command for a search and a moment. It prints the results that the search page has.

**Acceptance Scenarios**:

1. **Given** a site with an index, **When** the administrator searches on the command line, **Then** the results are those of the search page, in its order, also for a moment that they name.

### Edge Cases

- **Words in quotes** are found together, in this order, and as they are written, without their other forms. A quote without an end goes to the end of the search.
- **A word with `-` before it** leaves out the items that have it. A search with only such words finds nothing.
- **Punctuation** separates words: `e-mail` finds what `e mail` finds. Characters that are neither letters nor numbers alone are no word.
- **Writing without spaces between words**, such as Chinese, Japanese, or Thai, whatever the site's language: a search finds the text that has these characters one after the other.
- **Very common words** of the site's language, such as `the` in English, need not be in a result. In quotes, and in a search of only such words, they count as others do.
- **Text in another language than the site's** is found by its own words as they are written; its forms may be missed.
- **A language of a region**, such as `pt-BR`, has the rules of its language.
- **Very long searches**: only the first 200 characters and the first 10 words count. The page shows what was searched for.
- **Text that is not shown as text**, such as addresses of links, names of HTML elements, and comments, is not found. The description of an image and code in a post are.
- **The number of a page that does not exist**, such as page 9 of 3, is answered as in any listing.
- **A search with a word many times** counts it once.
- **An item found by several of its texts** is one result.
- **An index from before this feature** is built again, as after any change of the index.
- **Many costly searches at once** do not slow those who read pages (SC-003). When there is no place for a search within a second, the search page answers that it is busy and when to try again. A theme's lookup says so sooner, as the whole page waits for it.
- **A preview with HTTP `HEAD`** gives the same headers as `GET`. Other methods are refused.

## Requirements *(mandatory)*

### Functional Requirements

**Finding**

- **FR-001**: Visitors MUST be able to search the visible items of the site by words. A result has every word of the search, or a form of it, except very common words of the site's language (FR-010).
- **FR-002**: The title, the excerpt that the author gave, the text of the body, the names of the item's terms and of the terms above them, and the custom fields that the owner marks as searchable MUST be searched. Only fields that hold words, or lists of them, can be marked. No other field is ever searched.
- **FR-003**: Upper and lower case and the different ways to encode one character MUST make no difference. Accents MUST make none either, except on letters that the site's language counts as its own, such as `ñ` in Spanish and `ö` in Swedish.
- **FR-004**: A word MUST find itself and its forms in the site's language, by the published rules of that language. A word MUST always find itself, whatever its language. A word typed without its accents MUST find the same forms.
- **FR-005**: Words in quotes MUST be found only together, in order, and as written, and a word after `-` MUST leave out the items that have it.
- **FR-006**: In writing without spaces between words, a search MUST find text that has its characters in the same order.
- **FR-007**: A search MUST count at most its first 200 characters and 10 words, and its cost MUST be limited by the size of the site (SC-002).

**The language**

- **FR-008**: The owner MUST be able to name the site's language in the site configuration, by its standard code, such as `en` or `pt-BR`. A code that is not one is a problem that validation reports.
- **FR-009**: At least Arabic, Danish, Dutch, English, Finnish, French, German, Greek, Hungarian, Italian, Norwegian, Portuguese, Romanian, Russian, Spanish, Swedish, Tamil, and Turkish MUST have rules. In any other language, and without one, words are found as they are, and validation MUST say so without refusing the site.
- **FR-010**: The very common words of each language with rules MUST be known. They need not be in a result, unless they are in quotes or the search has no others.
- **FR-011**: Themes MUST be able to read the site's language, in handlers and in templates, so that pages can name it.

**Order**

- **FR-012**: Results MUST be ordered by how well they match: words in the title count more than those in the excerpt and the names of terms, and those more than in the text and in fields; a word as typed counts more than another form of it; rare words count more than common ones; and the length of an item gives it no advantage.
- **FR-013**: Of results that match equally well, the newer MUST come first, then the order of their addresses. Sticky posts have no advantage.
- **FR-014**: The same content, configuration, moment, and search MUST give the same results in the same order, on every platform.

**What stays hidden**

- **FR-015**: An item that visitors do not see at the moment of the request MUST NOT change anything about an answer: not its results, their number, their order, or its pages.
- **FR-016**: What visitors search for MUST NOT be written to logs, traces, or metrics, because people search for names and illnesses. How many searches there were, how long they took, and whether they found anything MAY be measured.

**The search page**

- **FR-017**: Every site MUST have a search address, `/search/` unless it names another, and further pages as listings have them. The search is in the query of the address, so that it can be linked and works without scripts.
- **FR-018**: Without a theme, or when it fails, the built-in pages MUST show the search page with a search box, and MUST offer the box on the front page.
- **FR-019**: The answer MUST tell search engines not to list the search page.
- **FR-020**: `/?s=<words>` MUST lead to the search page with these words, as long as the site has a search.

**For themes**

- **FR-021**: Themes MUST be able to declare a route for searches. Its handler gets the search as typed, the results of this page as those of a listing, their number, and the addresses of the pages before and after. A theme without the route answers with its handler for everything else.
- **FR-022**: Every template MUST be able to name the search address, or know that the site has none.
- **FR-023**: With the capability to read published content, a handler MUST be able to look up items by words, in one type or in all, limited as other lookups are, and ordered by match or by date. Such a lookup counts and is limited as others are.
- **FR-024**: Both SDKs MUST offer the route and the lookup, and themes' test files MUST be able to use both. The starter theme MUST have a search page and a search box.

**For the owner**

- **FR-025**: The owner MUST be able to mark a custom field as searchable, to leave a kind of content out of the search page, to choose the search address, and to turn searching off.
- **FR-026**: Validation MUST report content, a listing, an archive, a redirect, or a theme's own address that is in the way of the search address.
- **FR-027**: A command MUST give the results of a search at a moment, as text and as JSON.
- **FR-028**: What is needed for searches MUST be derived from the repository, and be created and replaced together with the index: a search never sees one state of the content and a page another.
- **FR-029**: The guides MUST explain searching for visitors, owners, and authors of themes.

### Key Entities

- **Search**: What a visitor typed, and what it means: words, quoted words, and words to leave out.
- **Result**: A visible item that has what a search asks for, with its place in the order.
- **Search page**: The results of a search, page by page, with their number.
- **Searched text**: The words of an item by where they are: title, excerpt, names of terms, text, or searchable fields.
- **Site's language**: The one language of the site, with its forms of words, its own letters, and its very common words, if it has rules here.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a site with 10,000 posts of 10 KB, 95 % of searches are answered in under 50 milliseconds with 50 visitors at once, on the machine and with the theme of the other timing checks.
- **SC-002**: The costliest search that the limits allow is answered in under 200 milliseconds on that site.
- **SC-003**: While 10 visitors send the costliest searches without a pause, 95 % of the pages that others read are still answered in under 50 milliseconds.
- **SC-004**: Building the index of that site takes under 60 seconds with search, as without it.
- **SC-005**: On a site that turns searching off, no page, start, or build of the index costs more than before this feature, within the tolerance of the benchmarks. Making the HTML of the items is not a cost of searching and does not count here; a build of the index with it stays under the 60 seconds of SC-004.
- **SC-006**: For a collection of at least 30 searches with known best answers, in English and in two other languages, the best answer is the first result for at least 80 %, and among the first three for all whose forms of words the published rules of FR-004 join. A search that finds no best answer because the rules do not join its words, such as `child` and `children` in English, stays in the collection, counts as a miss in the 80 %, and is named in the guide as a limit.
- **SC-007**: In 10,000 random sites and searches, none answers differently from a plain comparison of every visible item with the search, and none answers differently when hidden items are added.
- **SC-008**: Somebody who knows how to change a template adds a search box to a theme in under five minutes, with the guide alone.
- **SC-009**: For each language with rules, at least 20 published pairs of forms find each other, and at least 5 pairs of unrelated words do not.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: visitors find content. Safety comes first in three places: hidden items change nothing (FR-015), searches are not recorded (FR-016), and their cost is bounded (FR-007). Performance has targets of its own (SC-001 to SC-005).
- **Platforms**: the server on macOS, Windows, and Linux. Admin clients can use the same index on every platform.
- **Core or extension**: core. The index of the core exists for search (IV.2), and only the core knows what visitors may see. Localization and multilingual workflows stay out of the core. The site's language is a primitive: it is one fact about the site, without which its words cannot be indexed, and an extension cannot supply it, because no extension runs while the index is built. The core stays neutral: it assumes no language, and prefers none. Recommendation and personalization stay out: extensions build them with lookups.
- **Offline behavior**: everything here works without a network, and no search is sent to anyone.
- **Extensions, agents, and models**: no change proposals and no model. Themes get a route and a lookup, within the capability that they already need to read published content.
- **Determinism (X, XI)**: results depend only on the content, the configuration, the moment, and the search (FR-014).
- **Quality targets affected**: request latency, index rebuild, determinism, optional features, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `/?s=boats` | `/search/?q=boats`; the old address leads there |
| `search.php` | The theme's route for searches |
| `get_search_form()` | A form in a template, with the search address |
| `get_search_query()` | The search as typed, which the handler and its template get |
| `WP_Query( [ 's' => … ] )` | A lookup by words |
| Quoted words, and `-word` | The same |
| `exclude_from_search` of a type | Leaving a kind out of the search page |
| Order: words in the title first, then by date | Order by match, then by date |
| `boat` also finds `steamboat`, as any part of a word matches; `boats` does not find `boat` | The forms of a word: `boat` and `boats` find each other, and neither finds `steamboat` |
| Site Language, `get_bloginfo( 'language' )` | The site's language, for searches and for themes. The admin client has a language of its own (44) |

## Assumptions

- This feature gives the search to themes. A theme shows recommendations by lookups. Plugins look up published content too, also by words (changed on 2026-12-27 by feature 38, AD-157; they could not read content before).
- A site has one language. Items and pages in several languages on one site belong to multilingual extensions, as the constitution has it. Sites whose texts mix languages find foreign words as they are written.
- The built-in pages and the names of months stay in English. Naming the site's language makes translating them possible later.
- Forms are found by rules, not by a dictionary: `went` does not find `go`, and a rule may now and then join two words that have nothing to do with each other. Quotes find words exactly.
- Suggestions while a visitor types, a passage around the found words, corrected typing mistakes, synonyms, and filters on the search page are not part of this feature. A theme can offer filters with lookups.
- Leaving a type out concerns the search page. A theme that asks for this type by name gets its items: it could list them anyway.
- Text inside media files, such as PDF documents, is not searched. Titles and descriptions of media can follow with media handling (37, 51).
- Taking up changed content while a server runs is feature 39, for the search as for the rest of the index.
- The search form in the default theme is feature 32, and the search widget feature 35.
- WordPress also has `/search/boats/`. The address with a query is enough: it is what forms send.
