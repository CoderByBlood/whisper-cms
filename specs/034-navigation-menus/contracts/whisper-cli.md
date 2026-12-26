# Contract: Command Line

## `whisper menu show [NAME] [--at MOMENT] [--format human|json]`

Also takes the options that name the site, as `content list` does. Reads the content index; works without network and changes nothing. Without `NAME`, every menu.

```text
moment: 2026-12-27T09:00:00+00:00 [UTC]

main (footer, primary)
  Home             /
  About            /about/
    The team       /about/team/
    - Our history  pages/history: left out, its date has not come; visitors see it from 2027-01-01T08:00:00Z on
  Boats            /category/boats/

spare (shown nowhere)
```

A line with `-` is left out, with the reason: missing, draft, private, scheduled, an item whose parent is hidden, a type or tag with nothing to list, below an entry that is left out, or a heading with nothing below it. The locations are in brackets, with `sidebar: not in the theme` for one that the active theme lacks, and `footer: not on the built-in pages` without a theme. An entry whose target has no name to show is `(no label)`; a site without menus gives `the site has no menus`. Entries of plugins are not shown, as they depend on the request.

| Case | Status |
| ---- | ------ |
| Shown, also when everything is left out | 0 |
| No menu of that name | `unknown-menu`, with the closest name, 1 |
| No index, or a wrong moment | as `content list` |

The JSON follows `docs/schemas/menu-show.schema.json`.

## Changed

| Command | What is new |
| ------- | ----------- |
| `validate` | The errors and notices of [configuration](configuration.md) |
| `extension validate`, `install`, `theme add`, start report | Locations with descriptions, below `menu locations`; in JSON `locations: [{name, description}]` |
| `theme render` | `menus` as a visitor would get them |
| `init` | `site.toml` has a menu as a comment |
