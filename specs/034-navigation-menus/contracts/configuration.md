# Contract: Configuration and Manifest

## `site.toml`

`menus.<name>` is a list of entries. Each is a table with at most one target:

| Key | Type | Meaning |
| --- | ---- | ------- |
| `label` | string | What visitors read. Required with `address` and without a target |
| `front_page` | `true` | The home address; the default label is the site's title |
| `item` | string | A path below `content/`, without `.md`, such as `pages/about` or `recipes/soup` |
| `term` | string | `taxonomy:path`, such as `categories:boats/sail` |
| `listing` | string | `posts`, or a declared type |
| `address` | string | `/path`, with a query and a section if wanted, or `https:`, `http:`, `mailto:`, `tel:` |
| `below` | list | Entries below this one |

`menu_locations.<location>` is the name of a menu.

### Errors when it is read

| Case | Code |
| ---- | ---- |
| Another key; a wrong type | the present codes |
| Two targets; a label missing; no target and nothing below | `invalid-value`, with what to do |
| An address that is not permitted | `invalid-value`, with the permitted kinds |
| A listing that is not `posts` or a declared type, or a type or taxonomy that is not declared | `invalid-value`, with the closest name |
| More than 32 menus, 500 entries, or 5 levels; a label too long | `invalid-value` |
| A location assigned twice | TOML's error for a key written twice, with its line |
| An assigned menu that does not exist | `unknown-menu`, with the closest name |

Every error names the entry, such as `menus.main[1].below[0].address`, with line and column.

### Errors of `whisper validate` only

| Case | Code |
| ---- | ---- |
| An item that does not exist | `unknown-item` |
| A term that does not exist | `unknown-term` |

They don't keep a server from starting or a commit from being indexed. The server leaves the entry out and logs the warning `a menu leads to something that is not there` once for each commit, with the place.

### Notices

| Code | When |
| ---- | ---- |
| `hidden-menu-entry` | Visitors do not see a target now: with the reason, and the moment if there is one |
| `menu-not-shown` | A menu is assigned nowhere, or only to locations that the theme lacks |
| `location-not-in-theme` | An assigned location that the active theme does not declare; for `primary`, that only built-in pages show it |

## `extension.toml` of a theme

```toml
host_interface = "^0.3.11"

[templates.locations.primary]
description = "In the header of every page"

[accepts]
menus = false          # refuses entries of plugins; accepted without it
```

| Case | Result |
| ---- | ------ |
| `[templates.locations]` or `accepts.menus`, and `host_interface` permits hosts before 0.3.11 | `incompatible-host`, with the line to write |
| In a plugin | as `[templates.offers]` |
| A name or description that breaks a rule; more than 16 | `invalid-value` |
| In a child | adds, or describes a parent's location anew; more than 16 together is a pair that does not fit |
| A template reads `menus.<name>` that is not declared | notice `undeclared-location`, with template, line, and column. For a child, the resolved theme counts |

In a Rust project the same is under `[package.metadata.whispercms.templates.locations.<name>]`, in AssemblyScript in `package.json`, as for offers. `extension validate`, `install`, `theme add`, and the start report list locations with their descriptions.
