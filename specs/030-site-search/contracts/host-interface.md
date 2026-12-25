# Contract: Host Interface 0.3.7

Older packages work unchanged.

**Routes**: `search` is a kind of page. Without a route for it, the handler for everything else is asked.

**Every page**: `site.language` (as in the configuration) and `site.search` (the address, such as `/search/`). Each is missing if the site has none.

**What was found**, for kind `search`:

```json
{ "kind": "search", "search": "wooden boats", "total": 12, "page": 1, "pages": 2,
  "next": "/search/page/2/?q=wooden+boats", "items": [ … ] }
```

`items`, `page`, `pages`, `total`, `previous`, and `next` are as in a listing. `search` is what was typed, at most 200 characters. It is a visitor's text: templates escape it as every value.

**Lookups** (`read-content`):

| Field | Meaning |
| ----- | ------- |
| `words` | A search, read as on the search page. Text; at most its first 200 characters and 10 words count |
| `items` | With `words` it may be missing: all kinds but those that the site leaves out |
| `term`, `author`, `date`, `fields` | One of them, as before. Only `fields` needs `items` |
| `order` | With `words`: `"match"` (the default) or `"date"` |
| `page`, `per_page`, `bodies` | As before |

The answer is that of other lookups, `total` included. New refusals: `words` with an `order` by a field, and neither `items` nor `words`, both faults of the module; −4, the site has no search; −5, too many others are searching, after at most 20 ms (research R10). A lookup by words counts as one lookup, and a refused one does not count.
