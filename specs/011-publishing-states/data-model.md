# Data Model: Publishing States and Scheduling

Types this feature adds or changes. Each is constructed only with valid values; the rules here are
checked by constructors and tested through them. Decisions are in [research.md](research.md).

## domain::content

### `ContentStatus` (changed)

| Variant | Name | Date required | Visible to visitors |
|---------|------|---------------|---------------------|
| `Draft` (default) | `draft` | no | never |
| `Published` | `published` | posts: yes; pages: no | from its date; a page without a date always |
| `Scheduled` | `scheduled` | yes | from its date |
| `Private` | `private` | posts: yes; pages: no | never (signed-in admins only, later) |

- `parse(text)`: the four names; anything else is `InvalidValue::Status` (now without `later`),
  whose message lists the allowed values.
- `as_str()`: the name.
- `From<ContentStatus> for policy::Status`: one to one (FR-014).

### `Post::new`, `Page::new` (changed)

- `Post::new(path, details, sticky)`: `InvalidValue::StatusNeedsDate { status }` when the status is
  published, scheduled, or private and there is no `date` (replaces `PublishedWithoutDate`).
- `Page::new(path, details, parent)`: becomes fallible; `InvalidValue::StatusNeedsDate { status }`
  when the status is scheduled and there is no `date`.
- Both are reported by validation as `missing-setting` on the `date` field, with a message naming
  the status and its kind ("a scheduled page needs `date`, the moment it is published").

### `VisibleFrom` (new, `domain::content::visibility`)

```text
enum VisibleFrom { Never, Always, From(jiff::Timestamp) }
```

- `VisibleFrom::of(details: &Details) -> VisibleFrom`: an item's own value (research R1): `Never`
  for draft and private; `From(date)` for published and scheduled items with a date; `Always` for a
  published page without one.
- `later(self, other) -> VisibleFrom`: `Never` if either is `Never`; otherwise `Always` is the
  identity, and `From(a).later(From(b)) == From(max(a, b))`. Associative and commutative.
- `at(self, moment: jiff::Timestamp) -> bool`: `Never` → false; `Always` → true; `From(t)` →
  `t <= moment`.
- `instant(self) -> Option<jiff::Timestamp>`: `Some(t)` for `From(t)`.
- `Ord`: `Always < From(t) < Never`, with `From` by instant, so the later of two values is their
  maximum (`later` is `max`).

A page's stored value is `VisibleFrom::of(page).later(parent's stored value)`; a top page's is its
own. A post's is its own.

### `Sticky` (new, `domain::content::visibility`)

```text
enum Sticky { Any, Only, Not }
```

Which posts a listing takes: all, only sticky ones, or only the others.

## application::index

### `IndexedItem` (changed)

| Field | Type | Rule |
|-------|------|------|
| `item` | `ContentItem` | as before |
| `body` | `String` | as before |
| `visible_from` | `VisibleFrom` | for a post, `VisibleFrom::of(item)`; for a page, also no earlier than its ancestors' (R1). Decoding refuses a value that disagrees with the item's own status and date (`IndexError::Damaged`). |

`INDEX_SCHEMA_VERSION` = 2.

### `ContentIndex` (two new methods)

See [contracts/library-api.md](contracts/library-api.md).

## application::visibility (new)

### `Visitors<'a, I: ContentIndex>`

An index snapshot and a moment. Every answer is a function of the two (FR-006).

| Query | Answer |
|-------|--------|
| `latest_posts(offset, limit)` | visible sticky posts newest first, then the other visible posts newest first; positions count across both (FR-008, FR-009) |
| `posts(offset, limit)` | visible posts newest first, sticky or not |
| `post_by_slug(slug)` | the post, if it exists and is visible |
| `page_by_slug(parent, slug)` | the page, if it exists and is visible |
| `children(parent)` | the visible children, by slug |
| `next_change()` | the least instant after the moment at which an item becomes visible |

### `ContentListing` (new, the result of `list_content`)

| Field | Type |
|-------|------|
| `commit` | `CommitId` |
| `moment` | `jiff::Timestamp` |
| `posts`, `pages` | `Vec<ListedItem>`: identity, status, written date, sticky, `visible` |
| `next_change` | `Option<jiff::Timestamp>` |

### `ListError` (new)

| Variant | When | Exit status |
|---------|------|-------------|
| `Index(IndexError)` | the index is missing, stale, damaged, or in use | 65, 75 |
| `OtherCommit { index, checked_out }` | built from another commit than the one checked out | 65 |
| `OtherTimeZone { index, site }` | built with another time zone than `site.toml` names | 65 |

## State transitions

Statuses change only by commits. For one commit, an item's visibility changes at most once, from
hidden to visible, at its `From` instant; `Never` and `Always` never change.

```text
draft ──commit──▶ published/scheduled (date in future) ──moment reaches date──▶ visible
   ▲                         │
   └────────commit───────────┘           private ──▶ never visible to visitors
```
