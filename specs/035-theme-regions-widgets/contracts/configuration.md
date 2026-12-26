# Contract: Configuration and Manifests

## `site.toml`

`regions.<region>` is a list of widgets. Each is a table:

| Key | For | Type | Default | Meaning |
| --- | --- | ---- | ------- | ------- |
| `widget` | all | string, required | | `recent-posts`, `categories`, `tag-cloud`, `search`, `archives`, `html`, `menu`, or `publisher/name:widget` of a plugin |
| `title` | all | string | the usual one | At most 200 characters; `""` for none |
| `type` | `recent-posts` | string | `posts` | `posts`, or a declared type with dates |
| `term` | `recent-posts` | string | | `taxonomy:path`; only items with it, or with one below it |
| `count` | `recent-posts` | 1–20 | 5 | How many |
| | `tag-cloud` | 1–100 | 45 | |
| | `archives` | 1–120 | 12 | |
| `dates` | `recent-posts` | boolean | `false` | Shows the date of each |
| `taxonomy` | `categories` | string | `categories` | One with levels |
| | `tag-cloud` | string | `tags` | Any |
| `counts` | `categories`, `archives` | boolean | `false` | Shows how many items each has |
| `nested` | `categories` | boolean | `true` | `false` shows one list |
| `by` | `archives` | `month`, `year` | `month` | |
| `html` | `html` | string, required | | At most 16 KiB |
| `menu` | `menu` | string, required | | The name of a menu |

Usual titles: *Recent posts* (for another type its name), *Categories* and *Tags* (for another taxonomy its name), *Search*, *Archives*; for `menu` and `html` none; for a plugin what it gives for the page.

### Errors when it is read

| Case | Code |
| ---- | ---- |
| Another key, or one that the kind does not have; a wrong type | the present codes, with the keys that the kind has |
| `widget`, `html`, or `menu` is missing | `invalid-value` |
| A kind that is neither of the core nor written as that of a plugin | `invalid-value`, with the closest name |
| A number out of its limits; a title or HTML too long; more than 16 regions or 32 widgets | `invalid-value` |
| A type or taxonomy that is not declared, a type without dates, a taxonomy without levels for `categories` | `invalid-value`, with what to use |
| A menu that does not exist | `unknown-menu`, with the closest name |

Every error names the widget, such as `regions.sidebar[1].count`, with line and column.

### Errors of `whisper validate` only

| Case | Code |
| ---- | ---- |
| A term that does not exist | `unknown-term` |
| HTML that content may not have, or with an `id` | `widget-html`, with the element where it is known |
| A plugin that is not there, or that does not declare the widget | `unknown-widget`, with the closest name |

They don't keep a server from starting or a commit from being indexed. The server leaves the widget out and logs the warning `a widget cannot be shown` once for each commit, with the place.

### Notices

| Code | When |
| ---- | ---- |
| `hidden-widget` | Visitors do not see the widget now: with the reason. For a plugin's, that the theme refuses it, or that the site does not let it propose |
| `region-not-in-theme` | A region with widgets that the active theme does not declare |

## `extension.toml` of a theme

```toml
host_interface = "^0.3.12"

[templates.regions.sidebar]
description = "Beside the content of every page"

[accepts]
widgets = false          # refuses widgets of plugins; accepted without it
```

The cases are those of `[templates.locations]`: `incompatible-host` before 0.3.12, `invalid-value`, inheritance, at most 16. A template that reads `regions.<name>` that is not declared gets the notice `undeclared-region`.

## `extension.toml` of a plugin

```toml
host_interface = "^0.3.12"

[widgets.offers]
description = "The offers of the week"
```

At most 16. Needs `propose-responses` among the capabilities, else `invalid-value`. In a theme it is an error, as `[emits]` is.

In a Rust project these are under `[package.metadata.whispercms.templates.regions.<name>]` and `[package.metadata.whispercms.widgets.<name>]`; in AssemblyScript under `whispercms.templates.regions` and `whispercms.widgets` in `package.json`. `extension validate`, `install`, `theme add`, and the start report show regions and widgets with their descriptions.
