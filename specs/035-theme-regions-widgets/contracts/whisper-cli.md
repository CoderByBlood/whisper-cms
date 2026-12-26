# Contract: Command Line

## `whisper region show [NAME] [--at MOMENT] [--format human|json]`

Also takes the options that name the site, as `content list` does. Reads the content index; works without network and changes nothing. Without `NAME`, every region with widgets, and those of the theme without any.

```text
moment: 2026-12-27T09:00:00+00:00 [UTC]

sidebar
  search           Search
  recent-posts     Recent posts: 5 items
  - tag-cloud      Tags: left out, there is nothing to list yet
  acme/shop:offers Offers: given for each page

footer (not in the theme)
  html             (no title)
```

A line with `-` is left out, with the reason: nothing to list, no search, a term, plugin, or widget that is missing, HTML that is not permitted, a menu without entries, a plugin that has problems or may not propose, or a theme that refuses widgets of plugins.

| Case | Status |
| ---- | ------ |
| Shown, also when everything is left out | 0 |
| No region of that name on the site or in the theme | `unknown-region`, with the closest name, 1 |
| No index, or a wrong moment | as `content list` |

The JSON follows `docs/schemas/region-show.schema.json`.

## Changed

| Command | What is new |
| ------- | ----------- |
| `validate` | The errors and notices of [configuration](configuration.md) |
| `extension validate`, `install`, `theme add`, start report | Regions of a theme, widgets of a plugin, with descriptions; in JSON `regions` and `widgets`: `[{name, description}]` |
| `theme render` | `regions` as a visitor would get them, without those of plugins |
| `init` | `site.toml` has a region as a comment |

`whisper menu show` also names the regions with a widget that shows the menu, `main (primary, widget in sidebar)`; in JSON `regions: [{name, there}]`. `menu-not-shown` is not told of such a menu.
