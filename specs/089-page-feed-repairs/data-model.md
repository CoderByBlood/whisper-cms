# Data Model: Repairs to Pages and Feeds

## State of the guard (`adapter-templates`, private)

| Part | Before | Now |
| --- | --- | --- |
| Place in the HTML | as today | also *a name ended here*, with or without a space after it (R2) |
| Script | open or closed | plain, after `<!--`, after `<script` in that (R4) |
| Drawing | a depth | the names of the open elements since `<svg>`, `<math>`, `<select>`, or `<frameset>`, and whether they were closed in order (R5) |
| Uncertain | – | the reason and place after which every value is refused (R5) |
| Address | start or later | start, open, settled, forbidden, and an open character reference (R6) |
| `<meta>` | – | whether it can be a refresh, and whether `content` has a value (R7) |

Two states are the same place only if all of this is the same. A partial begins as text outside all of it.

Transitions of an address:

```text
start ──value──▶ open ──`/` `?` `#`──▶ settled
start ──letters──▶ start ──`:` after a permitted scheme──▶ settled
                        ──`:` after another──▶ forbidden
start with letters ──value──▶ open
open ──`:` or a reference other than `&amp;`──▶ problem
forbidden ──value──▶ problem
```

## `HtmxUse` (`domain::html`, new)

What an attribute of HTMX holds: `Code` or `Address`. Any other name has none.

## `IndexBuild` (`application::index`, changed)

| Field | Type | Rule |
| --- | --- | --- |
| `program` | text | the version of WhisperCMS that built the index; compared for equality only |

Written after `schema_version`. `INDEX_SCHEMA_VERSION` is 20.

## `IndexUse` (`application::serving`, changed)

`Reused`, `Updated`, `Built`, and new `Renewed`: built because another version of WhisperCMS made the one that was there.

## `Scan` (`adapter-markup`, private)

Also says where a comment starts that never ends.
