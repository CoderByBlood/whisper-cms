# Data Model: Theme Runtime

## In `domain::theme`

| Type | Fields and rules |
|------|------------------|
| `RouteMethod` | `Get`; written `GET`. Any other text is refused with `route-method` |
| `PageKind` | `Home`, `Post`, `Page`, `Item(TypeSlug)`, `Listing(TypeSlug)`, `Archive(TaxonomySlug)`, `AuthorArchive`, `DateArchive`, `NotFound`; `PageKind::of(Option<&Target>)` is total |
| `RoutePattern` | 1 to 8 segments, each a literal or a name; names are 1 to 32 of `a`–`z`, `0`–`9`, `_`, beginning with a letter, and differ from each other; not below `_whisper` or `assets`; `matches(&RequestPath)` gives the named values |
| `RouteTarget` | `Kind(PageKind)`, `Fallback`, `Address(RoutePattern)` |
| `Route` | a method and a target; written `GET post` |
| `Routes` | 1 to 200, each once, one `Fallback`, no two addresses that overlap; `choose(&PageKind)` and `address(&RequestPath)` give a number |
| `AssetPath` | a file below `assets/` of a package, with an extension on the list of types |
| `Assets` | each `AssetPath` with its SHA-256; `address(path, base)` gives the versioned address |
| `PageStatus` | 200 to 203, 400 to 599 |
| `PageHeader` | one of the permitted names, with a value of 1 to 4,096 visible ASCII characters and spaces; `Cache-Control` has only known directives. `PAGE_HEADERS` are those that every page has |
| `ThemeAnswer` | `Page { status: Option<PageStatus>, headers, template: TemplateName, context }` or `Redirect { to: Address on the site, permanent }`; `parse(&[u8])` refuses unknown fields |
| `ContextValue` | text, number, boolean, null, list, fields, or `Value(ValuePath)`; at most 32 levels |
| `ValuePath` | `found` or `lookup.<n>`, then fields and positions, at most 16 parts |
| `Lookup` | `Item { address, body }` or `Items { kind, term, author, date, fields, order, page, per_page, bodies }`; `parse(&[u8])` |
| `AnswerProblem` | why an answer is refused, without any value of it |

## Changed in `domain`

| Type | Change |
|------|--------|
| `Manifest` | `routes: Option<Routes>`: some for a theme, none for a plugin |
| `Capability` | `ReadContent`, written `read-content`, for themes only in this version |
| `EntryPoint` | `Route`, `whispercms_route`, `(i32, i32) -> ()` |
| `Phase` | `Answer`, which allows the calls of `whispercms:theme` and `whispercms:content`, and `log.write` |
| `HostCall` | `ThemeRequest`, `ThemeFound`, `ThemeAsset`, `ThemeAnswer`, `ContentFind`, `ContentRead` |
| `Ending` | `BadAnswer { reason }`, a failure |
| `Misuse` | `NotForKind`: a plugin imports `whispercms:theme` or `whispercms:content`, or exports `whispercms_route`; `NoRoute`: a theme does not export it |
| `SiteConfiguration` | `theme: Option<ExtensionId>` |
| `MediaType` | the types of R12 |
| `HostInterface::CURRENT` | 0.3.1 |

## The data that a theme gets

`request`, at most 64 KiB:

```json
{"route":"post","method":"GET","path":"/2026/12/hello/","query":{"q":["boats"]},"segments":{},
 "headers":{"accept-language":"en"},"cut":[],"moment":"2026-12-21T09:00:00Z",
 "site":{"title":"Example","address":"https://example.com/","home":"/","time_zone":"UTC"},
 "found":"post"}
```

`method` is the route's, so that `HEAD` gets the headers of `GET`. `headers` and `cut` are those of `request.received`.

`found`, by its `kind`:

| `kind` | Fields |
|--------|--------|
| `post`, `page`, `item` | `item` |
| `home`, `listing`, `archive`, `author-archive`, `date-archive` | `items`, `page`, `pages`, `total`, `previous`, `next` (addresses, where there are such pages), and `type`, `term`, `author`, or `date` with `year`, `month`, `day` |
| `not-found`, `address` | none |

An *item*: `kind`, `type`, `title`, `address`, `slug`, `date`, `updated`, `author`, `excerpt`, `sticky`, `image`, `parent` (a page's: title and address), `terms` (by taxonomy, each with `name`, `slug`, `path`, `address`), `fields` (the declared
ones), and `body` where the table says so. A *term* that an archive is of also has `taxonomy`, `description`, and `parents`. Dates are RFC 3339. A field that is not set is absent, `site.description` included: `domain::template::Value` has no null, and a template tests an absent value as it would a null.

Not found has no field that says why. A lookup of something hidden, and one of nothing, are both `null`.

## States

`BuiltInPages<T>` holds the compiled built-in templates, `item`, `listing`, `not-found`, and their layout; `template(&PageKind)` is total.

The theme of a running server is *none*, *not loaded* (with its reason), or *active*. An active one is healthy, in quarantine, or on trial (feature 21). None of these changes the first three while the server runs.

## Problems

| Code | When |
|------|------|
| `route-syntax`, `route-method`, `route-kind` | a route is not written as R2 has it, or names an unknown method or page kind |
| `route-twice`, `route-overlap`, `route-reserved`, `route-too-many` | two routes for one target or address, one below `/_whisper/` or `/assets/`, or more than 200 |
| `route-fallback` | a theme without a fallback |
| `plugin-routes` | a plugin with routes |
| `routes-without-handler` | a theme whose module does not export `whispercms_route` |
| `not-for-kind` | a module that uses or exports what only another kind of extension may |
| `route-taken` | a theme's own address is that of content, an archive, a listing, a redirect, or media of the site |
| `asset-type` | an asset whose extension is not on the list |
| `template-asset-missing` | a template names an asset that the theme does not have |
| `theme-not-installed`, `theme-not-a-theme`, `theme-refused` | `site.theme` names such a package |
| `assets-taken` | a page or type has the address `/assets/` while the site has an active theme |

`theme-not-chosen` is a notice, as those of grants are.
