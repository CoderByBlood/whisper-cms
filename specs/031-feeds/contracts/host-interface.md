# Contract: Host Interface 0.3.8

Older packages work unchanged, and are never asked for a feed.

## Themes

**Routes**: `GET feed`, `GET feed:rss`, `GET feed:atom`, and `GET feed:rss /podcast/` or `GET feed:atom /news/{name}/` for addresses of the theme's own. The more specific one wins. `fallback` is not asked.

**Every page**: `site.feeds` is `{"rss":"/feed/","atom":"/feed/atom/"}`. `found.feeds` is the same for a front page that shows the posts, a listing, a term, and an author. A page that the site chose as its front page has none. `site.feeds` is there whenever feeds are on, and `found.feeds` when the page has some.

**What was found**, for a feed. Every address here, in `site`, and in lookups is a whole one:

```json
{ "kind": "feed", "format": "rss", "of": "term",
  "term": { … }, "title": "Sailing", "description": "Boats and rivers",
  "address": "https://example.com/category/sailing/",
  "self": "https://example.com/category/sailing/feed/",
  "feeds": { "rss": "https://…", "atom": "https://…" },
  "identity": "urn:uuid:…", "updated": "2026-12-20T08:00:00Z",
  "items": [ { …, "identity": "urn:uuid:…", "summary": {"$value":"found.items.0.summary"}, "body": {"$value":"found.items.0.body"} } ] }
```

- `of` is `site`, `term`, `author`, `type`, or `address` for a theme's own. With `term`, `author`, or `type`, the value of that name says which. For `address` there are no `items`, `title`, or `updated`.
- `items` are as in a listing, at most as many as the owner chose. `summary` is HTML. `body` is missing if the owner chose summaries or the text would make the feed too large.
- `description` is HTML, and always there.
- `updated` is missing in a feed without items.
- `identity` and `summary` of items are there only for feeds.
- What a lookup finds has an `identity` too. With `bodies` it has `body`, unless the owner chose summaries.

**The answer** is that of a page, with a template whose name ends in `.xml`. A page's handler cannot answer with one, nor a feed's handler with another.

**What is checked** before a feed is sent. The theme failed if one does not hold:

| Rule | RSS 2.0 | Atom 1.0 |
| ---- | ------- | -------- |
| Well formed, UTF-8, no document type, no processing instruction; an XML declaration only as version 1.0 | ✓ | ✓ |
| Root | `rss` with `version="2.0"` and one `channel` | `feed` in `http://www.w3.org/2005/Atom` |
| The feed has, once each | `title`, `link`, `description` | `id`, `title`, `updated` |
| The feed's identity | — | `found.identity` |
| Each entry has, once each | `title` or `description`; `guid` | `id`, `title`, `updated`; an author, its own or the feed's |
| The entry's identity is one that this answer was given, and is there once | `guid` with `isPermaLink="false"` | `id` |
| Dates | RFC 822 with a four-digit year | RFC 3339 |
| Addresses, those in the attributes `href`, `src`, `url`, `uri`, and `img` of every element included | whole, `http`, `https`, or `mailto` | the same |
| HTML in texts | `description`, `content:encoded` | `summary`, `content`, `title`, with `type="html"`; `type="xhtml"` is refused |
| Nothing from XHTML, SVG, or MathML, and no element `script` | ✓ | ✓ |
| At most 4 MiB | ✓ | ✓ |

HTML that WhisperCMS made is taken as it is. Any other HTML may have only what content may have, and whole addresses.

## XML templates

Files below `templates/` that end in `.xml`. A value may stand in text and in quoted attributes, and is always escaped. Two more filters: `rss_date` and `atom_date`. A value elsewhere, and a mix of XML and HTML templates, are problems of the build with their place. A theme with XML templates and no route for feeds is refused (`feed-template`), and so is a package with such a route or `[accepts.feeds]` whose `host_interface` permits older hosts (`incompatible-host`).

## Plugins

`request.received`, `response.answering`, and `response.sent` have `"feed":"rss"` or `"atom"` for a feed, and `null` else. `content.resolved` is for items, so it does not happen.

```json
{"insert":"feed","element":"itunes:category","attributes":{"text":"Leisure"},"children":[{"element":"itunes:category","attributes":{"text":"Hobbies"}}]}
{"insert":"entry","element":"itunes:explicit","text":"false","when":{"kinds":["item:episodes"],"format":"rss"}}
{"insert":"entry-text-end","html":"<p>Written by hand.</p>"}
```

- `status`, `redirect`, and `header` are those of pages, for all requests that the handler sees, feeds included. Insertions for pages never get into a feed, nor the other way round (`not-here`).
- For `entry…`, `kinds` and `path` are about the entry's own page. For `feed`, `path` is about the page that the feed belongs to.
- Refusals are those of pages: `place` for a wrong place, `entry` for an element that is not in the table, `value`, `address`, `markup`, `too-large`. Scripts have no place.
- Limits are those of pages: 16 KiB for one and 128 KiB for all of a handler. In the feed, each entry's copy counts, up to 128 KiB in all.

### Elements

F: the feed, E: an entry. *1*: at most once, the feed's own wins. All text has at most 4,000 characters, words in attributes 128, unless the table says otherwise.

| Element | Where | Format | Text and attributes (*optional*) |
| ------- | ----- | ------ | --- |
| `link` | F, E | both | `rel` of `alternate`, `related`, `license`, `payment`, `via`, `hub` (F); `href`; *`type`*, *`title`*, *`hreflang`*. Written as `atom:link` in RSS |
| `category` | F, E | both | words |
| `copyright` | F *1* | both (`rights` in Atom) | words |
| `image` | F *1* | both (`logo` in Atom) | `url`. RSS also needs a title and a link, which WhisperCMS adds |
| `enclosure` | E *1* | both (a link in Atom) | `url`, `length` (number), `type` (media type) |
| `ttl` | F *1* | RSS | number of minutes |
| `dc:creator`, `dc:subject`, `dc:rights` | F, E | both | words |
| `sy:updatePeriod`, `sy:updateFrequency` | F *1* | both | `hourly` to `yearly`; number |
| `media:content` | E | both | `url`, *`type`*, *`medium`*, *`width`*, *`height`*, *`duration`* |
| `media:thumbnail` | E | both | `url`, *`width`*, *`height`* |
| `media:description`, `media:credit` | E *1* | both | words |
| `itunes:author`, `itunes:title`, `itunes:subtitle`, `itunes:summary` | F, E *1* | RSS | words |
| `itunes:image` | F, E *1* | RSS | `href` |
| `itunes:category` | F | RSS | `text`; one `itunes:category` inside |
| `itunes:explicit` | F, E *1* | RSS | `true` or `false` |
| `itunes:type` | F *1* | RSS | `episodic` or `serial` |
| `itunes:new-feed-url` | F *1* | RSS | an address |
| `itunes:block` | F, E *1* | RSS | `Yes` |
| `itunes:complete` | F *1* | RSS | `Yes` |
| `itunes:duration` | E *1* | RSS | seconds, or `[h:]mm:ss` |
| `itunes:episode`, `itunes:season` | E *1* | RSS | number from 1 |
| `itunes:episodeType` | E *1* | RSS | `full`, `trailer`, or `bonus` |
| `podcast:guid` | F *1* | RSS | a UUID |
| `podcast:locked` | F *1* | RSS | `yes` or `no` |
| `podcast:medium` | F *1* | RSS | `podcast`, `music`, `video`, `film`, `audiobook`, `newsletter`, `blog`, `course` |
| `podcast:funding` | F, E | RSS | words of at most 128; `url` |
| `podcast:person` | F, E | RSS | words of at most 128; *`role`*, *`group`*, *`img`*, *`href`* |
| `podcast:location` | F, E | RSS | words of at most 128; *`rel`* `subject` or `creator`, *`geo`*, *`osm`*, *`country`* |
| `podcast:license` | F, E *1* | RSS | words of at most 128; *`url`* |
| `podcast:txt` | F, E | RSS | words; *`purpose`* |
| `podcast:transcript` | E | RSS | `url`, `type`; *`language`*, *`rel`* `captions` |
| `podcast:chapters` | E *1* | RSS | `url`, `type` |
| `podcast:season` | E *1* | RSS | number; *`name`* |
| `podcast:episode` | E *1* | RSS | decimal number; *`display`* of at most 32 |

`rss_date`, `atom_date`, and these tables are the same in both SDKs, in test files, and on a server.
