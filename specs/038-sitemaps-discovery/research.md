# Research: Sitemaps, robots.txt, and Discovery Metadata

The second plan. The first one wrote files when they were asked for, and let extensions only declare; the user widened the scope on 2026-12-26.

## R1. Where the sitemap is stored

**Decision**: As one more kind of record in the content index: one for each finished file, and one, `made`, that says what the set was made from. All of a set are written in one commit, which also takes the former set away. They are a segment of their own, which is never merged into that of the content. Index schema 16.

**Rationale**: The user wants it in the index. A commit is whole or not there, also when the power fails. The records of the content are not touched, and those who read them notice nothing. `whisper rebuild-index` removes the sitemap with the rest. The rebuild of a starting server, which every new commit causes, takes it over, unless a file is damaged: its key says whether it is still right, so that a commit that changes nothing of it leads to no writing (R2).

**Measured** (scratch project, `tantivy` 0.27, release build, Apple silicon, files of 235 KB):

| | 10,000 items, 5 files | 100,000 items, 50 files |
| - | - | - |
| Write a whole set, with the former one taken away | 72 ms | 75 ms |
| Read one file | 0.33 ms | 0.31 ms |
| Find one record of the content, without and with a sitemap in the index | 176 and 173 ns | 137 and 165 ns |
| Check every file of the index, as each start does | 0.07 ms | 0.4 ms |
| Memory of the process after three writings (the peak was not measured) | 3 MB more | 13 MB more |

A page finds some dozens of records, so a sitemap costs it about a microsecond at most.

**Measured with the real reader** (T002, the same machine, best of 15 runs; all at once in µs, first without a sitemap):

| | 10,000 items | 100,000 items |
| - | - | - |
| The newest 10 posts | 5.96 → 6.19 | 4.70 → 5.04 |
| Page 100 of the posts | 397 → 424 | 286 → 312 |
| The items before and after one | 4.67 → 5.24 | 4.39 → 4.81 |
| The same three, when lists skip the segment of the sitemap | 6.18 → 6.11, 410 → 407, 4.91 → 4.85 | 4.94 → 4.88, 292 → 292, 4.38 → 4.35 |
| Open the index | 0.49 → 0.63 ms | 2.1 → 2.3 ms |
| Peak memory while a set is written | 13 MB more | 31 MB more |

Lists that look into both segments are 1 to 18 % slower, as the quick way for a single segment is lost. So the reader sorts the segments when it is opened: one that has only the sitemap is no part of the lists, the records, or the searches of content. Then nothing measured is slower. How: the keys of the sitemap's records come after all others, so the first key of a segment tells. Searching was not measured by itself; it goes by the same list of segments.

**Alternatives**: files beside the index need their own rules for power failures and other processes. A second index in a folder below it would be as quick, and is one more thing to open, check, and lock. It is the way out if the lists of the content turn out slower.

## R2. When it is written

**Decision**: `made` has a *key* and the moment until which the set holds. The key is the fingerprint of the configuration, the environment, the extensions with their settings and grants, the digest of the content, and the version of WhisperCMS. When a server has started, and at each moment at which something becomes visible, a thread compares:

| Stored | What is served | What is done |
| ------ | -------------- | ------------ |
| Same key, still holds | It | Nothing, until the next moment |
| Same key, a moment has passed | It, until the new one is stored | A new one is written |
| Another key, none, or a clock that went back | 503 with `Retry-After: 10` | A new one is written |

The set is made for the last moment at which something became visible, not for the present one. So a server that was restarted gives the same bytes as one that kept running.

**Rationale**: This is FR-030 and FR-031 as they stand. A request only reads. The commit is not in the key: one that changes only a file outside content and configuration changes nothing. The former set after a passed moment lacks something new, and has nothing that is hidden.

The thread sleeps until the next moment, which `ContentIndex::next_change` gives. But it looks at the clock and at what is stored every 30 seconds, which reads one small file: a clock can be set, a computer can sleep, and a rebuild of the index removes the sitemap. Feature 39 will wake it for changed content.

If the index is locked by a rebuild, or the disk is full, it tries again after 10 seconds, then after twice as long each time, up to 10 minutes. The log says so once. The other way round, `whisper rebuild-index` waits while a server writes its sitemap, which has a lock of its own for that; it fails only for another rebuild.

## R3. How it is written

**Decision**: One pass over what visitors see, in this order: the front page and listings; items by type, oldest first; terms by taxonomy; authors; what extensions add. Entries are taken in groups of 20, shown to the filters, and written into a file until it has 2,000 addresses or 1 MiB. A finished file goes into the open commit at once, so memory does not grow with the site. A file is stored in pieces of 16 KiB and sent piece by piece: sent whole, 50 crawlers made the server grow by some 60 MB on Linux, where the C library keeps freed memory for each thread. When another sitemap comes between finding a file and opening it, the crawler is asked to come back, as while one is written.

- Items: `visible` in windows of 2,000, and `children` for types with a hierarchy. *Changed on 2026-12-28*: `visible_count` says how many there are. Finding that out from `visible` read the list some 25 times for each writing, which was a fifth of a swap of configurations on a site with 10,000 posts.
- Terms and authors, with the number of their visible items: counted while passing the items.
- Up to 2,000 addresses in all: only `sitemap.xml`. More: that is an index of `sitemap-items-<type>-<n>.xml`, `sitemap-terms-<taxonomy>-<n>.xml`, `sitemap-authors-<n>.xml`, and `sitemap-site-<n>.xml`. The entries are kept until there are more than 2,000, as only then it is known.
- An address of 2,048 characters or more is left out, as the protocol forbids it. The log has their number.
- The front page and the posts page: what these addresses show depends on the moment, which `Visitors` knows. The stored addresses of both pages are skipped among the pages; while the front page is not in force, the posts page is an ordinary page.

**Rationale**: 2,000 is WordPress's number. Oldest first, a new post changes only the last file of its type, and crawlers do not have to read the others again.

**Alternatives**: a list by moment in the index, as in the first plan: it made writing quick at each request, at the price of a larger index for every site. With one writing for each change it is not needed.

## R4. Filters

**Decision**: Two new events, `sitemap.entries` and `sitemap.additions`, for themes and plugins with the new capability `guide-crawlers`, and one new call, `whispercms:sitemap.answer`.

- `sitemap.entries` has up to 20 entries, each with its kind, type, address, date, and for a term, author, or listing the number of its items. The handler answers which ones to leave out. Extensions are asked in their usual order, each only about what is left; the theme comes last.
- Themes have no events today (`theme-events`). They may have these two, and no other. Only the theme that the site names is asked. A child theme has no code, so its parent's filter holds. The bus already keeps the theme's module, so it can call it.
- `sitemap.additions` asks once for addresses to add. The handler can say that it has more, and is asked again with the next number: at most 1,000 at a time, and 10,000 in all.
- In the SDKs it is one function for one entry, and the SDK does the groups. `entry.item()` gives the details of an item (R6).
- A call gets what an invocation may take: 20,000,000 units of work, and 100 milliseconds of processor time.
- When that was too much for 20 entries, the extension is asked again about 5 at a time, and then about one. Only a single entry that is too much is a failure. So a plugin that reads long texts works, though its author never thought of groups.
- Filters read the index with a reader of their own (`SiteReader::apart`), so they never take a cached page away from visitors. What they are asked is counted beside the events of visitors (`InPassing`), not among them.

**Rationale**: Principle IX wants typed events and answers that the host checks. One call for each entry would cost starting an instance 10,000 times; 2,000 entries in one call would not fit into its budget if it reads the text of each. With 20, 10,000 items are 500 calls.

**Failure**: When a filter fails, exceeds a limit, or gives an answer that is not valid, the writing begins again without anything of this extension. So the sitemap is with all of its decisions or with none. The failure counts towards quarantine as any other. What was left out is in `made`, and the log says it at once and at each start. It is asked again when something changes. If there is no free place, the same call is repeated, as that is nobody's fault.

**Other work goes first**: filters have a sandbox of their own, so they never take the place of a page's handler or an endpoint. One call runs at a time. On a computer with a single processor, the thread rests after each call for as long as it took.

**Alternatives**: a declaration, as in the first plan: it cannot decide by code. A handler that gets each file as text: 235 KB in and out, and it could make it invalid.

## R5. What can be added

An address is used only if visitors find something there and the sitemap does not deal with it itself: a route of the active theme, an endpoint that answers `GET`, or an archive of a date. Endpoints are at the top of the host, so a site with a path in its base address has none in its sitemap. An item, term, author, or listing is there already, or hidden, or left out by the owner; a search, a feed, and what leads elsewhere are left out. For the extension a hidden item and nothing at all are the same: the log of the site says why something was left out, and the extension is not told.

Filters are asked about added addresses as about all others. The front page stays whatever they say.

## R6. Published content for plugins

**Decision**: The capability `read-content` and its calls, `whispercms:content.find` and `read`, are open to plugins: in handlers of `request.received`, `content.resolved`, `response.answering`, and of the events that these cause; in endpoints; and in filters. The lookups are those of themes, with three differences:

- One is new, for both: `shown` gives the item of the page, or in a filter the entry with a number, without its address having to be found again.
- One value is new, for both: `text`, the text of the body without markup, up to 64 KiB; `text_cut` says that it was longer.
- A plugin does not get `body`. It would need HTML only to take it apart, and `text` is what it is after. A theme passes a body on to its template, which a plugin does not have. `menu` finds nothing, as places for menus belong to themes.

The data of events stay as they are. A plugin that does not ask pays nothing (FR-035), and old plugins get what they got.

**Rationale**: `Asking`, which answers themes, sees the site through `Visitors`, for one moment. There is one place that decides what is hidden, and it has been tested since feature 25. It moves from `themes` to a place of its own, and themes and plugins both use it.

After the answer (`response.sent`), at start, and in outcomes of services there is no lookup: these belong to no page and no moment.

**The text** is made from the stored HTML when asked. That HTML was cleaned by WhisperCMS and is well-formed, so taking the tags out is a short, total function in `domain`. A test compares it with the text that the search takes from the same content.

**Limits**: 20 lookups for each call as for themes, 100 in a filter, as it has 20 entries; 8 MiB of texts together. The work of a lookup is counted for the plugin, as it is for themes. Lookups by words wait for a place among the searches, as today.

**Caching**: what plugins propose is worked out for each answer today, so nothing that is kept becomes wrong.

## R7. How the bus gets at the content

**Decision**: `EventBus` does not learn of the index. Who drives a request, `adapter-http`, gives `propose`, `answer`, and `endpoint` a `Reading`: a small trait that makes the `Surroundings` for one call, of the request's moment and item. `Answers` makes it. It is generic, so a site without such a plugin has no cost, and it is made only when a plugin asks.

**Alternatives**: giving the bus the index would tie extensions to serving, against the direction of Principle I's circles.

## R8. The SEO plugin of the guide

One plugin in both languages, which the tests take from the text of the guide: a description from the excerpt or else the text; `og:` values from title, address, and picture; the field `unlisted` that sends `noindex` and leaves the item out; and tags with a single post that are left out. All that it proposes exists since feature 26. It shows what SC-014 wants, and is the measure for whether the interface is enough.

## R9. Tests of extensions

Tests of themes name a `site`, a folder with content. Tests of plugins can do so too, with the item that a page shows. A new step `sitemap = true` writes the sitemap of the test's site and says what is left out, added, and refused.

## R10. robots.txt

**Decision**: Written once at start from the configuration and the declarations. Rules for all crawlers are repeated for each named one, with `/_whisper/`.

**Rationale**: A crawler that finds its name ignores the rules for all (RFC 9309, 2.2.1). An owner who adds one rule for one crawler would otherwise open everything else to it without knowing. `allow` for a named crawler wins over a `disallow` of the same length, so exceptions stay possible.

Owners may use `*` and `$`. Settings are limited so that the file stays below 500 KiB: 100 named crawlers, 100 rules for each, 500 bytes for a rule, and 200 KiB in all after repeating. What extensions add must fit into the rest, or it is left out.

**Extensions declare their rules** in the table `[discovery]` of the manifest: only `disallow`, and a named crawler may be shut out of everything, all crawlers may not. A rule that is longer than an `allow` of the owner could overrule it, as the longest rule wins (RFC 9309). It is left out unless neither has a `*` or `$` and neither begins with the other. So robots.txt never waits for code (FR-012, FR-036).

## R11. Kept out

**Decision**: `X-Robots-Tag: noindex, nofollow`, WordPress's words, added at the one place that every answer of the server passes: also health, errors, redirects, files, `304`, endpoints of plugins, and the port that leads to HTTPS. Pages say it in `discovery.robots` too.

**Rationale**: A header needs no theme and works for pictures. If a theme or plugin says something else as well, crawlers follow the strictest.

What is no HTTP at all is answered by the HTTP library before this place. No crawler sends that.

**Which environment**: `domain` decides by FR-015 from the configuration. `serve` knows which environment it serves. An unclear public environment is an error of the configuration, `no-public-environment`, and so is a name that the site does not have, `unknown-environment`.

## R12. Metadata in templates

**Decision**: One more value beside `menus` and `regions`: `discovery`. `{{ discovery.head }}` writes everything; `canonical`, `icon`, and `robots` are the single values. A value of that name that a theme gives itself wins, so old themes stay as they are.

- `canonical` comes from the address that was found, which is already the canonical one with its page number.
- `robots` is `max-image-preview:large`; `noindex` on the search page; `noindex, nofollow` when kept out; nothing on error pages.

**Alternatives**: Inserting it without the theme, as plugins' proposals are: a theme that writes its own would have it twice, and FR-023 forbids to change old ones.

## R13. One canonical address

**Decision**: The step that finds the places of a page for proposals also finds each `<link>` in the head whose only relation is `canonical`. If a plugin's proposal for one is accepted, those are taken out and the proposed one goes in. A proposed header `Link` with that relation counts as one. Of several proposals the first wins; the others get the decision `conflict`.

**Rationale**: It works for the one line, for a theme that writes the link itself, and for old themes. Only pages with such a proposal pay for it.

## R14. The icon

**Decision**: `site.icon` in `site.toml`, a reference as for `featured_image`. The check looks for a local one among the listed files and reads its beginning: the signature of PNG, then the size by the port `PictureReader`. Pages get `rel="icon"` for the file, one for each narrower variant if `media.variants` makes them, and `rel="apple-touch-icon"` with the smallest that has 180 pixels, or the file. `/favicon.ico` leads there with 302.

**Rationale**: Nothing new is needed: feature 37 has the references, the reader, and the variants. A size is read once, at start.

## R15. Which answer wins

**Decision**: `sitemap.xml`, its files, `robots.txt`, and `favicon.ico` come first, while they exist. Redirects from them and routes there are reported as addresses in reserved places, as those of dates and feeds are. The old addresses of WordPress come last, so that an owner's own redirect from them works.

Without an icon, with the sitemap turned off, or below a path, the address is free. Turning search engines away does not free it, so that the check gives the same for each environment.

## R16. Sources

The sitemap protocol (sitemaps.org); RFC 9309; Google's pages on sitemaps, `X-Robots-Tag`, and favicons; WordPress's `WP_Sitemaps`, `wp_robots`, and `wp_site_icon`. That WordPress core writes `max-image-preview:large` was not found on a page that still exists; it is from memory.
