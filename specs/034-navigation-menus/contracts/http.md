# Contract: HTTP

| Case | What visitors get |
| ---- | ----------------- |
| A hidden or missing target | What they would get without the entry, byte for byte |
| A target appears at a moment | The entry is there from the first request at that moment on |
| No menus, or a theme without locations | The present bytes |
| Built-in page, `primary` assigned and something to show | `<nav aria-label="Main">` in the header, with a nested list; `aria-current="page"` on the current entry |
| Built-in page, else | The present bytes |
| Feeds | The present bytes |
| Default theme, header | Navigation if `primary` has an entry, also only one of a plugin |
| Default theme, footer | With an assigned menu, that menu in place of the links, also if it shows nothing; without, the links as now, and then entries of plugins |

In development, the present header for proposals tells of those for menus, such as `acme/shop: menu primary applied`.
