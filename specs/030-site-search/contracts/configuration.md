# Contract: Configuration

```toml
[site]
language = "pt-BR"        # optional; a standard code

[search]                  # optional, as is each line
enabled = true
base = "search"           # the address is /search/
leave_out = ["pages"]     # kinds that the search page does not show

[fields.recipes.ingredients]
type = "text"
searchable = true         # only for fields that hold words, or lists of them
```

| Case | Result |
| ---- | ------ |
| `language` is no standard code, such as `english` or `e1` | Problem at `site.language`, with `en` and `pt-BR` as examples |
| `language` is missing, or has no rules here, such as `ja` | Valid. A notice of `whisper validate`: words are found as they are |
| `base` is no segment of an address | Problem at `search.base` |
| `base` equals another base | Problem, as for two equal bases today; it names both settings |
| Content, a redirect, or a theme's own address at or below the search address | Problem that names what is there and `search.base` |
| `leave_out` names a kind that the site does not have | Problem at that entry |
| `searchable = true` on a field that holds no words | Problem at that field |
| `enabled = false` | No search address: 404 there, `/?s=` is left alone, no search data in the index, `site.search` is missing |

`leave_out` is for the search page. A theme's lookup may still name such a kind; a lookup of all kinds leaves it out too.
A change of `language`, `enabled`, or `searchable` has its effect with the next index, which every new commit builds.
