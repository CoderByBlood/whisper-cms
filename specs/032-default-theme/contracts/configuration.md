# Contract: Configuration, Content, and Manifest

## `site.toml`

```toml
[front_page]            # optional
page = "welcome"        # content/pages/welcome.md, at the home address
posts = "news"          # optional: the latest posts are at the address of content/pages/news.md
```

| Case | Result |
| ---- | ------ |
| `page` missing in the table, with or without `posts` | Problem at `front_page.page` |
| A named page does not exist | Problem at its setting, `unknown-page`, with the closest path |
| Both name one page | Problem at `front_page.posts` |
| A named page is a draft, private, scheduled, or below a hidden one | **Warning** at its setting, `hidden-front-page` |

## An item's file

`template = "wide"`: text, optional, for every kind.

| Case | Result |
| ---- | ------ |
| Not a template's name | Problem at `template` |
| The active theme does not offer it, or not for this kind | **Warning** at `template`, `template-not-offered`, with those that it offers for this kind |
| No active theme | Nothing |

## A theme's manifest

```toml
[templates]
hierarchy = true

[templates.offers.landing]
name = "Landing page, without heading and details"
kinds = ["page"]        # "post", "page", "item", or "item:recipes"
```

A project has the same below `package.metadata.whispercms.templates` in `Cargo.toml`, and below `whispercms.templates` in `package.json`.

| Case | Result |
| ---- | ------ |
| `[templates]` in a plugin | Problem `plugin-templates` |
| `hierarchy = true` without `templates/index.html` | Problem `hierarchy-without-index` |
| A template whose name begins as a step does and can never fit, such as `category-Boats` or `single-` | Warning `template-never-used`, with the closest name that can |
| A template whose first part is one or two letters away from a step's word, such as `categry-news` or `serach` | The same warning, with the step that was probably meant |
| An offered template that is not there, or is XML | Problem `offer-without-template` |
| `host_interface` permits hosts before 0.3.9 | Problem `incompatible-host` |

A template that others include or extend, that is offered, or that lies in a folder that is no step is never reported as never used. A handler may name a template itself, so any other name is left alone, and all of these are warnings only. A template of a declared type or taxonomy may fit another site, so it is no warning.
