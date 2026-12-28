# Menus

A site has menus of its own: lists of links in the order that you choose, such as the one at the top of every page. They are in `site.toml`, so they are
changed by a commit, like everything else of the site. A menu names your pages by their files, and so it follows them: when a page gets another title or
address, the menu has it, and a page that visitors may not see yet is not in it until they may.

- [Make a menu](#make-a-menu) is for owners of sites.
- [Show menus in a theme](#show-menus-in-a-theme) is for authors of themes.
- [Coming from WordPress](#coming-from-wordpress) says what is the same and what is not.

[Configuration](configuration.md#menus) has every setting, and [Extensions](extensions.md#entries-of-menus) says how plugins add entries.

## Make a menu

This menu has five entries, two of them below *About*. Each `item` is a file below `content/`, without `.md`: write those of your site. In `site.toml`:

<!-- menu: site.toml -->
```toml
[menus]
main = [
  { front_page = true, label = "Home" },
  { item = "pages/about", below = [
    { item = "pages/team" },
    { item = "pages/history", label = "Our history" },
  ] },
  { address = "https://shop.example.com/", label = "Shop" },
]

[menu_locations]
primary = "main"
```

1. `[menus]` has the menus, each with a name of your choice. Here it is `main`.
2. Each `{ … }` is an entry. It says where it leads, in one of these ways:

   | Write | It leads to |
   | ----- | ----------- |
   | `front_page = true` | the front page |
   | `item = "pages/about"` | a page, a post, or an item of your own types |
   | `term = "categories:boats"` | everything in a category, with a tag, or with another term |
   | `listing = "recipes"` | the list of a type of your own, or of the `posts` |
   | `address = "https://…"` | any address, also `/a/path/` of the site, `mailto:…`, or `tel:…`; it needs a `label` |

3. `label` is what visitors read. Without it, they read the title of the page, or the name of the term or the type.
4. `below` has the entries below one, to five levels in all. An entry with a `label` and entries below it need not lead anywhere: it is a heading for them.
5. `[menu_locations]` says where the theme shows the menu. The [default theme](default-theme.md) has two places, *locations*: `primary`, in the header of every
   page, and `footer`, at its end. `whisper extension validate extensions/<publisher>/<name>`
   lists those of another theme.

Check it, and commit it:

<!-- menu: commands -->
```sh
whisper validate
git commit -S -m "Add a menu" site.toml
```

`whisper validate` names each entry that leads to nothing, with its line. Commit the change, and soon after `whisper pull` or a push the menu is on every page; a server that does not run yet is started with `whisper serve`. The entry of the page that a
visitor is on is marked. In another terminal, `whisper menu show` lists what visitors see at this moment:

<!-- menu: shown -->
```text
main (primary)
  Home             /
  About            /about/
    Team           /about/team/
    - Our history  pages/history: left out, it is a draft
  Shop             https://shop.example.com/
```

The page `history` is a draft here. An entry whose page visitors do not see is left out, with everything below it, and comes back by itself when the page is
published. `whisper menu show --at 2027-01-01T00:00:00Z` shows the menu at another moment.

- **To take a menu away**, delete its line below `[menu_locations]`. The menu stays in the file for later.
- **When the site gets another theme**, the menus stay. If the new theme has no location of that name, `whisper validate` says so (`location-not-in-theme`)
  and names those that it has.
- **Without a theme**, and while it fails, the [built-in pages](themes.md#the-built-in-pages) show the menu at `primary`.

## Show menus in a theme

A theme **declares** its locations: names of its own, each with a line that tells owners where it is. The usual names are `primary` and `footer`; with them,
a site keeps its menus when it changes its theme. The declaration is in the settings of the project, or, for a
[child theme](child-themes.md), in `extension.toml`:

| Project | Where |
| ------- | ----- |
| Rust | `[package.metadata.whispercms.templates.locations.side]` in `Cargo.toml` |
| AssemblyScript | `"templates": { "locations": { "side": { "description": "…" } } }` below `whispercms` in `package.json` |
| Child theme | `[templates.locations.side]` in `extension.toml` |

<!-- location: extension.toml -->
```toml
[templates.locations.side]
description = "Beside the text of every page"
```

A child has the locations of its parent too. Declaring some needs `host_interface = "^0.3.11"`. The build writes that for Rust and AssemblyScript; in the
`extension.toml` of a child theme, write it yourself.

**Every template and partial** then has `menus`, with one value for each location that the theme declares, whether or not the site gave it a menu:

| Value | What it is |
| ----- | ---------- |
| `menus.side.assigned` | whether the site chose a menu for the location |
| `menus.side.entries` | the entries that visitors see now; often none |

An entry has a `label`, and:

| Value | What it is |
| ----- | ---------- |
| `address` | where it leads; none for a heading |
| `current` | whether it leads to this page |
| `above_current` | whether an entry somewhere below it does |
| `below` | the entries below it; often none |

A loop that ends in [`recursive`](templates.md#values-below-values) shows every level. This partial, `templates/parts/side.html`, is a whole menu, which
`{% include "parts/side" %}` shows:

<!-- location: templates/parts/side.html -->
```jinja
{%- if menus.side.entries %}
<nav aria-label="Side">
<ul>
{%- for entry in menus.side.entries recursive %}
<li>
{%- if entry.address %}<a href="{{ entry.address }}"{% if entry.current %} aria-current="page"{% endif %}>{{ entry.label }}</a>
{%- else %}<span>{{ entry.label }}</span>
{%- endif %}
{%- if entry.below %}
<ul>{{ loop(entry.below) }}</ul>
{%- endif %}</li>
{%- endfor %}
</ul>
</nav>
{%- endif %}
```

- Show nothing for a location without entries: a list without anything in it confuses screen readers. `assigned` is for a theme that shows something
  else until the owner chose a menu, as the footer of the default theme does.
- `aria-current="page"` tells a screen reader which entry is this page. Do not show it by colour alone.
- Labels are text, and templates escape them.
- A page of the theme's own that gives its template a value `menus` has that instead. A feed has no menus.
- A handler learns from `request.menus` how many entries there are, and can look them up with `site.menu("primary")`: see
  [what a handler gets](themes.md#what-a-handler-gets).
- `tests/menus.toml` of a new project tests a site with menus.

**Entries of plugins** come with the others, before or after those of the owner, and the theme does nothing for them. It can refuse them with `menus = false`
below [`accepts`](themes.md#what-plugins-propose). In `X-Whisper-Proposals`, which `whisper serve --development` sends, `applied` means that the entry was
in the values of the templates. A template that shows no menu on some pages does not show it there either.

To change a menu of the default theme, take its partial over in a child theme: `whisper theme take templates/parts/footer-menu.html --project harbour`.

## Coming from WordPress

| In WordPress | Here |
| ------------ | ---- |
| *Appearance → Menus* | `[menus]` in `site.toml` |
| *Display location* | `[menu_locations]` |
| *Custom Links* | `address`, with a `label` |
| A custom link to `#`, as a heading | an entry with a `label` and `below`, and nothing else |
| *Navigation Label* | `label` |
| *Automatically add new top-level pages* | not here: a menu has what you write |
| *CSS Classes*, *Open link in a new tab* | not here: how a menu looks is up to the theme |
| `register_nav_menus()` | `templates.locations` |
| `wp_nav_menu()` | a loop over `menus.primary.entries` |
| `current-menu-item`, `current-menu-ancestor` | `current`, `above_current` |
| `wp_nav_menu_items` | [entries of plugins](extensions.md#entries-of-menus), which can add and change nothing else |

As in WordPress, an entry stays with its page when the address of the page changes. Unlike there, an entry also hides by itself while visitors cannot see the page.
