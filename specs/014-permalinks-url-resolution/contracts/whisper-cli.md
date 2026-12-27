# CLI Contract: Permalinks and URL Resolution

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

## `whisper validate` (changed)

Checks `[permalinks]`, each type's `base` and `permalink`, and each taxonomy's `base` in
`site.toml`, then every item's address. New problems, each with file, line, column, field, and
help:

| Code | Where | Example message |
| ---- | ----- | --------------- |
| `bad-structure` | `site.toml`, `permalinks.posts` | `` `/{year}/{title}/` has an unknown token `{title}`; use one of {year}, {month}, {day}, {slug}, {author}, {category} `` |
| `bad-structure` | `site.toml`, `permalinks.posts` | `` `/{year}/{month}/` has no `{slug}`, so it cannot name each post `` |
| `bad-structure` | `site.toml`, `types.recipes.permalink` | `` `{category}` is only for posts; categories do not classify recipes `` |
| `same-base` | `site.toml`, `taxonomies.topics.base` | `` `taxonomies.topics.base` uses the same base as `permalinks.tag_base` `` |
| `invalid-value` | `site.toml`, `permalinks.per_page` | `` 0 is below the minimum, 1 `` |
| `address-collision` | both files | `` `/about/` is also the address of `content/recipes/about.md` `` |
| `address-collision` | an item | `` `/category/news/` is also the archive of the category `news` `` |
| `reserved-address` | an item | `` `/author/` is reserved for author archives (`permalinks.author_base`) `` |
| `reserved-address` | an item | `` `/2026/12/` has the shape of a date archive `` |
| `address-collision` | an item | `` `/search/` is also the search page (`search.base`) `` (feature 30) |
| `reserved-address` | an item | `` `/feed/` is the address of a feed (`feeds.base`) `` (feature 31) |
| `no-address` | a post | `` the post has no category and the site no default category, so `{category}` has no value `` |

Exit statuses are unchanged.

## `whisper rebuild-index` (changed)

Refuses a site with any of the problems above, as with every content problem. Reports the
schema version 5; JSON gains `addresses`, the count stored.

## `whisper content list [--at MOMENT] [--type KIND] [--format human|json]` (changed)

Each item's line ends with its address, written under the base address
(`https://example.com/2026/12/17/hello-world/`), or `(no address)`. JSON items gain `address`
(a string, or `null`). An index built with other permalinks is refused as built with another
configuration (`other_configuration`, exit 65), as an index built with other types is.

## `whisper address resolve <ADDRESS> [--at MOMENT] [--format human|json]` (new)

`ADDRESS` is a path (`/2026/12/17/hello-world/`) or a full address under the base address; a
query and fragment are ignored. `--at` defaults to now.

```text
$ whisper address resolve /2026/12/17/Hello-World
redirect  post 2026/hello-world  https://example.com/2026/12/17/hello-world/

$ whisper address resolve /category/guides/page/2/
found  category guides, page 2  https://example.com/category/guides/page/2/

$ whisper address resolve /2026/12/
found  posts of December 2026  https://example.com/2026/12/

$ whisper address resolve /2027/01/01/draft/
not found
```

JSON follows `docs/schemas/address-resolution.schema.json`:

```json
{"outcome": "found", "commit": "…", "moment": "2026-12-18T00:00:00Z",
 "target": {"type": "term", "taxonomy": "categories", "path": "guides"}, "page": 2,
 "address": "https://example.com/category/guides/page/2/"}
```

`target.type` is `item` (with `kind` and `path`), `term` (`taxonomy`, `path`), `listing`
(`kind`), `date` (`kind`, `year`, and `month` and `day` when given), or `author` (`kind`, `name`).
Later features added `search` (30), `feed` (`format`, and `of`, the target it belongs to; 31), and
`file` (`file`: `sitemap`, `robots`, or `icon`; 38), which has no `page`.
For `not_found`, `target`, `page`, and `address` are absent.

Exit 0 for `found`, `redirect`, and `not_found`. Refusals, as `content list`: bad options (2);
nothing checked out, a damaged repository, or no index, or one that is stale, damaged, or built
from another commit, time zone, or configuration (65); no repository (66); invalid
settings or `site.toml` (78).
