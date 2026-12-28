# Widgets

A widget is a small block beside the content of every page: the newest posts, your categories, a search, or a text of your own. A theme has places for them, its *regions*,
such as a sidebar, and you say in `site.toml` which widgets go where. Like [menus](menus.md), they follow your content by themselves: visitors never read in them of something that they cannot open.

- [Place widgets](#place-widgets) is for owners of sites.
- [Show widgets in a theme](#show-widgets-in-a-theme) is for authors of themes.
- [Offer a widget in a plugin](#offer-a-widget-in-a-plugin) is for authors of plugins.
- [Coming from WordPress](#coming-from-wordpress) says what is the same and what is not.

[Configuration](configuration.md#widgets) has every setting.

## Place widgets

The [default theme](default-theme.md) has one region, `sidebar`. This puts four widgets there, one after the other. In `site.toml`:

<!-- widget: site.toml -->
```toml
[regions]
sidebar = [
  { widget = "search" },
  { widget = "recent-posts", count = 5 },
  { widget = "categories", title = "Topics", counts = true },
  { widget = "acme/shop:offers" },
]
```

The last one is of a plugin, `acme/shop`. Leave its line out if your site does not have that plugin.

1. `[regions]` has a list for each region of the theme. `whisper extension validate extensions/<publisher>/<name>` lists those of another theme.
2. Each `{ … }` is a widget, in the order in which visitors see them. `widget` says what it is:

   | Write | It shows | Settings of its own |
   | ----- | -------- | ------------------- |
   | `recent-posts` | the newest posts, or the newest items of another type with dates | `type`, `term`, `count`, `dates` |
   | `categories` | the categories, or the terms of another taxonomy with levels | `taxonomy`, `counts`, `nested` |
   | `tag-cloud` | the most used tags, larger the more they are used | `taxonomy`, `count` |
   | `search` | a field to search the site | |
   | `archives` | the months, or the years, that have posts | `by`, `count`, `counts` |
   | `html` | a text of your own, in HTML | `html` |
   | `menu` | one of your [menus](menus.md) | `menu` |
   | `acme/shop:offers` | the widget `offers` of the plugin `acme/shop` | |

3. `title` is what is above it. Without it, a widget has its usual title, such as *Recent posts*; with `title = ""` it has none.

Check it, and commit it:

<!-- widget: commands -->
```sh
whisper validate
git commit -S -m "Add a sidebar" site.toml
```

`whisper validate` names each widget that cannot be shown, with what to do. Commit the change, and soon after `whisper pull` or a push the widgets are on every page; a server that does not run yet is started with `whisper serve`. A link to the page that a
visitor is on is marked. In another terminal, `whisper region show` lists what visitors see at this moment:

<!-- widget: shown -->
```text
sidebar
  search           Search
  recent-posts     Recent posts: 5 items
  categories       Topics: 2 terms
  acme/shop:offers given for each page
```

- **A widget with nothing to show is left out**, with its title, and comes back by itself. `whisper region show` lists it with a `-`, and says why.
  `whisper region show --at 2027-01-01T00:00:00Z` shows the regions at another moment.
- **A text of your own** may have what [your content may have](configuration.md#html-in-content), but no `id`: `{ widget = "html", title = "About us", html = "<p>We sail.</p>" }`.
- **A plugin** gives its widget for each page, or gives none for it. It needs `propose-responses` in the [policy](extensions.md#capabilities).
  `whisper extension validate`, `install`, and the server list the widgets that a plugin offers.
- **When the site gets another theme**, the widgets stay. If the new theme has no region of that name, `whisper validate` says so (`region-not-in-theme`) and names those that it has.
- **The [built-in pages](themes.md#the-built-in-pages)** have no widgets. Visitors see them without a theme, and while it fails.

## Show widgets in a theme

A theme **declares** its regions: names of its own, each with a line that tells owners where it is. The usual name is `sidebar`; with it, a site keeps its widgets when it
changes its theme. The declaration is in the settings of the project, or, for a [child theme](child-themes.md), in `extension.toml`:

| Project | Where |
| ------- | ----- |
| Rust | `[package.metadata.whispercms.templates.regions.end]` in `Cargo.toml` |
| AssemblyScript | `"templates": { "regions": { "end": { "description": "…" } } }` below `whispercms` in `package.json` |
| Child theme | `[templates.regions.end]` in `extension.toml` |

<!-- region: extension.toml -->
```toml
[templates.regions.end]
description = "At the end of every page"
```

A child has the regions of its parent too. Declaring some needs `host_interface = "^0.3.12"`. The build writes that for Rust and AssemblyScript; in the `extension.toml` of a child
theme, write it yourself.

**Every template and partial** then has `regions`, with one value for each region that the theme declares: `regions.end.widgets` is the list of what visitors see there
now, often empty. This partial, `templates/parts/end.html`, is a whole region, which `{% include "parts/end" %}` shows:

<!-- region: templates/parts/end.html -->
```jinja
{% for widget in regions.end.widgets %}
<section>{% if widget.title %}<h2>{{ widget.title }}</h2>{% endif %}
{{ widget.html }}</section>
{% endfor %}
```

That is all that a theme needs. Every widget has these values:

| Value | What it is |
| ----- | ---------- |
| `kind` | `recent-posts`, `categories`, `tag-cloud`, `search`, `archives`, `html`, `menu`, or `plugin` |
| `title` | what is above it; missing for none |
| `title_language` | `en` if the title is one of WhisperCMS's own words and the site is in another language, for the attribute `lang`; otherwise missing |
| `html` | all of it but the title, as plain HTML, without an `id` or `class` |

**To give a kind a form of its own**, show its other values instead of `html`:

| `kind` | Values |
| ------ | ------ |
| `recent-posts` | `items`, each with `title`, `address`, `current`, and `date` if the owner wants dates |
| `categories` | `terms`, each with `name`, `address`, `current`, `below` for those below it, and `count` if the owner wants numbers |
| `tag-cloud` | `terms`, each with `name`, `address`, `current`, `count`, and `size` from 1 to 5 |
| `archives` | `periods`, each with `name` (`2026-12`, or `2026`), `year`, `month`, `address`, `current`, and `count` if the owner wants numbers |
| `search` | `address` of the search page, whose field is `q` |
| `menu` | `entries`, as [menus](menus.md#show-menus-in-a-theme) have them |
| `plugin` | `plugin`, such as `acme/shop`, and `name`, such as `offers` |

The default theme has a partial for each kind but `plugin`, so a child changes one by its own file of that name. This `templates/parts/widgets/recent-posts.html`, in a
child of the default theme, numbers the newest posts:

<!-- region: templates/parts/widgets/recent-posts.html -->
```jinja
<ol>
{%- for item in widget.items %}
<li><a href="{{ item.address }}"{% if item.current %} aria-current="page"{% endif %}>{{ item.title }}</a></li>
{%- endfor %}
</ol>
```

- Show `html` for a kind that you do not know: later versions may have more.
- Show nothing around a region without widgets, not even a heading.
- An owner may place a widget twice, so give nothing in it an `id`.
- `aria-current="page"` tells a screen reader which link is this page. Do not show it by colour alone.
- A page of the theme's own that gives its template a value `regions` has that instead. A feed has no regions, and a handler is not told of them.
- `tests/widgets.toml` of a new project tests a site with widgets.

The theme can refuse the widgets of plugins with `widgets = false` below [`accepts`](themes.md#what-plugins-propose). Those of WhisperCMS stay.

## Offer a widget in a plugin

[Extensions](extensions.md#widgets) has a whole plugin with a widget, in Rust and in AssemblyScript, and every rule. In short:

1. **Declare it** in the settings of the project, with a line for owners. They place it with the `id` of the plugin and its name, `acme/shop:offers`.
2. **Give it** when WhisperCMS tells of a request, or of what was found: `Widget::new("offers", "<p>Rope</p>")`. Its HTML may have what content of the site may have, without an `id`.
   A title is only a proposal: that of the owner goes first.
3. **Give none** for a page where there is nothing to show, or name the pages with `.on_kind("home")` or `.below("/shop/")`.

In `X-Whisper-Proposals`, which `whisper serve --development` sends, `applied` means that the widget was in the values of the templates. A template that shows no region on
some pages does not show it there either. `no-place` means that the owner has not placed it in a region of the theme.

## Coming from WordPress

| In WordPress | Here |
| ------------ | ---- |
| *Appearance → Widgets* | `[regions]` in `site.toml` |
| A sidebar, or a widget area | a region |
| *Recent Posts*, *Categories*, *Tag Cloud*, *Search*, *Archives*, *Custom HTML*, *Navigation Menu* | `recent-posts`, `categories`, `tag-cloud`, `search`, `archives`, `html`, `menu` |
| *Text*, *Image*, and other media | `html` |
| *Pages* | `menu`, with the pages that you choose |
| *Recent Comments*, *Calendar*, *RSS*, *Meta* | not here; a plugin can offer them |
| *Display as dropdown* | not here: it needs a script |
| *Inactive widgets* | not here: what you take out of `site.toml` is in its history |
| `register_sidebar()` | `templates.regions` |
| `dynamic_sidebar()` | a loop over `regions.sidebar.widgets` |
| `before_widget`, `before_title` | the template of the theme decides it |
| `register_widget()`, `WP_Widget` | `widgets` in the settings of a [plugin](extensions.md#widgets), and `Widget` |

As in WordPress, a page of the same site shows the same widgets whatever its template. Unlike there, widgets are changed by a commit, and hide by themselves while there is
nothing in them.
