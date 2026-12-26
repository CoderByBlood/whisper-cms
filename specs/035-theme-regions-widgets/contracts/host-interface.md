# Contract: Host Interface 0.3.12 and Templates

Modules for `^0.3` work as before. A theme without regions gets byte for byte what it got.

## Templates

`regions`, for a theme that declares some, on every page but feeds, and unless the theme's code gives a value of that name. `regions.<region>.widgets` is the list of the widgets to show, empty if there is none. Each has:

| Value | Meaning |
| ----- | ------- |
| `kind` | `recent-posts`, `categories`, `tag-cloud`, `search`, `archives`, `html`, `menu`, or `plugin` |
| `title` | Text; missing for a widget without one |
| `title_language` | `en` if the title is WhisperCMS's own and the site is in another language; else missing |
| `html` | The plain form, without the title: HTML that is shown unchanged |

And by its kind:

| Kind | Values |
| ---- | ------ |
| `recent-posts` | `items`: `title`, `address`, `current`, and `date` with `dates = true` |
| `categories` | `terms`: `name`, `address`, `current`, `below` (a list of the same), and `count` with `counts = true` |
| `tag-cloud` | `terms`: `name`, `address`, `current`, `count`, `size` (1 to 5) |
| `archives` | `periods`: `name` (`2026-12` or `2026`), `year`, `month` (missing for a year), `address`, `current`, and `count` with `counts = true` |
| `search` | `address` of the search page; its field is `q` |
| `menu` | `entries`, as in `menus` |
| `plugin` | `plugin` (`acme/shop`), `name` (`offers`) |

No capability is needed. Texts are escaped like every text. Addresses are safe in `href`. Later versions may add kinds, so a theme shows `html` for one that it does not know:

```jinja
{% for widget in regions.sidebar.widgets %}
<section>{% if widget.title %}<h2>{{ widget.title }}</h2>{% endif %}
{{ widget.html }}</section>
{% endfor %}
```

The plain form has no `id`, `class`, or landmark, marks the current page with `aria-current="page"`, and marks WhisperCMS's own words with `lang="en"` on a site in another language.

## The theme's code

Unchanged. It is told nothing of regions.

## Plugins

```json
{"widget":"offers","title":"Offers of the week","html":"<ul><li>…</li></ul>","when":{"kinds":["home"],"path":"/shop/"}}
```

Capability `propose-responses`, in handlers of `request.received` and `content.resolved`. `title` and `when` may be missing.

| Case | Refusal |
| ---- | ------- |
| In `response.answering` | `too-late` |
| The 17th proposal of a handler | `too-many` |
| HTML above 16 KiB, or above 128 KiB with the other insertions of the handler | `too-large` |
| HTML that content may not have on this site, or with an `id` | `markup` |
| A name that the plugin does not declare; a title that breaks a rule | `value` |
| Anything else | `malformed` |

| Decision | When |
| -------- | ---- |
| `applied` | The template got it, at every place where the owner has it |
| `discarded` | `accepts.widgets = false` |
| `not-here` | The condition does not hold; a feed |
| `no-place` | The owner has not placed it in a region that the theme declares |
| `conflict` | The plugin gave this widget already, or another answer took the place of the page |
| `too-large` | More than 128 KiB for the page |
| `no-theme` | A built-in page |

A plugin is told only of refusals, and never what a region has. HTML with nothing in it is accepted and leaves the widget out.
