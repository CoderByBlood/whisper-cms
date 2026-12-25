# Data Model: Feeds

Nothing new is stored. Everything below is made for a request, except the settings.

## `domain::feed`

| Type | What it is | Rules |
| ---- | ---------- | ----- |
| `FeedFormat` | `Rss` or `Atom` | Written `rss`, `atom` |
| `FeedOf` | What a feed lists | `Posts`, `Listing(kind)` of a declared type, `Term`, `Author`. Others cannot be made |
| `Feed` | `FeedOf` and `FeedFormat` | A theme's own feed address has only a format |
| `Identity` | The name of an entry or a feed | `urn:uuid:` with a version 8 UUID; only `of_item`, `of_feed`, and `of_address`, for a theme's own feed, make one (research R4) |
| `Element` | An element that a plugin adds | Only one of the table, with its attributes checked; at most one level inside |
| `FeedPlace` | `Feed`, `Entry`, `EntryTextStart`, `EntryTextEnd` | The first two take an `Element`, the others HTML |
| `FeedLimits` | 4 MiB, 2 MiB, 16 KiB, 1,000 characters | Research R10 |

## Settings

| Field | Type | Rule |
| ----- | ---- | ---- |
| `Permalinks.feeds` | `Option<Segment>` | `None`: off. Not equal to another base. Part of the index's build record, since schema 11 |
| `FeedSettings.entries` | number | 1 to 100, 10 if missing |
| `FeedSettings.text` | `Full` or `Summary` | `Full` if missing |

## `application::feeds`

| Type | What it is | Rules |
| ---- | ---------- | ----- |
| `Entry` | An item of a feed | Has a date, is visible at the moment, and has an `Identity`, a summary, and perhaps a whole text |
| `FeedFacts` | What handlers and the built-in templates get | At most `entries` of them, newest first; texts within the limit |
| `Handed`, `Found`, `FeedSource` | What a theme's handler is told, and what the feed lists | Made from `FeedFacts` |
| `Given` | What WhisperCMS gave for this answer | Identities and texts, lookups included; the check compares with it |
| `FeedFault` | Why a feed is not sent | Rule, line, column |
| `CheckedFeed` | A feed that passed | Only `FeedMarkup::check` makes one, and only this or a built-in feed can be sent |

## Changes elsewhere

- `Target::Feed(Feed)`; `Reserved::Feed`; `PageKind::Feed`.
- `TemplateName` may end in `.xml`. A `Template` knows whether it is XML or HTML.
- `AcceptanceRules` get rules for feeds, each of which is that for pages unless the theme says otherwise.
- `SearchPlaces` is shared by searches and feeds, and is renamed to `CostlyPlaces`.

## A request for a feed

```text
resolve ─ nothing ───────────────────────────────→ 404
   ├──── archive moved, or another spelling ─────→ redirect
   └ feed ─ request.received ─ status or redirect accepted → that
        └ place ─ none within 1 s ───────────────→ 503
            └ route? ─ no ──────────────┐
               yes                      │
               handler, template, check ┤ fails or in quarantine: counted, logged
                    │ good              ▼
                    │              built-in feed
                    └──────┬────────────┘
      response.answering ─ insertions and headers, if the theme works ─ the check again
                           └ ETag is known to the reader → 304, else 200 ─ response.sent
```
