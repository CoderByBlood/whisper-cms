# Data Model: Default Theme and Template Hierarchy

## Domain

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `address::FrontPage` | `page: ContentPath`, `posts: Option<ContentPath>` | `posts` is not `page`. In `Permalinks::front: Option<FrontPage>` |
| `address::InForce` | `page: ContentId`, `posts: Option<Address>` | Made by `Visitors` for one moment (research R1). `posts` is the address of the posts page, if visitors see it |
| `Addresses` | and `front: Option<&InForce>` | Item `page` → home. Listing of posts → address of `posts`, or none while `page` is in force without it. Dates and feeds stay |
| `theme::hierarchy::Step` | what is shown: front, kind, slug or name, path, chosen template | From the request's target only |
| `theme::hierarchy::names` | `Step` → `Vec<TemplateName>` | The table of the spec, with research R5 and R6. Pure. No repeats. Names that cannot be a file are left out |
| `theme::Offers` | template → `Offer { name: ShownText, kinds: BTreeSet<ContentKind or type slug> }` | At most 50; `name` has at most 200 characters; at least one kind |
| `extension::Templates` | `hierarchy: bool`, `offers: Offers` | In `Manifest`. Themes only |
| `content::Details` | and `template: Option<TemplateName>` | Any kind of item |
| `theme::ThemeAnswer::Page` | `template: Choice` | `Choice::Named(TemplateName)` or `Choice::Hierarchy` |
| `theme::Lookup` | and `Around(SitePath)`, `Listings`; `Selection::Below(SitePath)` | `Below` only for kinds with parents |

## Application

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `themes::Chosen` | `template`, `tried: Vec<TemplateName>` | For the harness and the development headers. Never in a page |
| `index::Around` | `older`, `newer: Option<ContentId>` | Visible at the moment |
| `configuration::ThemeAdded` | `package`, `publisher`, `grants`, `theme`: each `Added`, `Replaced`, `Unchanged`, or `Left` | What the command reports |

## Index, schema 13

The build record has the front page setting. An item's record has its template. No new list: neighbours use the list by date. An index of schema 12 is built again.

## States of a default theme in a site

```text
absent ──add──▶ intact ──newer whisper, add──▶ intact (new version)
                  │
                  └──a file changed──▶ changed ──add──▶ refused, nothing written
```

A server treats a changed package as it treats any: it does not load it, and shows built-in pages.
