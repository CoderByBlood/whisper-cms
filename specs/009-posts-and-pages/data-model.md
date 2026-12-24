# Data Model: Posts and Pages

Types are listed by crate. All are new unless marked "changed". Every type is immutable once built;
every constructor that can fail returns `InvalidValue` (domain) or problems (application).

## Domain (`domain::content`)

- **`ContentKind`**: `Post`, `Page`. `folder()`: `posts`, `pages`; `name()`; converts into
  `policy::ItemKind`.
- **`ContentPath`**: an item's path within its kind's folder, without `.md`, such as `about/team`.
  Every component is valid in a `RepositoryPath`; kept in NFC (research R6).
- **`ContentId`**: `kind` and `path`. Displays as `content/pages/about/team.md`. Ordered by kind,
  then path in byte order.
- **`ContentTitle`**: 1–200 characters, one line, no control characters, no surrounding whitespace.
- **`Slug`**: 1–100 characters; the rule of research R6. `from_file_name(&str)` gives the default;
  `suggest(&str) -> Option<Slug>` the closest valid slug.
- **`ContentStatus`**: `Draft` (default), `Published`; converts into `policy::Status`. Feature 11 adds
  the others.
- **`Excerpt`**: 1–1,000 characters of text after surrounding whitespace is removed; no control
  characters except line feeds.
- **`FeaturedImage`**: `Media(RepositoryPath)`, relative to `media/`, or `Address(url)`, an absolute
  `https` address without a user name or password, at most 2,048 characters.
- **`WrittenDate`**: `Day`, `Local`, or `Exact` (with an offset), as somebody wrote it. Parses and
  displays TOML's date-time forms; a time without a day is refused.
- **`ContentDate`**: a `Timestamp`, always displayed in UTC (research R5). `parse` reads
  UTC only, as files hold it; `new` takes a `WrittenDate` of any form, in a time zone.
  `new(written, &TimeZoneName)`.
- **`Dates`**: `date: Option<ContentDate>`, `updated: Option<ContentDate>`. `updated` needs `date` and
  is not before it.
- **`Details`**: what every item has: `title`, `slug`, `status`, `author: IdentityName`, `dates`,
  `excerpt`, `featured_image`.
- **`Post`**: `path`, `Details`, `sticky: bool`. A published post has a date.
- **`Page`**: `path`, `Details`, `parent: Option<ContentPath>`.
- **`ContentItem`**: `Post(Post)` or `Page(Page)`. `id()`, `details()`, `owner() -> IdentityId` (its
  author, for policy questions).
- **`ContentSet`**: items that fit together. `check(items, others, authors) -> (ContentSet,
  Vec<ContentConflict>)`; `posts()`, `pages()`, `get(&ContentId)`, `ancestors(&ContentPath)`, nearest
  first. Items with a conflict are left out; a page whose parent has one is kept, and its ancestors
  stop there. Conflicts come in identity order, whatever the order of the items.
- **`ContentConflict`**: `index` (the item's place in the list checked), `id`, and `conflict`, a
  `Conflict`, one of (where `other` is the first other item in identity order):
  - `DuplicateSlug { slug, other }`: among posts, or among pages with the same parent; given for each
    file
  - `DuplicatePath { other }`: paths equal when case and composed form are ignored; given for each
    file
  - `UnknownAuthor { author }`
  - `UnknownParent { parent, is_post }`
  - `PageCycle { pages }`: given for each page in the loop, never for pages below it; `pages` is
    shared by the loop's pages and starts with the first in path order
  - `PageTooDeep { levels }`: more than 10 levels
- **`InvalidValue`** (changed): `Slug { suggestion }`, `Status`, `Date`, `NotUtc`, `NoSuchLocalTime`,
  `AmbiguousLocalTime`, `UpdatedBeforeDate`, `UpdatedWithoutDate`, `PublishedWithoutDate`,
  `FeaturedImage`.

## Application

### `application::content`

- **`FrontMatterFormat`**: `Toml` (`+++`), `Yaml` (`---`).
- **`Split`**: `format`, `front_matter: &str`, `body: &str`. `split(&[u8]) -> Result<Split,
  SplitError>`: research R4. `SplitError` covers size, encoding, byte-order mark, and a missing or
  unclosed block.
- **`ContentFile`**: `format`, `item: ContentItem`, `body: String`.
- **`POST_SCHEMA`**, **`PAGE_SCHEMA`**, **`CONTENT_SCHEMA_VERSION`** (2; 1 before dates were in UTC only): the table below. Each field's
  `summary` states its allowed values, and `docs/guide/content.md` shows the same text (FR-011).
- **`ContentEntry`**: `path` and `kind`: `File`, `Link`, `Unreadable(reason)` (a folder that cannot
  be read, which is not entered), or `Other`.
- **`CheckedContent`**: `set: ContentSet` of the valid items, and `invalid: Option<Invalid>`.

| Field | Type | Post | Page | Default |
| ----- | ---- | ---- | ---- | ------- |
| `title` | string | required | required | — |
| `slug` | string | optional | optional | the file name |
| `status` | string | optional | optional | `"draft"` |
| `author` | string | required | required | — |
| `date` | date-time, UTC | required when published | optional | — |
| `updated` | date-time, UTC | optional | optional | — |
| `excerpt` | string | optional | optional | — |
| `featured_image` | string | optional | optional | — |
| `sticky` | boolean | optional | refused | `false` |
| `parent` | string | refused | optional | — |

### Changed

- **`configuration::Value`**: `Nothing`, for YAML's empty values (research R2).
- **`configuration::FieldKind`**: `DateTime`.
- **`configuration::ProblemCode`**: the codes of research R10.
- **`telemetry::catalogue`**: `CONTENT_ITEMS` (research R12).

## States of a file

A file under `content/` is *ignored* (dot name), *unexpected* (a problem, not read), *unreadable*
(size, encoding, front matter), *invalid* (its own fields), *in conflict* (the whole site), or
*valid*. Only valid items are in the returned set. An unreadable or invalid file still counts as
existing when parents are checked.
