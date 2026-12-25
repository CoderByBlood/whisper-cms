# Contract: SDKs, Test Files, Starter

| Rust | AssemblyScript | What it does |
| ---- | -------------- | ------------ |
| `search: search` among the theme's handlers | an exported function `search` | The route for searches |
| `Found` gets `search: Option<String>`; the results are its `Listing` | `found.search`, and the listing | What was found |
| `Items::of("post").words("boats")` | `Items.of("post").words("boats")` | A kind, by words |
| `Items::all().words("boats")` | `Items.all().words("boats")` | All kinds, by words |
| `.newest()` | `.newest()` | By date and not by match; only with words |
| `request.site.language`, `request.site.search` | the same | Text, or nothing |

**Test files**: `get = "/search/?q=boats"` asks for the search page of the test's content. The site of a test is a folder with a `site.toml`, so it has `language` and `[search]` as any site; test files need no new keys. Lookups by words are answered from that content, by the same code as on a server.

**Starter theme**, in both languages: a template `search`, its route, a box in the layout that shows only if `site.search` is there, and a test for both.
