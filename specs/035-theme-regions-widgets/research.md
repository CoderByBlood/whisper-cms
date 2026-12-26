# Research: Theme Regions and Widgets

Facts about the code were read on 2026-12-26 at `39428e53`. What was tried or measured is marked; what must still be measured is said at the end.

## R1. How widgets are written

**Decision**: in `site.toml`, each region of `[regions]` is a list of widgets:

```toml
[regions]
sidebar = [
  { widget = "search" },
  { widget = "recent-posts", count = 5, dates = true },
  { widget = "categories", counts = true },
  { widget = "acme/shop:offers", title = "Offers" },
  { widget = "html", title = "Opening hours", html = "<p>Monday to Friday, 9 to 17</p>" },
]
```

`[[regions.sidebar]]` is the same and is read too. `widget` names the kind. A widget of a plugin is `publisher/name:widget`. Without `title` a widget has the usual title of its kind; with `title = ""` it has none.

**Rationale**: as menus (feature 34, R1): the order is visible, one widget is one line, and the file is versioned and checked.

**Alternatives**: widgets with names, and regions that list the names (two places for each widget; nothing in the spec shares one); a file for each region.

## R2. Regions of a theme

**Decision**: `[templates.regions.<name>]` with a `description`, beside `[templates.locations]`. The rules are those of locations: the name, 16 of them, what a child inherits and adds, the notice for one that a template reads but nobody declares. The domain type `Locations` is used for both, as they differ only in what is shown there. They need host interface 0.3.12.

## R3. What templates get

**Decision**: a value `regions` beside `menus`: `regions.sidebar.widgets` is the list of the widgets that have something to show. Each has `kind`, `title`, and `html`, its plain form, and the values of its kind ([host-interface](contracts/host-interface.md)). A region is empty exactly when its list is, so `{% if regions.sidebar.widgets %}` is all that FR-019 needs.

The heading is not in `html`, as its level and look are the theme's. So the shortest region is a loop of four lines.

A theme that declares no region gets no `regions`, and a value of that name from the theme's code goes first. So themes made before are unchanged (FR-024). The theme's code is told nothing of regions: nothing in the spec needs it, and a lookup can be added later.

**Tried** on 2026-12-26 with the present engine: a loop over the widgets with an `include` for each, a partial for one kind, a recursive loop of nested terms inside that partial, and `html` shown unchanged. All work and are escaped rightly. Nothing in the template language has to change.

**Alternatives**: only HTML from the host (a theme could not change the look, FR-020); only values (each theme must know every kind, also later ones).

## R4. The plain form

**Decision**: pure functions in `domain::widget` write it from the values: lists of links, a `form` for the search, text for a tag with its count, such as `boats (12)`. All text is escaped. It has no `id`, no `class`, and no landmark, so that it can be on a page several times and beside anything.

It is a new way to make `CleanedHtml`, which so far comes only from the markup port and from escaped text. It takes values of the domain and nothing written as HTML, so the rule *no context from outside can mark markup as cleaned* stays.

**Words**: the usual titles, and *Search* and *Find* of the form, are English, the only language that the default theme has words for (FR-002). On a site in another language they are marked: in `html` with `lang="en"`, and for the title with `title_language`.

## R5. What the core widgets show

All of it is found through `Visitors`, the only way to published content.

| Kind | Found by |
| ---- | -------- |
| `recent-posts` | the newest of a type, sticky or not; with a term, its archive |
| `categories` | every term of the taxonomy with a count above 0. The count is that of its archive: with the terms below it, over all types that the taxonomy has |
| `tag-cloud` | the same counts; the most used, and among equals the first by name; then by name. The size is 1 to 5, linear between the fewest and the most shown, in whole numbers, so that every platform gives the same |
| `archives` | from the newest post backwards: the month or year of a post, how many posts are in it, and then the newest post before it. So months without posts cost nothing |
| `menu` | the present rules of menus |
| `search` | the address of the search page, if the site has a search |
| `html` | what the owner wrote, cleaned (R7) |

**Only types with dates** can be in *recent posts*. Pages, and types whose items are below each other, have no order by date in the index. For them there is a menu. *(Spec change 1)*

**At most 500 terms** in *categories*, as entries of a menu, in their order. Without a limit, a site with thousands of terms would send them all with each page. *(Spec change 2)*

**Measured** on 2026-12-26 in a release build on this machine, with 10,000 posts: the items of a term with 5,000 posts take 2.8 ms, one of none 2 µs, 120 months with all posts 5.4 ms, the 20 newest posts 0.07 ms. That is about 0.55 µs for each post and term. A site whose posts have three terms each therefore needs about 20 ms for all counts, once for each change. So the port of the index stays as it is.

**Alternatives**: counts in the index (they depend on the moment); a method of the port that only counts (faster, but not needed by these figures).

## R6. Once for each change, not for each page

**Decision**: as for menus (feature 34, R3). `RenderedItems::get_or_prepare` keeps the widgets together with the menus, in one value `Prepared { menus, regions }`. It holds until the first moment at which either may change: for lists and counts, the next moment at which any item appears. A new commit has a new store.

For a page only the marks are new. An index from address to widgets finds those that link to the page. Only they are made anew, their plain form included; all others are shared.

**Rationale**: the port and its suite keep one method. A site with only menus prepares only menus, as nothing is placed, and the other way round.

**Alternatives**: a second method (the same behaviour and suite twice). The price of one value: a change of a count prepares the menus again, which takes under a millisecond.

## R7. HTML of owners

**Decision**: `InsertionMarkup::snippet`, which already cleans the HTML of plugins by the site's `[html]` rules, cleans it when the widgets are prepared. It reads HTML, where the port for content reads Markdown. If anything is not permitted, the whole widget is left out, and never only a part of it.

- `whisper validate` reports it as an error with its place and, where `ContentMarkup::inspect` finds it, the element.
- A server warns and goes on, as with menus that lead nowhere.

**No `id`** in the HTML of a widget, of an owner or of a plugin. A widget is on pages whose content has identifiers of its own, and a second `main` or `search` breaks the link that skips to the content, or a label. *(Spec change 3)*

This is a check of its own, after cleaning: `domain::html::has_identifiers`. `KeptSnippets` keeps cleaned HTML by its text alone, and insertions of plugins at `body-end` may have an `id`. Other permitted attributes for widgets would give one the result of the other.

## R8. Widgets of plugins

**Declared** in the manifest, `[widgets.<name>]` with a `description`; in a project in its settings, as the templates of a theme are. So owners see them without running anything, and `whisper validate` can check a placement.

**Given** by a new proposal through the present function and with the present right:

```json
{"widget":"offers","title":"Offers of the week","html":"<ul>…</ul>","when":{"path":"/shop/"}}
```

- **Before the page is made**, as entries of menus: in handlers of `request.received` and `content.resolved`; later it is `too-late`. *(Spec change 4)*
- **Limits** are the present ones: 16 proposals of a handler, 16 KiB for one HTML, 128 KiB for all HTML of a handler and of a page.
- **Refused**: a name that the plugin does not declare or a title that breaks a rule (`value`), HTML that is not permitted (`markup`, the present code for it), anything else that is wrong (`malformed`).
- **Decided** by one pure function, which the page and the report both use: `applied`, `discarded` (the theme refuses), `not-here` (condition, feed), `no-place` (the owner has not placed it in a region that the theme has), `conflict` (the plugin gave this widget already, or there is no page), `too-large`. On built-in pages `no-theme`.
- **Title**: the owner's, else the plugin's of this page, else none. The description is for owners and not for visitors.

A plugin is not told whether its widget is placed. It would do work for nothing on such a site; whoever does not want that disables the plugin. A widget placed twice shows the same twice.

**Theme**: `[accepts] widgets = false` refuses them.

## R9. Checks

**When `site.toml` is read**: shape, limits, titles, kinds of the core, settings that a kind does not have, declared types and taxonomies, menus that do not exist.

**`whisper validate` only**, as they need content or packages: a term that does not exist, HTML that is not permitted, a plugin that is not there or does not declare the widget. A server warns once for each commit and goes on.

**Notices**: a region that the active theme does not have, and a widget that visitors do not see now, with the reason.

## R10. The default theme

**Decision**: `parts/sidebar` shows the region in an `aside`, and `parts/widget` one widget with its heading. It includes a partial for each kind of the core, `parts/widgets/recent-posts` and so on, and shows `html` for every other. A child changes one kind by its own file of that name (FR-027).

- `layout` gets a block `sidebar` after `main`, which `landing` leaves empty (FR-025).
- With an `aside` the page is wider and has two columns from 60 rem on; below that it comes after the content. The style asks with `:has()`. A browser without it shows the narrow form, in which nothing is missing.
- The order in the HTML is the order on a narrow screen and for the keyboard: content first.
- Sizes of tags are classes. Each tag has its count as text for screen readers.
- Its version becomes 0.1.2, as children name `^0.1`. The starter for themes has the same templates.

## R11. The command

**Decision**: `whisper region show [NAME] [--at MOMENT]`, as `whisper menu show`: from the content index, each region with its widgets in order, and for one that is left out the reason. Widgets of plugins are named with *given for each page*, as they depend on the request.

## Measured first when implementing

1. A page of a site with 10,000 posts and one widget of each kind (SC-006), before the default theme is finished.
2. The present serving benchmarks (SC-007): without a region or without a widget nothing may be made.
