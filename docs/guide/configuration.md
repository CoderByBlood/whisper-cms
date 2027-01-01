# Configuration

WhisperCMS has two layers of configuration (Principles X and XI):

- **Site configuration** (`site.toml`) is about the site itself. It is kept in the site's Git
  repository, so every change to it is versioned and reviewed like content. Every instance of the
  site reads the same file.
- **Local instance settings** (the settings file) are about one machine: where the site
  directory is, and where the repository comes from. They are never committed.

Both are TOML, checked against the schemas below, and read once when a command starts. If either
is invalid, the command stops before it does anything else and reports every problem it found
(exit status 78).

`whisper init <DIR> --admin <NAME>` creates both, and `whisper validate` checks them
(`whisper validate --help` lists the options). The site repository also holds the site's policy,
in `policy/`, which is described in [policy](policy.md), and its extensions, in `extensions/`, which are
described in [extensions](extensions.md). What a site chooses for an extension, its settings, is in `settings/`, in files that
[extensions](extensions.md#settings) describes too.

## Where the files are

```text
<site directory>/              site_directory, from the local settings
└── repository/                the instance's working copy of the site repository
    ├── .git/
    ├── site.toml              the site configuration
    └── settings/              the settings of extensions, if any
        └── acme/shop/
            ├── settings.toml          for every environment
            └── settings.staging.toml  what differs in `staging`

<settings file>                the local instance settings
```

The settings file is the first of:

1. `--settings <FILE>`;
2. the `WHISPER_SETTINGS` environment variable;
3. the default location:

| Platform | Default settings file |
| -------- | --------------------- |
| macOS | `$HOME/Library/Application Support/WhisperCMS/instance.toml` |
| Windows | `%APPDATA%\WhisperCMS\instance.toml` |
| Linux and others | `$XDG_CONFIG_HOME/whispercms/instance.toml`, or `$HOME/.config/whispercms/instance.toml` |

The default file may be missing when `--site-dir` or `WHISPER_SITE_DIR` gives the site
directory. A file named by `--settings` or `WHISPER_SETTINGS` must exist.

Each file must be UTF-8 without a byte-order mark and at most 1 MiB, or 4 MiB for
`site.toml`. `site.toml` must be a regular file in the repository, not a link; the settings file may be a link, as container
platforms mount it so.

## Site configuration

```toml
schema = 1

[site]
title = "Example"
description = "Notes on examples"
base_address = "https://example.com/"
time_zone = "Europe/London"
default_category = "uncategorized"

[environments]
production = "main"
staging = "staging"

[taxonomies.series]
name = "Series"
hierarchical = true
kinds = ["posts"]
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `schema` | integer | yes | — | `1`. |
| `site.title` | string | yes | — | 1–200 characters, no control characters, no leading or trailing whitespace. |
| `site.description` | string | no | — | 1–1,000 characters, no control characters except line feeds, no leading or trailing whitespace. |
| `site.base_address` | string | yes | — | An absolute `http` or `https` address with a host and no user name, password, query, or fragment, whose path does not start with `/_whisper/`, where the server's own addresses are. A trailing `/` is added. |
| `site.time_zone` | string | no | `"UTC"` | An IANA time zone name, such as `Europe/London`. |
| `site.language` | string | no | — | A standard language code, such as `en` or `pt-BR`: the language by whose rules [a search](#search) finds other forms of a word. |
| `environments` | table of strings | yes | — | 1–16 entries. Each name is 1–32 characters: a lowercase letter, then lowercase letters, digits, or `-`. Each value is a Git branch name of 1–100 ASCII letters, digits, `-`, `_`, `.`, and `/`, not starting with `-`, `.`, or `/`, not ending with `/`, `.`, or `.lock`, without `..`, `//`, or `/.`, and not `HEAD`. No two environments may name the same branch. |
| `site.default_category` | string | no | — | The path of a category, such as `uncategorized` or `news/general`: 1–10 slugs separated by `/`. Posts that list no category are filed under it, and `content/taxonomies/categories.toml` must define it. |
| `site.theme` | string | no | — | The name of a theme, `publisher/name`: the one [extension](extensions.md) that shows the site. For a [child theme](child-themes.md), name the child; its parent is found by its manifest. Without it, or when it cannot be loaded, the site is shown on WhisperCMS's built-in pages. |
| `site.icon` | string | no | — | The picture that stands for the site, such as in the tabs of browsers, by its [reference](media.md): a square PNG in `media/` that is at least 512 pixels wide, a medium of a library, or a complete address. |
| `site.plugin_order` | array of strings | no | — | The names of [plugins](extensions.md), `publisher/name`, that run before all others, in this order: at most 1,000, each once. Plugins that it does not name follow by their full names. When two plugins want the same, the first wins. |
| `taxonomies` | table | no | — | At most 32 entries, each a [custom taxonomy](#custom-taxonomies) keyed by its slug: 1–32 lowercase letters, digits, and `-`. A slug may not be `categories` or `tags`, which are built in, nor a front-matter field (`title`, `slug`, `status`, `author`, `date`, `updated`, `excerpt`, `featured_image`, `template`, `sticky`, `parent`). |
| `types` | table | no | — | At most 32 entries, each a [custom content type](#custom-content-types) keyed by its slug: 1–32 lowercase ASCII letters, digits, and `-`. A slug may not be `posts`, `pages`, `taxonomies`, or `patterns`, which are folders of `content/` already, nor a taxonomy's slug. |
| `fields` | table | no | — | The [custom fields](#custom-fields) of each kind: a table keyed by `posts`, `pages`, or a declared type's slug, each holding at most 64 fields keyed by name, 8 of them queryable. |
| `permalinks.posts` | string | no | `"/{year}/{month}/{day}/{slug}/"` | A [structure](#permalinks) of tokens and words; `{category}` may be used. |
| `permalinks.category_base` | string | no | `"category"` | A [base](#permalinks): category archives are at `/<base>/<path>/`. |
| `permalinks.tag_base` | string | no | `"tag"` | A [base](#permalinks): tag archives are at `/<base>/<slug>/`. |
| `permalinks.author_base` | string | no | `"author"` | A [base](#permalinks): author archives are at `/<base>/<name>/`. |
| `permalinks.page_base` | string | no | `"page"` | A [base](#permalinks): page 2 of an archive or listing is at `…/<base>/2/`. |
| `permalinks.date_base` | string | no | `""` | Empty, for date archives at `/2026/12/`, or a [base](#permalinks), for `/<base>/2026/12/`. |
| `permalinks.per_page` | integer | no | `10` | 1–100. |
| `permalinks.automatic_redirects` | boolean | no | `true` | `false` stops [redirects](#redirects) from addresses that changed. |
| `search.enabled` | boolean | no | `true` | `false` turns [searching](#search) off. |
| `search.base` | string | no | `"search"` | A [base](#permalinks): the search page is at `/<base>/`. |
| `search.leave_out` | array of strings | no | — | The kinds whose items the [search page](#search) does not show: `posts`, `pages`, or declared types, each once. |
| `feeds.enabled` | boolean | no | `true` | `false` turns [feeds](#feeds) off. |
| `feeds.base` | string | no | `"feed"` | A [base](#permalinks): the feed of a page is at its address and `<base>/`. |
| `feeds.entries` | integer | no | `10` | 1–100. |
| `feeds.text` | string | no | `"full"` | `full` or `summary`: what a [feed](#feeds) has of each item. |
| `discovery.search_engines` | boolean | no | `true` | `false` asks search engines not to list anything of the site. |
| `discovery.public_environment` | string | no | — | The [environment](#search-engines) that search engines may list. Without it, `production`, or the only one. |
| `sitemap.enabled` | boolean | no | `true` | `false` turns the [sitemap](#sitemap) off. |
| `sitemap.without_types` | array of strings | no | — | The kinds whose items and listing are not in the [sitemap](#sitemap): `posts`, `pages`, or declared types. |
| `sitemap.without_taxonomies` | array of strings | no | — | The taxonomies whose archives are not in the [sitemap](#sitemap): `categories`, `tags`, or declared ones. |
| `sitemap.authors` | boolean | no | `true` | `false` leaves the archives of authors out of the [sitemap](#sitemap). |
| `robots.disallow` | array of strings | no | — | What no [crawler](#crawlers) may read, each a path such as `/drafts/`. |
| `robots.allow` | array of strings | no | — | What [crawlers](#crawlers) may read although a shorter path is disallowed. |
| `robots.crawlers` | table | no | — | Rules for single [crawlers](#crawlers) beside those for all, each a `[robots.crawlers.<name>]` table. |
| `front_page.page` | string | no | — | The path of the [page at the home address](#the-front-page), such as `welcome` for `content/pages/welcome.md`. The latest posts are there without it. |
| `front_page.posts` | string | no | — | The path of the page at whose address the latest posts are then. |
| `menus` | table | no | — | The site's [menus](#menus), each a list of entries, `[[menus.<name>]]`. |
| `menu_locations` | table of strings | no | — | The menu that each location of the theme shows, by its name. |
| `regions` | table | no | — | The [widgets](#widgets) in each region of the theme, each a list of them, `[[regions.<region>]]`. |
| `library` | table | no | — | The places outside the site where media are kept, each a `[library.<name>]` table; at most 32. |
| `media.variants` | string | no | — | The name of the library that makes the variants of the pictures in `media/`. |
| `redirects` | array of tables | no | — | At most 10,000 [redirects](#redirects), each a `[[redirects]]` table. |
| `html.attributes` | array of strings | no | — | At most 100 attributes that every element [content may hold](#html-in-content) may have, such as `class`. |
| `html.elements` | table | no | — | At most 100 [elements](#html-in-content) that content may also hold, or that get more attributes, each with a list of at most 100 attributes. |
| `rate_limit.enabled` | boolean | no | `true` | `false` switches the [limit for each visitor](#limits-for-visitors) off. |
| `rate_limit.requests_per_minute` | integer | no | `1200` | 1–1,000,000: the requests that one visitor may send a minute. |
| `rate_limit.burst` | integer | no | — | 1–1,000,000: the requests that one visitor may send at once after a rest. Half of `requests_per_minute`, rounded up, when not set: 600 with the default. |
| `cors` | array of tables | no | — | At most 100 [rules for other websites](#other-websites), each a `[[cors]]` table. |

No other settings are allowed, at any level.

The site configuration's fingerprint, `sha256:` and 64 hexadecimal digits, identifies its
values: two files with the same values have the same fingerprint, whatever their comments,
order, or spacing. `whisper validate` prints it.

### The starter file

`whisper init` writes this file, with the title taken from the directory name unless `--title`
gives one:

```toml
# WhisperCMS site configuration. It is versioned with the site, and every instance of the site
# reads it. Reference: docs/guide/configuration.md

# The schema version of this file.
schema = 1

[site]
# The site's title.
title = "blog"

# A short description of the site.
# description = "Notes on examples"

# The public address the site is served from.
base_address = "http://localhost:8080/"

# The IANA time zone dates are shown in.
time_zone = "UTC"

# The language of the site, by whose rules a search finds other forms of a word.
# language = "en"

# The path of the category a post without any is filed under.
# default_category = "uncategorized"

# The theme that shows the site, `publisher/name`; the built-in pages do when none.
# theme = "publisher/name"

# The picture that stands for the site: a square PNG in `media/`, at least 512 pixels wide.
# icon = "icon.png"

# The plugins that run first, in this order; the others follow by their full names.
# plugin_order = ["publisher/name"]

# Each environment's name and the branch that holds it.
[environments]
production = "main"
# staging = "staging"

# The site's own taxonomies, each a `[taxonomies.<slug>]` table.
# [taxonomies.series]
# name = "Series"
# hierarchical = true
# kinds = ["posts"]

# The site's own content types, each a `[types.<slug>]` table.
# [types.recipes]
# name = "Recipes"
# hierarchical = false

# The custom fields of each kind, each a `[fields.<kind>.<name>]` table.
# [fields.posts.subtitle]
# type = "text"
# max_length = 200

# The addresses of posts, archives, and numbered pages.
# [permalinks]

# The structure of posts' addresses.
# posts = "/{year}/{month}/{day}/{slug}/"

# The first segment of category archives.
# category_base = "category"

# The first segment of tag archives.
# tag_base = "tag"

# The first segment of author archives.
# author_base = "author"

# The segment before the number of a numbered page.
# page_base = "page"

# The first segment of date archives; empty for none.
# date_base = ""

# The number of items each page of an archive or listing shows, 1–100.
# per_page = 10

# Whether an address that changed redirects to the present one.
# automatic_redirects = true

# The search page.
# [search]

# Whether visitors can search the site.
# enabled = true

# The segment that is the address of the search page.
# base = "search"

# The kinds whose items the search page does not show.
# leave_out = []

# The RSS and Atom feeds.
# [feeds]

# Whether the site has feeds.
# enabled = true

# The segment after a page's address that names its feed.
# base = "feed"

# The number of entries that a feed has at most, 1–100.
# entries = 10

# What a feed has of each item: `full` text, or a `summary`.
# text = "full"

# What search engines may list.
# [discovery]

# Whether search engines may list the site.
# search_engines = true

# The environment that search engines may list; `production`, or the only one, when none.
# public_environment = "production"

# The addresses that search engines get.
# [sitemap]

# Whether the site has a sitemap.
# enabled = true

# The kinds whose items and listing the sitemap does not have.
# without_types = []

# The taxonomies whose archives the sitemap does not have.
# without_taxonomies = []

# Whether the sitemap has the archives of authors.
# authors = true

# What crawlers may read, for robots.txt.
# [robots]

# What no crawler may read, each a path such as `/drafts/`.
# disallow = ["/drafts/"]

# What crawlers may read although a shorter path is disallowed.
# allow = ["/drafts/open/"]

# Rules for single crawlers beside those for all, each a `[robots.crawlers.<name>]` table.
# [robots.crawlers.GPTBot]
# disallow = ["/"]

# A page at the home address.
# [front_page]

# The page at the home address, by its path below content/pages, instead of the latest posts.
# page = "welcome"

# The page at whose address the latest posts are then, by its path below content/pages.
# posts = "news"

# The site's menus, each a list of entries, `[[menus.<name>]]`.
# [menus]
# main = [
#   { front_page = true, label = "Home" },
#   { item = "pages/about", below = [{ term = "categories:news" }] },
#   { address = "https://example.com/", label = "Elsewhere" },
# ]

# The menu that each location of the theme shows, by its name.
# [menu_locations]
# primary = "main"

# The widgets in each region of the theme, each a list of them, `[[regions.<region>]]`.
# [regions]
# sidebar = [
#   { widget = "search" },
#   { widget = "recent-posts", count = 5 },
#   { widget = "categories", title = "Topics", counts = true },
#   { widget = "archives" },
# ]

# The places outside the site where media are kept, each a `[library.<name>]` table; at most 32.
# [library.photos]
# plugin = "acme/photocloud"
# values = { account = "regatta" }

# [media]
# The name of the library that makes the variants of the pictures in `media/`.
# variants = "photos"

# The site's own redirects, each a `[[redirects]]` table.
# [[redirects]]
# from = "/old-shop/"
# to = "/shop/"

# More HTML for content. What each addition lets it do: docs/guide/configuration.md
# [html]
# More HTML attributes that content may give any element it may hold.
# attributes = ["class"]

# More HTML that content may hold: elements, each with a list of its attributes.
# [html.elements]
# iframe = ["src", "title", "width", "height"]

# The limit for each visitor.
# [rate_limit]

# Whether `whisper serve` limits how often one visitor may ask.
# enabled = true

# The requests one visitor may send a minute, 1–1,000,000.
# requests_per_minute = 1200

# The requests one visitor may send at once, 1–1,000,000; half of those a minute when none.
# burst = 600

# Other websites whose scripts may read this one, each rule a `[[cors]]` table.
# [[cors]]
# path = "/media/"
# origins = ["https://app.example.com"]
```

## Custom taxonomies

Besides the built-in `categories` (hierarchical) and `tags` (flat), which classify posts, a site
may declare its own taxonomies. Each `[taxonomies.<slug>]` table declares one; its slug becomes
the front-matter field that lists an item's terms, and `content/taxonomies/<slug>.toml` defines
them (see [Content](content.md#taxonomies)).

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `name` | string | yes | — | 1–200 characters on one line. |
| `hierarchical` | boolean | no | `false` | `true` lets its terms have parents, as categories do; `false` keeps them flat, as tags are. |
| `kinds` | array of strings | yes | — | `posts`, `pages`, or [declared types](#custom-content-types), each once. |
| `base` | string | no | — | A [base](#permalinks): its term archives are at `/<base>/<path>/`. Its slug when not given. |

## Custom content types

Besides posts and pages, a site may declare its own kinds of content. Each `[types.<slug>]` table
declares one; its items are the files under `content/<slug>/`, checked, indexed, and listed as
posts and pages are (see [Content](content.md#custom-content-types)). A type is dated, as posts
are, unless it is hierarchical, as pages are.

```toml
[types.recipes]
name = "Recipes"

[types.docs]
name = "Docs"
hierarchical = true
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `name` | string | yes | — | 1–200 characters on one line. |
| `hierarchical` | boolean | no | `false` | `true` gives its items parents and paths, as pages have; `false` gives them dates, `sticky`, and the newest-first order of posts. |
| `base` | string | no | — | A [base](#permalinks): its listing is at `/<base>/`, and a hierarchical type's items at `/<base>/<parent slugs>/<slug>/`. Its slug when not given, which must then be a base too. |
| `permalink` | string | no | — | A dated type's [structure](#permalinks), without `{category}`. `/<base>/{slug}/` when not given. A hierarchical type has none. |

## Custom fields

Each kind, posts and pages included, may declare typed fields of its own. A
`[fields.<kind>.<name>]` table declares one: `<kind>` is `posts`, `pages`, or a declared type's
slug, and `<name>` is 1–64 lowercase ASCII letters, digits, and `_`, starting with a letter. Items
give their values under a `fields` table in their front matter (see
[Content](content.md#custom-fields)), where each is checked against its declaration.

```toml
[fields.recipes.servings]
type = "integer"
required = true
min = 1
max = 50
queryable = true

[fields.recipes.cuisine]
type = "choice"
values = ["thai", "french", "mexican"]
default = "thai"

[fields.recipes.ingredients]
type = "text"
list = true
max_count = 100
searchable = true
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `type` | string | yes | — | One of the field types below. |
| `list` | boolean | no | `false` | `true` makes the value a list of values of the type; an empty list is no value. |
| `required` | boolean | no | `false` | `true` makes every item of the kind give a value. Refused with `default`. |
| `default` | the field's type | no | — | The value of an item that gives none, which every rule of the field must accept. Refused with `required`. |
| `queryable` | boolean | no | `false` | `true` indexes the field, so the site can list the items of the kind whose values meet up to 8 conditions (equal to a value, a list holding a value, or a range), sorted by it; at most 8 fields of a kind. Refused for `long_text`, `address`, and `media`. |
| `searchable` | boolean | no | `false` | `true` lets [a search](#search) find items by the words in the field. Only for `text`, `long_text`, and `choice`, and lists of them. |
| `label` | string | no | — | The label editors show, 1–200 characters on one line; the field's name when none. |
| `min_length` | integer | no | — | For `text` and `long_text`: the fewest characters. |
| `max_length` | integer | no | — | For `text` and `long_text`: the most characters, at most 10,000. |
| `min` | the field's type | no | — | For `integer`, `decimal`, and `date`: the least value. |
| `max` | the field's type | no | — | For `integer`, `decimal`, and `date`: the greatest value, not below `min`. |
| `values` | array of strings | no | — | For `choice`, and required there: the values allowed, 1–100 different strings. |
| `kinds` | array of strings | no | — | For `reference`, and required there: the kinds of items it may name, `posts`, `pages`, or declared types. |
| `min_count` | integer | no | — | For lists: the fewest values. |
| `max_count` | integer | no | — | For lists: the most values, at most 1,000. |

| Field type | Value in front matter |
| ---------- | --------------------- |
| `text` | A string of 1–10,000 characters on one line. |
| `long_text` | A string of 1–10,000 characters; line breaks allowed. |
| `integer` | A whole number. |
| `decimal` | A number, finite; whole numbers are accepted. |
| `boolean` | `true` or `false`. |
| `date` | A date and time in UTC, ending in `Z`, without quotes, such as `2026-12-17T08:30:00Z` ([Dates](content.md#dates)). |
| `choice` | One of the field's `values`. |
| `address` | An `https://` address. |
| `media` | A path under `media/`, such as `2026/soup.jpg`, a medium of a [library](#libraries), such as `library:photos/2026/soup.jpg`, or an `https://` address; or a table with it as `file`, and `alt` or `decorative` for a picture, or `name` for anything else ([Media](media.md)). |
| `reference` | An item of the site, `<kind>/<path>`, such as `recipes/2026/thai-soup`, of one of the field's `kinds`. |

A rule the field's type does not have is refused as an unknown setting, and so is a field of a
kind the site does not have. Changing a declaration changes the site's configuration fingerprint,
so the index is rebuilt.

## Permalinks

Every post, page, item of a declared type, archive, and listing has one public address,
computed from the `[permalinks]` table and the `base` and `permalink` of each type and taxonomy.
A site that sets none gets WordPress's defaults, listed in the [site table](#site-configuration).
Each of WordPress's common settings has a structure that keeps its addresses:

| WordPress setting | WordPress structure | `permalinks.posts` | A post's address |
| ----------------- | ------------------- | ------------------ | ---------------- |
| Day and name (the default) | `/%year%/%monthnum%/%day%/%postname%/` | `"/{year}/{month}/{day}/{slug}/"` | `/2026/12/17/hello-world/` |
| Month and name | `/%year%/%monthnum%/%postname%/` | `"/{year}/{month}/{slug}/"` | `/2026/12/hello-world/` |
| Post name | `/%postname%/` | `"/{slug}/"` | `/hello-world/` |
| Category and name | `/%category%/%postname%/` | `"/{category}/{slug}/"` | `/guides/rust/hello-world/` |
| Custom, with a word | `/blog/%author%/%postname%/` | `"/blog/{author}/{slug}/"` | `/blog/ana/hello-world/` |

WordPress's *Category base* and *Tag base* are `category_base` and `tag_base`, and *Blog pages
show at most* is `per_page`. Its *Plain* (`/?p=123`) and *Numeric* (`/archives/123`) settings
name posts by a database number, which files do not have, so have no structure. A site may also
set some of each:

```toml
[permalinks]
posts = "/{category}/{slug}/"
category_base = "topics"
date_base = "archive"
per_page = 20

[types.recipes]
name = "Recipes"
base = "food"
permalink = "/food/{year}/{slug}/"

[taxonomies.audience]
name = "Audience"
kinds = ["posts"]
base = "for"
```

A **structure** is 1–255 characters: `/`, then segments each followed by `/`. A segment is a
token or a word. The tokens are `{year}`, `{month}`, `{day}`, `{slug}`, `{author}`, and, for
posts only, `{category}`, the full path of the post's first category or of the default
category. `{slug}` must be the last token, each token appears at most once, `{month}` needs
`{year}` before it, and `{day}` needs `{month}`. Dates are those of the site's time zone. A page
is at its parents' slugs and its own: an about page is at `/about/`, and a page below it at
`/about/team/`. An item of a hierarchical type is too, under its type's base.

A **base**, and a word of a structure, is 1–100 lowercase ASCII letters, digits, and `-`, and
not four digits, which is the shape of a year. No two bases may be the same: the category,
tag, author, page, date, search, and feed bases, and each type's and taxonomy's.

Date archives are at `/2026/`, `/2026/12/`, and `/2026/12/17/`, author archives at
`/author/<name>/`, and page 2 of any archive or listing at `…/page/2/`. These addresses, and
the bases, are reserved: `whisper validate` reports an item whose address would be one. Each
page of an archive or listing shows `per_page` items.

## Search

Visitors search the site at `/search/`, which shows what they look for and the items that have it, the
best matches first:

```toml
[site]
language = "pt-BR"

[search]
base = "busca"
leave_out = ["pages"]
```

`language` is the standard code of the site's language. In a language whose rules WhisperCMS knows, a
search also finds other forms of a word, so that `boat` finds `boats`, and very common words such as
`the` need not be in what it finds. The languages with rules are Arabic, Danish, Dutch, English, Finnish,
French, German, Greek, Hungarian, Italian, Norwegian, Portuguese, Romanian, Russian, Spanish, Swedish,
Tamil, and Turkish. Without a language, or in another one, words are found as they are, whatever their
case and accents, and `whisper validate` gives the notice `search-without-rules`.

The rules are the published ones of the [Snowball](https://snowballstem.org/) project. They do not know every
form: in English, `child` does not find `children`, and in French, `photos` does not find `photo`. Whoever
finds nothing can try another form.

`leave_out` names the kinds whose items the page does not show, `enabled = false` turns searching off,
with no page at the address, and [`searchable`](#custom-fields) adds the words of a field. A change of
these settings, except `leave_out`, takes effect with the next index, which every commit builds.

## Feeds

A feed lets readers follow a site with a program of theirs. The posts of a site, each category, tag, and
other term, each author, and each declared type with a listing have one in RSS and one in Atom, at the
address of the page and `feed/` or `feed/atom/`:

```toml
[feeds]
base = "feed"
entries = 10
text = "full"
```

`entries` is how many items a feed has at most, the newest first. With `text = "summary"` it has the
excerpt of each item, and not the whole text. `enabled = false` turns feeds off, with nothing at their
addresses. A change of `base` or `enabled` takes effect with the next index, which every commit builds.
`whisper validate` reports content and redirects at the address of a feed.

People follow a feed at its address, and their programs remember which entries they showed:

- **A site from WordPress keeps its readers.** The addresses are the same, and `/feed/rss2/`, `/?feed=rss2`, and their siblings lead to them.
  Programs may show the newest entries once more after the move.
- **A title, a slug, a date, or a term may change.** No entry appears a second time, and the feed of a renamed term leads to the new address.
- **Another file name makes an entry new**, as the name of its file is what it is known by: programs show the post once more. To change its address,
  change its `slug` and keep the file.
- **After a change of `base`**, declare a [redirect](#redirects) from each feed that has readers, such as from `/feed/` to `/rss/`.
- **At another host name**, let the old one redirect to the new one. Programs show the newest entries once more. A change from `http://` to `https://`
  has no such effect.

A theme can [make feeds itself](themes.md#feeds), such as for a podcast, and plugins can [add to them](extensions.md#additions-to-feeds). When one of
them fails, readers get the feed that WhisperCMS makes.

## Search engines

A site can have several environments, such as `production` and `staging`. Only one of them is meant for the public, and search engines may list
only that one. It is `production`, or the only environment there is. A site whose public environment has another name says so:

```toml
[discovery]
public_environment = "live"
```

Every other environment asks search engines not to list it, without a setting. When there are several environments and it is not clear which one is
public, `whisper validate` reports it. `search_engines = false` asks search engines to list nothing, not even the public environment.

## Sitemap

A sitemap tells search engines the address of everything that is published. Parts of it can be left out:

```toml
[sitemap]
without_types = ["pages"]
without_taxonomies = ["tags"]
authors = false
```

What is left out has its page as before, and is only not in the sitemap. `enabled = false` turns the sitemap off.

## Crawlers

WhisperCMS writes `/robots.txt`, which tells crawlers what they may read. Without settings they may read everything but the server's own addresses
below `/_whisper/`. More rules are paths:

```toml
[robots]
disallow = ["/drafts/", "/*.pdf$"]
allow = ["/drafts/open/"]

[robots.crawlers.GPTBot]
disallow = ["/"]
```

A path begins with `/` and covers every address that begins with it. `*` stands for anything, and `$` for the end. Where several paths fit, the longest
one decides. Other characters are written as browsers do, such as `%20` for a space. A path has at most 500 characters.

The rules in `[robots]` hold for all crawlers, also for those with a table of their own. The name of a table is what the crawler calls itself, and
capitals make no difference. At most 100 crawlers have a table:

| Setting | Type | Required | Default | Rules |
| --- | --- | --- | --- | --- |
| `disallow` | array of strings | no | — | What it may not read; `/` for everything. |
| `allow` | array of strings | no | — | What it may read although a shorter path is disallowed. |

`disallow` and `allow` have at most 100 paths together in each table. As the rules for all are repeated for every name, all of them may take at most
200 KiB in robots.txt.

These rules are a request that most crawlers follow. They protect nothing, and an address that nobody may read can still be listed by a search
engine that found it elsewhere. Crawlers look for the file at the top of a host only. A site below a path has none, and `whisper validate` says what
to add to the one of the host.

## The front page

The latest posts are at the home address, also when there are none yet. To have a page there, as WordPress's
*Your homepage displays* does, name it, and another one for the posts:

```toml
[front_page]
page = "welcome"   # content/pages/welcome.md is at /
posts = "news"     # the latest posts are at /news/, the address of content/pages/news.md
```

The title of the posts page stands above the posts, and its text above those of the first page. Without `posts`, no page
lists the posts, and visitors reach them by their categories, tags, authors, dates, search, and feed, which all stay where they are.

- The front page's own address, `/welcome/`, leads to `/`, and `/page/2/` to `/news/page/2/`. Links in content follow by themselves.
- Pages below either keep their addresses.
- While visitors do not see the front page, because it is a draft, private, scheduled, or below such a page, everything is as if
  the table was not there. `whisper validate` says so. A front page with a date in the future appears by itself, and the posts move then.

`whisper validate` reports a page that does not exist, and one that is named for both.

## Menus

[Menus](menus.md) shows how to make one, step by step. A site has menus of its own, and says where the theme shows them:

```toml
[menus]
main = [
  { front_page = true, label = "Home" },
  { item = "pages/about", below = [
    { item = "pages/about/team" },
  ] },
  { term = "categories:boats" },
  { listing = "posts", label = "News" },
  { address = "https://shop.example.com/", label = "Shop" },
]
legal = [{ item = "pages/privacy" }]

[menu_locations]
primary = "main"
footer = "legal"
```

An entry leads to one target, or to none if it has a label and entries below it:

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `label` | string | no | — | What visitors read; the name of the target when none. |
| `front_page` | boolean | no | — | `true` for the home address. |
| `item` | string | no | — | An item, by its path below `content/` without `.md`, such as `pages/about`. |
| `term` | string | no | — | The archive of a term, by its taxonomy and path, such as `categories:boats/sail`. |
| `listing` | string | no | — | The listing of the `posts`, or of a declared type. |
| `address` | string | no | — | A path on the site, or an `https:`, `http:`, `mailto:`, or `tel:` address; needs a `label`. |
| `below` | array of tables | no | — | The entries below this one, to five levels in all. |

An entry without a `label` has the title of the item, the name of the term or type, or the title of the site for the home address. A
label has at most 200 characters. Because an entry names an item by its file, its address and title follow the item by themselves.

A menu can also be written with a table for each entry, `[[menus.main]]`, and `[[menus.main.below]]` for those below the last one. A site
has at most 32 menus, and a menu at most 500 entries on five levels. One menu can be at several locations, and a menu that is assigned to none is
not shown. The theme says [which locations it has](extensions.md#the-manifest).

## Widgets

[Widgets](widgets.md) shows how to fill a sidebar, step by step. A theme declares regions, and a site says which widgets are in each, in
their order:

```toml
[regions]
sidebar = [
  { widget = "search" },
  { widget = "recent-posts", count = 5, dates = true },
  { widget = "categories", title = "Topics", counts = true },
  { widget = "acme/shop:offers" },
]
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `widget` | string | no | — | What it is: `recent-posts`, `categories`, `tag-cloud`, `search`, `archives`, `html`, `menu`, or `publisher/name:widget` for one of a plugin. Every widget needs it. |
| `title` | string | no | — | What is above it, at most 200 characters; the usual title of its kind when not there, and none for `""`. |
| `type` | string | no | `posts` | For `recent-posts`: `posts`, or a declared type whose items have dates. |
| `term` | string | no | — | For `recent-posts`: only items with this term or one below it, such as `categories:boats/sail`. |
| `count` | integer | no | — | How many it shows. For `recent-posts` 1 to 20, usually 5; for `tag-cloud` 1 to 100, usually 45; for `archives` 1 to 120, usually 12. |
| `dates` | boolean | no | `false` | For `recent-posts`: whether each has its date. |
| `taxonomy` | string | no | — | For `categories` one with levels, usually `categories`; for `tag-cloud` any, usually `tags`. |
| `counts` | boolean | no | `false` | For `categories` and `archives`: whether each has the number of its items. |
| `nested` | boolean | no | `true` | For `categories`: whether terms are below their parents; `false` shows one list. |
| `by` | string | no | `month` | For `archives`: `month` or `year`. |
| `html` | string | no | — | For `html`, which needs it: what it shows, at most 16 KiB, of what content of the site may have, and without `id`. |
| `menu` | string | no | — | For `menu`, which needs it: the name of a menu of the site. |

The usual titles are *Recent posts*, *Categories*, *Tags*, *Search*, and *Archives*, and for another type or taxonomy its name. `menu` and
`html` have none, and a plugin gives its own.

A region can also be written with a table for each widget, `[[regions.sidebar]]`. A site fills at most 16 regions, each with at most 32
widgets, and may have the same widget twice. A widget shows only what visitors see, and one with nothing to show is left out. The theme
says [which regions it has](extensions.md#the-manifest).

## Libraries

A library is a place outside the site where [media](media.md) are kept, such as a photo service. A plugin knows the addresses there:

```toml
[library.photos]
plugin = "acme/photocloud"
values = { account = "regatta" }
```

Content then references a file there as `library:photos/2026/start.jpg`. Each `[library.<name>]` table has these settings:

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `plugin` | string | yes | — | The plugin that makes the addresses, such as `acme/photocloud`. |
| `values` | table of strings | no | — | What the plugin asks for, such as the name of an account. |

The name of a library has lowercase letters, digits, and single hyphens. A site has at most 32, and several can have one plugin, with other values.
The [policy](policy.md#grants-file) has to grant the plugin `serve-media`, with the hosts. If a library cannot be used, that alone does not make the site invalid,
and `whisper library list` and `whisper validate` say why. A plugin that cannot do without a grant that it lacks is an error, as for every plugin. `variants` under `[media]` names the one that makes
[smaller forms](media.md#smaller-pictures-for-small-screens) of the pictures in the folder `media/`.

## Redirects

A `[[redirects]]` table sends visitors of an old address to another one:

```toml
[[redirects]]
from = "/old-shop/"
to = "/shop/"

[[redirects]]
from = "/docs/v1/"
to = "https://docs.example.net/en/"
permanent = false
below = true
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `from` | string | yes | — | A path on the site, starting with `/`, with the path of `site.base_address` if it has one; at most 32 segments, without a query or fragment, and not the home address. |
| `to` | string | yes | — | A path on the site, without a query or fragment, or an `https://` address without a user name or password. |
| `permanent` | boolean | no | `true` | `true` tells browsers and search engines that the old address is gone for good; `false` that it may come back. |
| `below` | boolean | no | `false` | `true` also redirects everything below `from`, to the same path below `to`, which must then end in `/` when it is an `https://` address: `/docs/v1/install/` to `https://docs.example.net/en/install/`. |

Letter case and a trailing `/` in `from` make no difference, and neither do a query and fragment
in a request. The redirect from exactly an address wins over one of everything below another, and
of those the nearest above the address wins. What visitors see at an address wins over any
redirect. Redirects may follow one another, at most 10 times, and a visitor is sent straight to
the last address.

Most changes need no entry: when a commit changes the address of a post, page, or item of a
declared type, by a new slug, date, parent, or file name, or the address of a term's archive or
of a type's listing, the old address redirects to the present one by itself (see
[Content](content.md#when-an-address-changes)). `permalinks.automatic_redirects = false` turns
that off. A declared redirect wins over an automatic one.

### Moving from WordPress

A site that keeps its WordPress permalink structure (see [Permalinks](#permalinks)) needs no
redirects for its posts and pages. Declare those WordPress or a plugin made: `from` is the old
path and `to` the new one. Some common ones:

```toml
# Attachments and feeds that moved.
[[redirects]]
from = "/wp-content/uploads/"
to = "/media/"
below = true

# A site that was in a folder.
[[redirects]]
from = "/wordpress/"
to = "/"
below = true
```

Addresses that differ only in their query, such as `/?p=123`, cannot be redirected, and neither
can patterns: declare each address, or everything below one.

## HTML in content

Content may hold the HTML of text: structure, tables, quotes, lists, figures, images, details,
abbreviations, and code ([the list](content.md#html)). Anything else is reported and never reaches
visitors. A site can permit more:

```toml
[html]
attributes = ["class"]                       # on every permitted element

[html.elements]
iframe = ["src", "width", "height", "title"] # a new element, with the attributes it may have
p = ["style"]                                # more attributes for an element already permitted
```

Everyone who may write content can then use it, so permit only what content needs:

| Addition | What content can then do to visitors |
| -------- | ------------------------------------ |
| `class` | Take the look of any part of the theme, such as a menu, or of a warning that is not one. |
| `style` | Set colours, fonts, and sizes; nothing that moves an element over others or loads anything. [Some functions of CSS](content.md#html) are cut off. |
| `id` | Already permitted. Each is given only once in an item. |
| `iframe` with `src` | Show a page of any `https` site inside the post, which sees visitors' network addresses and may run its own scripts in its frame. Limit the sites with a content security policy. |
| `iframe` with `allow` | Let that page ask for the camera, the position, or payments. |
| `video`, `audio`, `source` with `src` | Load from any `https` site, which sees visitors' network addresses, as images do. |
| `form` with `action`, `input`, `button` | Ask visitors for anything, such as a password, and send it to any site. |
| `a` with `target` | Open links in a new window. |
| `a` with `download` | Save a file instead of showing it. |

What would run script in the page, or change the page as a whole, can never be permitted: `script`,
`style`, `object`, `embed`, `applet`, `param`, `base`, `meta`, `link`, `title`, `head`, `body`,
`html`, `frame`, `frameset`, `noframes`, `noscript`, `noembed`, `template`, `xmp`, `plaintext`,
`svg`, `math`, custom elements, and elements HTML does not have; and the attributes `on…`,
`srcdoc`, `ping`, `http-equiv`, and those that [HTMX runs](templates.md#htmx), such as `hx-on:click` and `hx-vals`. Addresses in any attribute follow the
[rules of links and images](content.md#links-and-images), and the text inside an `iframe` or a
`textarea` is dropped.

An inline `style` may set these properties, and no `url()` in any of them:
`background-color`, `color`, `direction`, `font-family`, `font-size`, `font-style`,
`font-variant`, `font-weight`, `height`, `letter-spacing`, `line-height`, `list-style-type`,
`max-height`, `max-width`, `min-height`, `min-width`, `text-align`, `text-decoration`,
`text-indent`, `text-transform`, `vertical-align`, `white-space`, `width`, `word-break`,
`word-spacing`.

When a site stops permitting an element, `whisper validate` reports every item that uses it.

## Limits for visitors

[`whisper serve`](usage.md#what-visitors-get) lets each visitor send 600 requests at once and 1,200 a minute, which no
reader comes near. A page with 50 images takes 51. A site may set other numbers, or none:

```toml
[rate_limit]
requests_per_minute = 300
burst = 100
```

A visitor is an IPv4 address, or a network of 64 bits of IPv6, so people in one office share their limit. Every
request counts, those that are refused too, but for the health address. Whoever has used theirs up is
answered 429 with the number of seconds to wait. `enabled = false` switches the limit off; then limit
visitors in the proxy in front of the server. Each visitor may also have at most 100 connections open, which is not
a setting.

Behind a proxy, the server must be told who the visitor is: see
[trusted proxies](usage.md#behind-a-proxy).

## Other websites

A browser lets a script of one website read another only when that other website permits it. Without a
rule, this site permits none. A `[[cors]]` table permits some, or every one, to read an address and everything
below it:

```toml
[[cors]]
path = "/media/fonts/"
origins = ["*"]

[[cors]]
path = "/media/"
origins = ["https://app.example.com", "http://localhost:3000"]
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `path` | string | yes | — | A path on the site, starting with `/`, with the path of `site.base_address` if it has one; that alone, such as `/`, is the whole site. At most 32 segments, without a query or fragment, and not below `/_whisper/`. |
| `origins` | array of strings | yes | — | 1–100 websites, each `https://` or `http://`, a host, and a port if it is not the usual one, without a path; or `["*"]` for every one. `*` cannot stand for a part of a host. |

Where several rules cover an address, only the one with the longest path applies. Letter case and a trailing
`/` in `path` make no difference. Permitted websites may read (`GET` and `HEAD`), also parts of files, and never
with the visitor's cookies. A rule hides nothing: whatever the site publishes, everyone can still open and
programs can still read. What it decides is what other websites' scripts see in a visitor's browser.

## Local instance settings

```toml
schema = 1
site_directory = "/srv/whisper/example"
repository = "https://git.example.com/example.git"
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `schema` | integer | yes | — | `1`. |
| `site_directory` | string | yes | — | A path. A relative path is relative to the settings file's directory. |
| `repository` | string | no | — | A path, or a remote address: `https://host/path` without a user name or password, `ssh://[user@]host[:port]/path`, or `user@host:path`. `http://` and `git://` are refused. `whisper pull` clones and pulls from paths (which need the `git` program) and `https://` addresses; SSH addresses are refused there until a later release. |
| `repository_certificate` | string | no | — | A PEM file holding the certificate authority of a self-hosted HTTPS Git server, trusted besides the platform's trust store; relative to the settings file's directory. `whisper pull` refuses a file it cannot read or that holds no certificate (exit 78). |
| `trusted_commit` | string | no | — | The full id of a commit, 40 lowercase hexadecimal digits: the first commit this instance trusts. `whisper pull` needs it (exit 78) and takes only later commits signed by someone the [policy](policy.md#signers-file) allows. Copy it from a source you trust, such as `git log` in the repository you committed it in. |
| `secrets.key` | string | no | `"file"` | Where the secrets store's protection key comes from: `"file"` (a file that WhisperCMS makes, or the one in `secrets.key_file`) or `"environment"` (the `WHISPER_SECRETS_KEY` variable). See [Secrets](secrets.md#the-protection-key). |
| `secrets.key_file` | string | no | — | A key file of your own, in place of the one that WhisperCMS makes; refused when `secrets.key` is `"environment"`. A path outside the site directory, relative to the settings file's directory. [Who may read it](secrets.md#a-key-file-of-your-own) is checked. |
| `server.listen` | string | no | `"127.0.0.1:8080"` | Where [`whisper serve`](usage.md#run-a-server) listens: an IP address and a port, such as `0.0.0.0:80` or `[::1]:8080`, not a host name. Port `0` lets the system choose a free one, which is then reported. |
| `server.environment` | string | no | — | The environment `whisper serve` serves, one of those in `site.toml`. Needed when the site has more than one. |
| `server.trusted_proxies` | array of strings | no | `["127.0.0.0/8", "::1"]` | At most 100 IP addresses and networks, such as `10.0.0.5` or `192.168.0.0/24`, of the [proxies](usage.md#behind-a-proxy) whose `X-Forwarded-For` `whisper serve` believes. `[]` believes none. Never name a network that visitors are in: they could pretend to be anyone. |
| `server.behind_proxy` | boolean | no | `false` | `true` when a [proxy](https.md#behind-a-proxy) in front of the server encrypts for visitors. The server then answers trusted proxies and this machine only. Refused together with a certificate. |
| `server.http_listen` | string | no | — | Where visitors who come by plain HTTP are sent to HTTPS: an IP address and a port, or `"off"`. When not given: port 80 of the address in `server.listen` if that has port 443, and otherwise nowhere. Only with a certificate. |
| `server.additional_hosts` | array of strings | no | `[]` | At most 99 other host names that lead to the site, such as `www.example.com`. The certificate covers them too, and their visitors are sent to `site.base_address`. Only with a certificate. |
| `server.notices.from` | string | no | — | Whose [notices](live-content.md#tell-the-server-of-new-commits) of new commits the server takes: `"github"`, `"gitlab"`, or `"forgejo"`. Its secret is `repository.notice`. Needs `repository`. When not given, nobody can tell the server anything. |
| `server.certificate.chain` | string | no | — | Required in a `[server.certificate]` table, for [your own certificate](https.md#your-own-certificate): a PEM file with the certificate, followed by those that lead to its authority; relative to the settings file's directory. |
| `server.certificate.key` | string | no | — | Required in a `[server.certificate]` table: a PEM file with the key, relative to the settings file's directory. On Unix it must not be readable or writable by its group or others. |
| `server.automatic_certificate.accept_terms` | boolean | no | — | Required in a `[server.automatic_certificate]` table, for an [automatic certificate](https.md#an-automatic-certificate): `true` accepts the [terms of Let's Encrypt](https://letsencrypt.org/repository/), or of the authority you name. |
| `server.automatic_certificate.contact` | string | no | — | An e-mail address at which the authority may reach you. |
| `server.automatic_certificate.authority` | string | no | `"https://acme-v02.api.letsencrypt.org/directory"` | The `https://` address of the directory of a certificate authority (ACME). |
| `server.automatic_certificate.authority_root` | string | no | — | A PEM file with the only root that is trusted for a private authority; relative to the settings file's directory. |
| `outbound.proxy` | string | no | — | The [proxy](usage.md#a-proxy-on-the-way-out) through which `whisper serve` calls the services of plugins and its certificate authority: `http://` or `https://` with a host and a port, such as `http://proxy.example.lan:3128`, without a path, user, or password; or `none`. When not given, that of the variable `HTTPS_PROXY` or `ALL_PROXY` |
| `outbound.proxy_user` | string | no | — | The user that the proxy asks for: 1 to 128 visible characters without `:`. Its password is the [secret](secrets.md) `outbound.proxy.password`. Only with a proxy in `outbound.proxy` |
| `outbound.direct` | array of strings | no | — | At most 100 host names, such as `example.lan`, which hold for those below them too, and IP addresses and networks, such as `10.0.0.0/8`, that are reached without the proxy. Only with a proxy in `outbound.proxy` |

With the default `server.listen`, only this machine can reach the server. A server that others can reach
encrypts, with your own or an automatic certificate, or is behind a proxy that does: without one of them
`whisper serve` does not start. [HTTPS](https.md) says how to set up each, step by step. Whatever is in `media/`
and whatever is published can then be read by anyone who can reach the address.

Site settings (`site`, `title`, `description`, `base_address`, `time_zone`, `environments`, `rate_limit`,
`cors`, and the others above) are refused here: change them in `site.toml`, where they are versioned.

These settings can also be given for one command, and then win over the file:

| Setting | Option | Variable |
| ------- | ------ | -------- |
| `site_directory` | `--site-dir <DIR>` | `WHISPER_SITE_DIR` |
| `repository` | `--repository <SOURCE>` | `WHISPER_REPOSITORY` |
| `server.listen` | `--listen <ADDRESS>` (`whisper serve`) | `WHISPER_LISTEN` (`whisper serve`) |
| `server.environment` | `--environment <NAME>` (`whisper serve`) | `WHISPER_ENVIRONMENT` (`whisper serve`) |

An option wins over its variable, which wins over the file. An empty variable counts as unset.
A relative path given this way is relative to the current directory.

## Problems

Every problem names its file and, where it has one, its line and column, the setting, what was
expected, and how to fix it. Problems never include a setting's value, other than the address a
redirect leads from, so reports are safe to share. At most 50 problems are listed per file, followed by a count of the rest.

| Code | Meaning |
| ---- | ------- |
| `syntax` | The file is not valid TOML. |
| `not-utf8` | The file is not UTF-8 text. |
| `byte-order-mark` | The file starts with a byte-order mark. |
| `too-large` | `site.toml` is larger than 4 MiB, or another file than 1 MiB. |
| `is-link` | `site.toml` is a link. |
| `not-found` | The file does not exist. |
| `unreadable` | The file cannot be read. |
| `unsupported-schema` | The file's `schema` is not `1`: it needs a newer release, or migrating. |
| `unknown-setting` | A setting the schema does not have; a close name is suggested. |
| `site-setting-in-local-settings` | A site setting in the settings file. |
| `missing-setting` | A required setting is missing. |
| `wrong-type` | A setting has the wrong kind of value. |
| `invalid-value` | A setting's value breaks its rule. |
| `duplicate-branch` | Two environments name the same branch. |
| `no-public-environment` | The site has several environments, none is `production`, and `discovery.public_environment` does not say which one [search engines](#search-engines) may list. |
| `unknown-environment` | `discovery.public_environment` names an environment that the site does not have. |
| `reserved-name` | A declared taxonomy's slug is `categories`, `tags`, or a front-matter field; or a declared type's slug is `posts`, `pages`, `taxonomies`, `patterns`, or a taxonomy's. |
| `credential-in-address` | An address contains a user name or password. |
| `insecure-address` | A repository address uses `http://` or `git://`, or a redirect leads to an `http://` address. |
| `bad-structure` | `permalinks.posts` or a type's `permalink` breaks a rule of [structures](#permalinks), such as one without `{slug}` or with an unknown token. |
| `same-base` | Two settings give the same [base](#permalinks), such as `permalinks.tag_base` and that of a type or taxonomy. |
| `redirect-loop` | Redirects lead back to one another, or more than 10 follow one another. |
| `duplicate-redirect` | Two redirects lead from one address. |
| `bad-redirect` | A redirect's `from` or `to` is an address it may not have. |
| `unknown-page` | `[front_page]` names a page that is not there. |
| `unknown-library` | `media.variants` or a setting of an extension names a [library](#libraries) that is not there. |
| `unknown-menu` | `[menu_locations]` or a widget names a menu that is not there. |
| `unknown-term` | An entry of a menu or a widget names a term that is not there. |
| `unknown-widget` | A widget is one of a plugin that is not installed, or that does not offer it. |
| `widget-html` | The HTML of a widget has something that [content may not have](#html-in-content), or an `id`, or nothing. |
| `unknown-item` | An entry of a menu leads to an item that is not there. |
| `redirect-hides-content` | A redirect leads from the address of an item, a term archive, or a listing, which visitors see instead. |

The policy files in `policy/` are checked with the same rules, and have problem codes of their
own: see [policy](policy.md#problems). So have the [extensions](extensions.md#problems) in `extensions/`, and their settings in `settings/`.
