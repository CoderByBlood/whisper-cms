# CLI Contract: Custom Content Types and Fields

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

## `whisper validate` (changed)

Checks `[types]` and `[fields]` in `site.toml`, then every item of every kind, including custom
fields. New problems, each with file, line, column, field, and help:

| Code | Where | Example message |
| ---- | ----- | --------------- |
| `reserved-name` | `site.toml`, `types.<slug>` | `` `taxonomies` is reserved: content/taxonomies/ holds term files ``; `patterns` too, since feature 36 |
| `invalid-value` | `site.toml`, a field setting | `` `min` 10 is above `max` 5 `` |
| `unknown-setting` | `site.toml`, a field setting | `` `values` is not a rule of `integer` fields `` |
| `unexpected-file` | `content/events/x.md` | `` no type `events` is declared; did you mean `recipes`? `` |
| `unknown-setting` | front matter, `fields.serving` | `` recipes have no field `serving`; did you mean `servings`? `` |
| `unknown-setting` | front matter, top-level `servings` | `` move `servings` under `fields` `` |
| `missing-setting` | front matter | `` `fields.cuisine` is required for recipes `` |
| `wrong-type` | front matter, `fields.servings` | `` expected an integer, found a string `` |
| `invalid-value` | front matter, `fields.servings` | `` 0 is below the minimum, 1 `` |
| `unknown-reference` | front matter, `fields.related` | `` `recipes/2026/stew` is not an item `` |
| `wrong-kind` | front matter, `fields.related` | `` `pages/about` is a page; `related` takes recipes `` |

Exit statuses are unchanged.

## `whisper rebuild-index` (changed)

Reports custom items: `indexed 3 posts, 2 pages, 4 recipes, and 5 terms … (schema 4)`; JSON gains
`custom: {"recipes": 4}`, and `schema_version` rises.

## `whisper content list [--at MOMENT] [--type KIND] [--format human|json]` (changed)

Custom kinds follow pages, a section each, dated kinds newest first and hierarchical kinds depth
first. `--type` lists one kind (`posts`, `pages`, or a declared slug); an undeclared kind is a bad
option (2). JSON items gain `kind`.

## `whisper taxonomy list` (changed)

A term's line counts the items of each custom kind after its posts and pages (`2 posts (1
visible), 0 pages (0 visible), 3 recipes (3 visible)`), only for kinds its taxonomy classifies; JSON
terms gain `custom: {"recipes": {"total": 3, "visible": 3}}`.

## `whisper type list [--format human|json]` (new)

Lists posts, pages, then declared types by slug:

```text
$ whisper type list
posts  Posts  dated  12 items
  subtitle     text      max_length 200

recipes  Recipes  dated  4 items
  servings     integer   required  queryable  min 1  max 50
  cuisine      choice    required  queryable  values thai, french, mexican
  ingredients  text      list      queryable  max_count 100
```

JSON follows `docs/schemas/content-types.schema.json`:

```json
{"outcome": "listed", "commit": "…", "types": [
  {"kind": "recipes", "name": "Recipes", "hierarchical": false, "items": 4,
   "fields": [{"name": "servings", "type": "integer", "list": false, "required": true,
               "queryable": true, "default": null, "rules": {"min": 1, "max": 50}}]}]}
```

| Status | Meaning |
| ------ | ------- |
| 0 | Listed. |
| 1 | A file could not be read. |
| 2 | Bad options. |
| 65 | No index, or one that is stale, damaged, or built from another commit or configuration. |
| 66 | No repository. |
| 78 | Invalid settings or `site.toml`. |

A refusal prints `{outcome, reason, message}` in JSON, as `taxonomy list` does.
