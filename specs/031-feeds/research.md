# Research: Feeds

Measured on the development machine on 2026-12-25 unless a line says otherwise. What is still an estimate says so.

## R1. How a feed is found

**Decision**: A feed is not stored. The address resolver takes a feed's ending off the path, resolves the rest as it does today, and adds the ending again.

| Path ends in | Format | Address |
| ------------ | ------ | ------- |
| `feed/` | RSS | the canonical one |
| `feed/atom/` | Atom | the canonical one |
| `feed/rss2/`, `feed/rss/`, `feed/rdf/` | RSS | redirects (301) to `feed/` |

- The rest must be the home address, the listing of a declared type, a term, or an author. A page, an item, a date, a search, and a numbered page have no feed: 404.
- A redirect of the archive holds for its feeds: declared ones to an address of the site, and automatic ones. A declared redirect to another site does not: nobody knows whether there is a feed.
- Stored addresses win, as they do over numbered pages. Validation reports them (R3).
- `/?feed=rss2`, `rss`, `rdf`, and `atom` at the home address redirect to the feed, without this parameter. Any other value is ignored, as today.

**Rationale**: The feed exists exactly when its page does (FR-002), a changed slug carries over (FR-012), and the index does not grow.

**Alternatives**: feed addresses in the index: two more records for each term and author, and a second truth about what exists.

## R2. Order, and items without a date

**Decision**: The newest first by date, then as listings order them, without regard to `sticky`. The items of a term of several kinds are merged by date. **An item without a date is not in a feed.**

**Rationale**: Only items of hierarchical types can lack a date (`Status::needs_date`). A feed is a sequence in time, Atom and most readers need a date, and any made-up one would be wrong or would change. The feed itself still exists when its archive does (spec change 1).

For hierarchical kinds the index has no list by date. Their items are read through the list of the term or type and sorted. *Cost*: it grows with the number of such items in this term. It is measured with 10,000 of them; if it breaks SC-001, the fix is a list by date in the index, not a different target.

## R3. Settings, and what is in the way

**Decision**: `[feeds]` with `enabled`, `base`, `entries`, and `text`. `Permalinks` gets `feeds: Option<Segment>`, as it has `search`, so the index schema becomes 11. The number and the text are read from the configuration when a feed is made.

Validation reports what has the address of a feed, home, type, term, or author, in either format or at an alternate address: content, listings, archives, declared redirects, and a theme's own addresses (FR-018). The word also takes part in the check of bases that are equal.

A changed word does not redirect the old addresses. The guide says to add a redirect for the site's feed.

## R4. Identity

**Decision**: `urn:uuid:` and a version 8 UUID (RFC 9562), made of a SHA-256 over: a fixed name, the site's host with its port if it is not the usual one, the site's base path, the kind, and the path of the item's file. Feeds get one made the same way from what they list, not from their address. In RSS, `isPermaLink="false"`.

**Rationale**: It survives every change that FR-010 names, needs no state, is the same in both formats, and does not show the name of the file. The scheme is left out, so `http` to `https` keeps it. `sha2` is in `domain` already.

**Alternatives**: the address (changes with the structure); a `tag:` address (needs a date at which the owner had the name, and shows the path); an identity written into the front matter (every file would have to be changed, and copying a post would copy it).

## R5. How the built-in feed is made

**Decision**: Two templates in the binary, `feed.rss.xml` and `feed.atom.xml`, by the same engine and with the same XML escaping as a theme's (R6). No code or file of an extension is involved (FR-025).

- **RSS 2.0**: `title`, `link`, `description` (the title if there is none), `language`, `lastBuildDate`, `atom:link rel="self"`; for each item `title`, `link`, `guid`, `pubDate`, `dc:creator`, `category`, `description` (the summary), and with full texts `content:encoded` after it, in the order that the [RSS profile](https://www.rssboard.org/rss-profile) advises.
- **Atom 1.0**: `xml:lang`, `title`, `subtitle`, `id`, `updated`, `link` to itself and to its page; for each entry `id`, `title`, `link`, `published`, `updated`, `author`, `category`, `summary`, and with full texts `content type="html"`.
- RSS has no place for the date of an entry's last update. `lastBuildDate` counts it.
- The feed's date is the latest date in it, publication or update. Without entries, Atom has 1970-01-01T00:00:00Z, because the format needs a date and any other one would tell something; RSS has none.
- Dates are in UTC. RSS writes them with `+0000`.

## R6. Templates that make XML

**Decision**: A theme's file below `templates/` that ends in `.xml` is an XML template, and its name keeps the ending: `feed.xml`. A small reader of our own finds the place of each value when the theme is compiled, as the HTML reader does.

- A value may stand in text and in a quoted attribute. Both are escaped, and characters that XML cannot hold are left out. A value in a comment, CDATA, a processing instruction, or the name of an element or attribute is refused when the theme is built, with its position.
- HTML of the site is escaped like everything else: feeds carry HTML as text. The filter `safe` does not exist for XML.
- XML templates extend and include only XML templates, and HTML ones only HTML. The route decides which kind an answer needs.
- `{{ date | rss_date }}` writes a date as RSS needs it, and `{{ date | atom_date }}` as Atom does. The existing `date` filter uses the site's time zone, and the names of the days must be English.

**Alternatives**: a crate that writes XML from a description of the feed: themes would lose their templates, which is what the user asked for. Escaping without looking at the place: a value in a tag name could then make a broken feed, found only when a reader asks.

## R7. What a handler for feeds gets

**Decision**: `found` has the kind `feed`, the format, what it lists, its title, addresses, identity, and date, and `items` as in a listing, each also with `identity`, `summary` (HTML that WhisperCMS made of the excerpt), and `body` if the feed has full texts. Every address in `found`, `site`, and lookups is a whole one here.

`body` is missing when the owner chose summaries (so a theme cannot send the full text by mistake) or when the size limit is passed (R10). Bodies are handed over as references, so 100 of them cost the module nothing.

Pages get `site.feeds` and `found.feeds`, each with `rss` and `atom`; missing when there are none (FR-019).

## R8. Addresses in texts

**Decision**: A pure function in `domain::html` makes the addresses of cleaned HTML whole: `/…` gets the site's origin, `#x` the address of the entry before it. The attributes are those that the sanitizer checks, `srcset` included. The cleaner only lets through absolute addresses, `/…`, and `#…`, and always writes HTML in one form, so a scan is enough. A property test compares it with `html5ever`.

**Alternatives**: storing a second HTML in the index: doubles it for something that a scan does when it is asked for. *To be measured*: 1 MB of texts.

## R9. Routes

**Decision**: `GET feed` for both formats, `GET feed:rss` and `GET feed:atom` for one; the more specific one wins. `fallback` is never asked. Feeds at addresses of a theme's own are `GET feed:rss /podcast/`: the format is known before the handler runs, so the right data, checks, events, and proposals apply. One route has one format.

## R10. Greatest size

**Decision**

| What | At most |
| ---- | ------- |
| A whole feed, with what plugins add | 4 MiB |
| All texts together, escaped | 2 MiB |
| The rest of one entry of the built-in feed, escaped | 16 KiB |

Texts are taken from the newest entry on. One that does not fit is replaced by the summary, and later ones that fit still get in. A summary that WhisperCMS makes for a feed has at most 1,000 characters. An item may have any number of terms: the names that do not fit into the 16 KiB are left out, which takes hundreds (spec change 3).

100 entries: 1.6 MiB + 2 MiB + the head + 128 KiB of insertions is under 4 MiB, so the built-in feed always arrives. A test makes this worst case. Templates may write 8 MiB, and a theme's feed over 4 MiB is a failure.

## R11. The check of a finished feed

**Decision**: A new port `FeedMarkup` in `application`, implemented in `adapter-markup` with **`roxmltree`** 0.21. Every feed that a theme made or that has insertions is checked before anything is sent. A built-in feed without insertions is not: tests prove it for 10,000 random sites.

It checks: well-formed XML without a document type or processing instructions; the root and namespace of the format; the elements that the format needs, how often, and their dates and addresses; an identity for each entry, given by WhisperCMS for this answer and used once; no element of XHTML, SVG, or MathML, and none called `script`; HTML inside texts permitted by the rules of content, with whole addresses; the greatest size.

Texts that WhisperCMS handed over are recognized by being equal and are not cleaned again.

Since 2026-12-25, long ones are recognized before the feed is parsed, and the parser gets the feed without them (`adapter-markup/src/feed/short.rs`). Such a text is all that is between the tag of a text and its end tag, in a feed without comments and CDATA, so if what is left keeps to the rules, the whole does. If it does not, the whole is parsed, which also says where the fault is. 10,000 random feeds are checked both ways.

| | `roxmltree` 0.21.3 | `quick-xml` 0.43.0 |
| - | - | - |
| 21 documents that must be refused | all 21 | 4 |
| 1.2 MB, 100 entries | 3.2 ms | 1.0 ms |
| 123 KB, 10 entries | 0.51 ms | 0.14 ms |
| 100,000 elements inside each other | read, no overflow | not tried |
| Gives places in the text, and namespaces | yes | places; namespaces by another reader |
| `unsafe` | forbidden | forbidden |
| New crates | itself (`memchr` is there) | itself |

The 17 that `quick-xml` let through include two roots, control characters, unknown entities, names that begin with a digit, and unknown prefixes. It says that it does not check them. FR-007 needs all of them, so the difference of 2 ms for the largest feed would be paid by rules that we would have to write.

`roxmltree`: MIT or Apache-2.0, two owners, released 2026-12-11, 68 million downloads in 90 days, no advisories. It reads a document that says it is UTF-16 as the text it got, so our check allows only UTF-8 or nothing there.

**Alternatives**: writing the reader ourselves is against III.2. `atom_syndication` and `rss` read into fields of their own and are lenient.

## R12. What plugins can add

**Decision**: New places beside those of pages: `feed`, `entry`, `entry-text-start`, `entry-text-end`. `feed` and `entry` take one element of a fixed table ([host-interface](contracts/host-interface.md)); the other two take HTML by the rules of content.

- An element has text, attributes, and at most one level inside it, each checked by its sort: words, an address, a number, a choice, a media type, a language, a duration, a date.
- The namespace comes from WhisperCMS.
- An element that may be there once and is there already is a conflict: the feed's own wins, then the first plugin's.
- Addresses begin with `/` or `https://`; those with `/` become whole ones.
- For `entry…`, the conditions `kinds` and `path` are about the entry's own page; for `feed`, about the page that it belongs to. A new condition `format` is for one format.
- HTML goes to the full text, or to the summary if there is no full text.
- After all insertions, the feed is checked again (R11), since 2026-12-25 without the texts of entries that were there before, as the first check read them; what was added to them is checked. The tests also check the whole. If it fails, which a test with 10,000 random proposals says does not happen, the feed without insertions is sent and the log says so.

The table was read from the sources on 2026-12-25: [Apple's guide to RSS](https://help.apple.com/itc/podcasts_connect/en.lproj/itcb54353390.html), the [podcast namespace](https://github.com/Podcastindex-org/podcast-namespace/tree/main/docs/tags), and the [RSS 2.0 specification](https://www.rssboard.org/rss-specification).

**Left out**: `itunes:owner` and the `owner` of `podcast:locked`, which publish an e-mail address. Apple's guide offers `podcast:txt` to prove who owns a podcast. A theme's template can still have them.

**Alternatives**: any XML that is well formed: nobody could say what a feed then means, and two plugins could contradict each other without a conflict.

## R13. When proposals apply

**Decision**: To the theme's feed, and to the built-in one while the active theme works, that is, it is loaded and not in quarantine. Its `[accepts]` decides, and `[accepts.feeds]` may say otherwise for feeds. Whether a theme is in quarantine is read from its state without running it. An accepted status gives that status and a line of text; the theme is not asked and there is no feed.

If the theme fails on this request, insertions are not used, as on built-in pages (FR-032).

## R14. Sending

- `application/rss+xml; charset=utf-8` and `application/atom+xml; charset=utf-8`.
- `ETag` is a digest of what is sent; `If-None-Match` gives 304. `Cache-Control: no-cache`, so a reader asks each time and mostly gets 304. This also holds for the built-in feed, unlike built-in pages. There is no `Last-Modified`: a scheduled item or a new theme changes a feed without a later date in it.
- The content security policy allows nothing: `default-src 'none'; frame-ancestors 'none'; sandbox`. Extensions cannot loosen it.

## R15. Load

**Decision**: Making a feed takes one of the places of searches: at most half of the processors, and at most eight, 48 waiting. Whoever waits longer than a second gets 503 with `Retry-After`, as for searches (spec change 2). A search by words inside a feed's handler uses the place that the feed has.

**Rationale**: The largest feed reads 100 texts and is checked. *Estimate*: 5 to 15 ms, and under 5 ms for the usual one. 64 threads answer requests, so 50 readers of the largest feed would slow pages without this (SC-002).

**Alternatives**: keeping finished feeds in memory: proposals and handlers may differ for each request, and a feed changes with the moment. It stays a possibility for the built-in feed if the measurements ask for it.

## R16. Events

**Decision**: The events of pages, with one more value, `feed`: `"rss"` or `"atom"`. `content.resolved` is for items and so does not happen for a feed, as it does not for a listing.
