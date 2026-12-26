# Research: Navigation Menus

Facts about the code were read on 2026-12-25 at `2307ae6c`. What was tried or measured is marked; what must still be measured is said at the end.

## R1. How menus are written

**Decision**: in `site.toml`, each menu is a list of entries, and `[menu_locations]` assigns them:

```toml
[menus]
main = [
  { front_page = true, label = "Home" },
  { item = "pages/about", below = [
    { item = "pages/about/team" },
    { label = "Our history", item = "pages/about/history" },
  ] },
  { term = "categories:boats" },
  { listing = "posts", label = "News" },
  { address = "https://example.org/", label = "Friends" },
]

[menu_locations]
primary = "main"
```

`[[menus.main]]` and `[[menus.main.below]]` mean the same and are also read. An item is named as on the command line (`content render`): its path below `content/`, without `.md`. A term is named as in lookups of themes: `taxonomy:path`. A listing is named by its folder, as in `search.leave_out`.

**Rationale**: the nesting is visible, and one entry is one line. `site.toml` is where all choices for the site are, and it is versioned and checked. A location that is assigned twice is a key written twice, which TOML refuses with its line.

**Alternatives**: a file for each menu (another kind of file with its own schema, for a few lines); entries that name their parent (order and depth are then hard to see).

## R2. What an entry shows

**Decision**: one pure function in `domain::menu` takes the menu and, for each target, what visitors see of it at the moment: nothing, or an address and a name. It applies FR-009 to FR-011. `application::menus` finds out the targets through `Visitors`, the only way to published content, so a hidden item can't be told from a missing one.

| Target | Seen when | Address |
| ------ | --------- | ------- |
| `front_page` | always | home |
| `item` | visitors see it, those above it included | its canonical one |
| `term` | visitors can open its archive: it is defined, also without items, or a visible item has it | its archive |
| `listing` | visitors can open it: always for posts, and for a declared type with a visible item | the present one; for posts it follows the posts page |
| `address` | always | as written |

Corrected while implementing: the table said that terms and listings are seen "also without items". But the archive of a tag that only drafts have, and the listing of a declared type without items, answer 404 (feature 14, FR-008). Such entries would lead nowhere, against FR-012 (*whenever visitors can open them*), and the tag would tell of the draft, against FR-009. While such a target is not there, menus hold until the next moment at which any item appears.

## R3. Once for each change, not for each page

**Decision**: the menus of all assigned locations are prepared together, with labels, addresses, and ready values for templates, and are kept in memory with the time for which they hold. `RenderedItems`, the port that keeps rendered items and counts for one served commit, gets a third method for them. They hold until the first moment at which one of their targets, the front page, or the posts page appears. A new commit has a new store, so nothing has to be thrown away.

For a page only the marks are new. An index from address to entries finds those to mark. Only they and those above them are made anew; everything else is shared, as `Value` is.

**Rationale**: 1,000 lookups in the index for each page would cost more than the page. The length of validity comes from the targets, not from the clock, so FR-010 holds to the instant.

**Alternatives**: with `AboutSite`, which is made once for an index (it knows no moment, so scheduled items would never appear); in the index (it would then depend on the moment).

## R4. The current entry

**Decision**: an entry is current if its address is that of the page, or, on a page of a listing or archive, that of its first page. Addresses are compared after decoding, and without regard to a `/` at the end. Everything follows from this one rule: a post does not mark its categories, and a front page named as an item and as `front_page` is marked both times.

- An entry with a section (`/about/#team`) is not marked: it leads to a part of a page, and several such entries would all be current.
- An entry with a query is marked only on a request with the same query.
- Pages for what is not there mark nothing.

**Alternatives**: comparing targets (the front page and the listing of posts can be at the same address, and addresses as written have no target).

## R5. What templates get

**Decision**: a value `menus` beside `site` and `settings`, with the locations that the theme declares:

| Value | Meaning |
| ----- | ------- |
| `menus.primary.entries` | the entries in order, those of plugins included; empty without any |
| `menus.primary.assigned` | whether the site assigned a menu |
| of an entry: `label`, `address`, `current`, `above_current`, `below` | `address` is missing for a heading; `below` is a list of entries |

The default theme needs `assigned` for its footer (FR-025), where a menu takes the place of the links, but entries of plugins do not.

A theme that declares no location gets no `menus`, and a value of that name from the theme's code goes first, as for `site`. So themes made before are unchanged (FR-022).

Names of locations have small letters, digits, and `_`, as `menus.side-bar` would be a subtraction in a template.

## R6. Nested entries in a template

**Problem**: the template language has no recursion: circles of includes, macros, and recursive loops are refused. A theme would need a loop, or a partial, for each of the five levels.

**Decision**: offer the recursive loop of Jinja:

```jinja
<ul>
{% for entry in menus.primary.entries recursive %}
<li>{{ entry.label }}{% if entry.below %}<ul>{{ loop(entry.below) }}</ul>{% endif %}</li>
{% endfor %}
</ul>
```

The guard permits `loop(…)` only as a whole output, inside a recursive loop and no other loop, and only where the HTML is in the same place as where the loop begins. That is how `super()` is treated. The escaper of each output is then right on every level.

**Tried** on 2026-12-25 with minijinja 3.1.0, in a thread with a stack of 2 MiB: three and five levels, escaping, and `with` and `if` around the call work. 363 entries took 1.2 ms in a debug build. An endless recursion ends as an error at the engine's depth limit of 500, which becomes the present failure `wrong-kind`; the fuel and size limits stay as they are. A call from an inner loop is an error at run time, so the guard refuses it earlier.

**Alternatives**: a flat list with levels (the template has to open and close lists by counting, and the guard cannot check that); HTML from the host (the look belongs to the theme, IX.6).

## R7. Locations of a theme

**Decision**: in the manifest, beside `[templates.offers]`:

```toml
[templates.locations.primary]
description = "In the header of every page"
```

They need host interface 0.3.11, by the rule of 0.3.9. `Locations::over` gives a child what `Offers::over` does; 16 is the limit for the result.

**A location in a template that is not declared** (FR-019) is a notice, `undeclared-location`, with the place in the template. It is no error: a theme's own code may give a value `menus`, and a theme that was valid must stay so. The engine tells which constant fields of `menus` a template reads; `menus[name]` cannot be checked, and the guide says so.

## R8. The theme's code

**Decision**: the request says for each declared location whether it is `assigned` and how many entries are at its top: `"menus":{"primary":{"assigned":true,"entries":5}}`. A lookup `{"menu":"primary"}` gives the entries as the template gets them. The request does not carry them, as 200 entries on each request would cost every page, and few themes look inside. The lookup needs `read-content`, as every lookup.

The default theme uses the first: with a menu for the footer it does not look up the pages at the top.

## R9. Entries of plugins

**Decision**: a new proposal, through the present function and with the present right:

```json
{"menu":"primary","at":"end","entry":{"label":"Shop","address":"/shop/"},"when":{"kinds":["home"]}}
```

- **Before the page is made**: a menu is shown while the template runs. So handlers of `request.received` and `content.resolved` can propose entries, and one of `response.answering` gets `too-late`, as for a status.
- **Count**: 20 entries, those below others included, for each plugin and page, over all of its handlers. The present limit of 16 proposals for one handler stays. `too-many`.
- **Rules**: label and address as in `site.toml`, five levels. `address`, `value`, `malformed`.
- **Deciding**: one pure function gives for each proposal `applied`, `discarded` (the theme refuses), `not-here` (condition), or `no-place` (the theme does not declare the location). The page is made with it, and the report uses it too, so the two cannot differ. With a dry run nothing is given to the page. If the theme redirects, it is a `conflict`; on built-in pages `no-theme`.
- **Theme**: `[accepts] menus = false` refuses them; `true` without the setting.

`applied` means that the template got the entry. A template that does not show the location still ignores it; the report cannot see that, and the guide says so.

## R10. Built-in pages

**Decision**: their layout gets `menu`, the entries of `primary` without those of plugins, and shows them with the loop of R6 in a `nav`. Without an assignment the bytes stay as they are. Feeds get no menus.

## R11. Checks

**Decision**: what `site.toml` alone can tell is checked when it is read: shape, limits, labels, addresses, declared types and taxonomies, assigned menus that do not exist. Whether items and terms exist is a check of its own, `review_menus`, which `whisper validate` reports as errors.

It is not part of `check_content`, although `[front_page]` is. That check also stands before each new index, so that a page deleted by an author would keep every later change from being published. With a menu nothing is lost but the entry (FR-031), so the server warns once for each commit that it takes over, and goes on.

## R12. The default theme

**Decision**: two small partials, `parts/menu` for the header and `parts/footer-menu`, so that a child can change either (FR-026).

- An entry with others below it is a link, or a text for a heading, and beside it a `<details>` with the list. It works by keyboard and touch and without scripts. The link is there once (SC-010), which it would not be if the summary were the label.
- The list opens in the flow of the page, not over it. So it can never cover what has the focus (WCAG 2.4.11), and it works alike at 320 pixels.
- `aria-current="page"` marks the current entry; an entry above it has a visible mark.
- Its version becomes 0.1.1, not 0.2.0, as children name `^0.1`.

The starter for themes has the same templates and so the same locations.

## R13. The command

**Decision**: `whisper menu show [NAME] [--at MOMENT]`, from the content index, like `content render`. It tells of what is left out, with the reason, as it is for the owner and not for visitors.

## Measured first when implementing

1. A page with 100 entries in both locations, before the rest of the default theme is built on it (SC-007).
2. The present serving benchmarks after `menus` is added (SC-008): without menus and without locations nothing may be made.
