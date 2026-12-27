# CLI Contract: `whisper taxonomy list`, and taxonomies in `validate` and `rebuild-index`

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

## `whisper taxonomy list`

```text
whisper taxonomy list [--settings FILE] [--site-dir DIR] [--repository DIR] [--at MOMENT]
                      [--format human|json]
```

Options, the moment, the order of work, refusals, and exit statuses are those of `whisper content
list` (specs/011-publishing-states/contracts/whisper-cli.md). An index built with other taxonomy
declarations or another default category is refused as built with another configuration (65,
`other_configuration`; changed on 2026-12-18 by feature 13, before `other_taxonomies`).

### Human output

```text
moment: 2026-12-21T09:00:00+00:00 [UTC]

categories (Categories, hierarchical)
  guides             Guides       3 posts (2 visible)
    rust             Rust         2 posts (1 visible)
  news               News         1 post (1 visible)

tags (Tags)
  release            release      1 post (0 visible)    undefined

audience (Audience, posts and pages)
  beginners          Beginners    1 post (1 visible), 1 page (1 visible)
```

- Taxonomies: `categories`, `tags`, then the declared ones by slug; each with its name, and
  `hierarchical` and its kinds when they differ from posts only.
- Terms in path order, indented two spaces per level, by last slug; then the name, counts of the
  kinds the taxonomy classifies (including the term's descendants), and `undefined` for a used flat
  term that no file defines. A taxonomy with no terms shows `(no terms)`.

### JSON output

```json
{
  "commit": "…",
  "moment": "2026-12-21T09:00:00Z",
  "taxonomies": [
    {
      "slug": "categories", "name": "Categories", "hierarchical": true, "kinds": ["posts"],
      "terms": [
        { "path": "guides", "name": "Guides", "description": "How to do things.",
          "defined": true, "posts": 3, "pages": 0, "visible_posts": 2, "visible_pages": 0 }
      ]
    }
  ]
}
```

`description` is `null` when there is none. The listing also has `"outcome": "listed"`, and a
refusal is `{"outcome": "refused", "reason": "<kind>", "message": "…"}`, as for `whisper content
list`.

## `whisper validate`

Reports every new problem with the existing format (file, line, column, setting, code, help), in
path order with the other content problems. Taxonomy files are checked after the items, as a site
rule. Examples:

```text
content/posts/2026/hello.md:4:14: unknown-term: `categories` names `guide`, which is not a
  defined category
  help: did you mean `guides`? Terms are defined in `content/taxonomies/categories.toml`
content/taxonomies/categories.toml:9:8: missing-parent: the term `guides/rust` is below `guides`,
  which is not defined
  help: define `guides` in this file, or change the path
site.toml:12:1: reserved-name: `taxonomies.tags` is a built-in taxonomy
  help: choose another slug; `tags` is always available
```

## `whisper rebuild-index`

Unchanged options and statuses. The report gains `terms` (the number of terms indexed); the human
form adds `N terms`. `schema_version` rises, as with every change of the index's layout.
