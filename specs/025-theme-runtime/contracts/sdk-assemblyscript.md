# Contract: The Theme API in AssemblyScript

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

In `@whispercms/sdk`. `package.json` says what the project is, and binds the routes that a function's name cannot say:

```json
"whispercms": {
  "id": "acme/plain",
  "kind": "theme",
  "routes": { "archive:categories": "category", "/projects/{name}/": "project" }
}
```

```ts
import { Answer, Request, site } from "@whispercms/sdk";

export function post(request: Request): Answer {
  return Answer.page("post").value("post", "found.item");
}
export function fallback(request: Request): Answer {
  return Answer.page("index").value("found", "found");
}
```

- Exports with the names `home`, `post`, `page`, `authorArchive`, `dateArchive`, `notFound`, `fallback`, and `start` are bound by them, and so are, since later features, `search` (30), `feed` (31), and `sitemap` and `sitemapAdditions` (38). Each other export must be in `routes`, and each function of `routes` must be exported.
- `site` has `found()`, `item(address)`, `items(Items)`, and `asset(path)`. `Answer`, `Items`, and the types of data are as in Rust, with names in camelCase. A denied or refused lookup gives null, and `site.lastError` says why.
- `Answer.with(name, value)` takes text, numbers, booleans, `Values` (a list), and `Fields`.
- `kind` is `plugin` when it is not set.
- `request.queries` is `Named<string[]>`, and `request.query(name)` the first value of one name. `Named<T>` has `names`, `values`, `get(name, otherwise)`, and `has(name)`.
- `Items` has `term`, `author`, `date`, `field(name, "=" | ">=" | "<=" | "contains", value)`, `ascending`, `descending`, `page`, `perPage`, and `withBodies`. `FieldValue` has `text()`, `number()`, `boolean()`, `items()`, and `link()`.
- `month` and `day` of `Period` are 0 where there are none.
- The SDK's `package.json` says the host interface of themes, `whispercms.themeHostInterface`.
- Routes are listed in this order: those bound by a function's name, then those of `package.json`. In Rust they are in the order of `theme!`.
