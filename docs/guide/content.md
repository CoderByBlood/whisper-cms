# Content

A site's posts and pages are Markdown files in its repository, under `content/`. Each starts with
front matter, its fields, in TOML or YAML. `whisper validate` checks every file and reports every
problem with its place and its fix (specs/009-posts-and-pages).

## Folders

```text
repository/
  content/
    posts/          dated items, listed in archives
      2026/
        hello.md
    pages/          standalone items, in a hierarchy
      about.md
      about/
        team.md
    taxonomies/     the terms of each taxonomy
      categories.toml
      tags.toml
    patterns/       pieces of text that several items show
      letters.md
```

- Only `content/posts/`, `content/pages/`, `content/taxonomies/`, `content/patterns/`, and the folders of
  your [custom types](#custom-content-types) may be in `content/`. Only files ending in `.md` may be in those of items, in folders
  as deep as you like, only the `<taxonomy>.toml` file of each taxonomy in `taxonomies/`
  ([Taxonomies](#taxonomies)), and only `<name>.md` files in `patterns/`, without folders
  ([Patterns](components.md#use-a-pattern)). Anything else is a problem: images belong in `media/`.
- Files and folders whose name starts with `.` are ignored, at any depth.
- Links are never followed: a link under `content/` is a problem.

## Identity

An item is known by its kind and its path in its kind's folder, without `.md`:
`content/posts/2026/hello.md` is the post `2026/hello`, and `content/pages/about/team.md` is the
page `about/team`. Paths are compared in Unicode composed form (NFC), so two paths that differ only
in capitals or in how an accent is stored are a problem: they cannot both exist on macOS and
Windows.

## Front matter

The first line chooses the format: `+++` for TOML and `---` for YAML. The front matter ends at the
next line that is the same delimiter; everything after it is the body, kept exactly as written.
Spaces and tabs after a delimiter are allowed, and lines may end with LF or CRLF.

### A complete post in TOML

```markdown
+++
title = "Hello, world"
slug = "hello-world"
status = "published"
author = "ana"
date = 2026-12-17T09:30:00Z
updated = 2026-12-18T00:00:00Z
excerpt = "The first post of the site."
featured_image = { file = "2026/hello.jpg", alt = "A hand that waves" }
sticky = true
+++
# Hello

The body, in Markdown.
```

### A complete post in YAML

```markdown
---
title: Hello, world
slug: hello-world
status: published
author: ana
date: 2026-12-17T09:30:00Z
updated: 2026-12-18T00:00:00Z
excerpt: |-
  The first post of the site,
  on two lines.
featured_image:
  file: https://example.com/hello.jpg
  alt: A hand that waves
sticky: true
---
# Hello

The body, in Markdown.
```

### YAML

YAML front matter means what the same TOML means. Values are typed as TOML types them:
`true` and `false` are booleans, and dates are dates; every other value is text, so `yes`, `no`,
and `on` are text. An empty value, `~`, or `null` is no value. Text may be quoted or not.

These are refused, each where it is: anchors (`&`), aliases (`*`), tags (`!`), merge keys (`<<`),
a key given twice, keys that are not text, a second document, and collections nested more than 16
levels deep.

## Fields of a post

| Field | Type | Required | Default | Allowed values |
| ----- | ---- | -------- | ------- | -------------- |
| `title` | string | yes | — | The title: 1–200 characters on one line. |
| `slug` | string | no | the file name | The name in its address: 1–100 lowercase letters and digits of any script, with single hyphens between them. |
| `status` | string | no | `"draft"` | Whether visitors see it: `draft`, `published`, `scheduled`, or `private`. |
| `author` | string | yes | — | The admin it belongs to: the name of an admin in the policy, enabled or disabled. |
| `date` | date-time | no | — | When it is published: a date and time in UTC; required unless `status` is `draft`. |
| `updated` | date-time | no | — | When it was last changed: a date and time in UTC, not before `date`, which it needs. |
| `excerpt` | string | no | — | A short summary: 1–1,000 characters of plain text; line breaks are allowed. |
| `featured_image` | string or table | no | — | Its picture: a medium, as a table with `file`, and `alt` or `decorative`. |
| `gallery` | array of strings or tables | no | — | Its pictures, in order: at most 200 media, each as `featured_image`. |
| `attachments` | array of strings or tables | no | — | What it offers for download, in order: at most 50 media, each a path in `media/`, `library:…`, or an `https://` address, or a table with `file` and `name`. |
| `template` | string | no | — | The template to show it with: one that the site's theme offers for its kind, such as `landing`. |
| `sticky` | boolean | no | `false` | Whether it is kept at the top of lists: `true` or `false`. |
| `categories` | array of strings | no | `site.default_category`, if set | The categories it is filed under: each a defined category's path, such as `guides/rust`, or its last slug when no other category ends with it; at most 100. |
| `tags` | array of strings | no | — | Its tags: each a slug, such as `release`, defined in `content/taxonomies/tags.toml` or not; at most 100. |
| `fields` | table | no | — | The values of the custom fields its kind declares in `site.toml`, keyed by name. |

## Fields of a page

| Field | Type | Required | Default | Allowed values |
| ----- | ---- | -------- | ------- | -------------- |
| `title` | string | yes | — | The title: 1–200 characters on one line. |
| `slug` | string | no | the file name | The name in its address: 1–100 lowercase letters and digits of any script, with single hyphens between them. |
| `status` | string | no | `"draft"` | Whether visitors see it: `draft`, `published`, `scheduled`, or `private`. |
| `author` | string | yes | — | The admin it belongs to: the name of an admin in the policy, enabled or disabled. |
| `date` | date-time | no | — | When it is published: a date and time in UTC; required when `status` is `scheduled`. |
| `updated` | date-time | no | — | When it was last changed: a date and time in UTC, not before `date`, which it needs. |
| `excerpt` | string | no | — | A short summary: 1–1,000 characters of plain text; line breaks are allowed. |
| `featured_image` | string or table | no | — | Its picture: a medium, as a table with `file`, and `alt` or `decorative`. |
| `gallery` | array of strings or tables | no | — | Its pictures, in order: at most 200 media, each as `featured_image`. |
| `attachments` | array of strings or tables | no | — | What it offers for download, in order: at most 50 media, each a path in `media/`, `library:…`, or an `https://` address, or a table with `file` and `name`. |
| `template` | string | no | — | The template to show it with: one that the site's theme offers for its kind, such as `landing`. |
| `parent` | string | no | — | The page it is below: that page's path under `content/pages/`, without `.md`. |
| `fields` | table | no | — | The values of the custom fields its kind declares in `site.toml`, keyed by name. |

`sticky` is a field of posts only and `parent` of pages only: either on the other kind is a
problem that says where the file belongs. A page has the field of each [custom
taxonomy](#taxonomies) that classifies pages. A slug taken from the file name is put in composed
form first; a file name that is not a valid slug, such as `Hello World.md`, needs a `slug` field.

A theme may offer templates to choose from, such as one without a heading for landing pages. `template` names
one of them. If the active theme does not offer it, or not for items of that kind, `whisper validate` warns with
`template-not-offered` and says which it does offer, and the item is shown as if the field was not there. So an
item keeps working when the site changes its theme.

## Custom content types

A site may declare its own kinds of content in `site.toml` (see
[Configuration](configuration.md#custom-content-types)). The items of a declared type live under
`content/<slug>/`, such as `content/recipes/2026/thai-soup.md`, and have the fields of posts when
the type is dated, or of pages when it is hierarchical: `content/recipes/` holds dated items, with
`date` and `sticky`, and a hierarchical type's items have `parent`, naming an item of the same
type. A folder of `content/` that no type declares is a problem.

## Custom fields

Each kind, posts and pages included, may declare typed fields of its own (see
[Configuration](configuration.md#custom-fields)). An item gives their values in its `fields` table:

```toml
+++
title = "Thai soup"
author = "ana"
date = 2026-12-17T08:30:00Z

[fields]
servings = 4
cuisine = "thai"
ingredients = ["lemongrass", "coconut milk"]
related = ["recipes/2026/green-curry"]
+++
```

```yaml
---
title: Thai soup
author: ana
date: 2026-12-17T08:30:00Z
fields:
  servings: 4
  cuisine: thai
  ingredients: [lemongrass, coconut milk]
  related: [recipes/2026/green-curry]
---
```

Each value is checked against its field's type and rules; a field the kind does not declare, a
declared field written outside `fields`, and a required field without a value are problems. An
empty list is no value. A field without a value takes its default when it is read, and a file is
never rewritten to add one. A `reference` names an item of the site by kind and path; naming an
item that does not exist is the problem `unknown-reference`, and naming one of a kind the field
does not take is `wrong-kind`.

## Taxonomies

Taxonomies classify posts and pages, as on WordPress. Every site has two, for posts:

- `categories`, **hierarchical**: a category may be below another, such as `guides/rust` below
  `guides`;
- `tags`, **flat**: each tag stands alone.

A site may declare its own in `site.toml` ([Configuration](configuration.md#custom-taxonomies)),
hierarchical or flat, for posts, pages, or both. Each taxonomy's slug is the front-matter field
that lists an item's terms:

```toml
+++
title = "Hello"
author = "ana"
categories = ["rust", "news"]
tags = ["release"]
series = ["intro/part-1"]
+++
```

### Terms

A term is known by its taxonomy and its **path**: its slug, after its parent's path and a `/` when
it has one, at most 10 slugs deep. Each slug is 1–100 lowercase letters and digits of any script,
with single hyphens between them. A field lists at most 100 terms, each once, and each by its
whole path, or, in a hierarchical taxonomy, by its last slug when no other term of the taxonomy
ends with it: `rust` names `guides/rust` unless `news/rust` is defined too. A term holds the items
that list it and those of the terms below it, each once.

The terms of a taxonomy are defined in `content/taxonomies/<taxonomy>.toml`, in path order or not:

```toml
[[terms]]
path = "guides"
name = "Guides"
description = "How to do things."

[[terms]]
path = "guides/rust"
name = "Rust"
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `path` | string | yes | — | Where the term is: its slug, after its parent's path and a `/` when it has one, such as `guides/rust`; at most 10 slugs. |
| `name` | string | yes | — | The name visitors see: 1–200 characters on one line. |
| `description` | string | no | — | What it is about: 1–1,000 characters of plain text; line breaks are allowed. |

A term's parent must be defined in the same file. A file defines at most 10,000 terms, each path
once. Every term of a hierarchical taxonomy must be
defined. A flat taxonomy's terms may be used without a definition, as WordPress tags are: they are
named after their slug, and `whisper taxonomy list` marks them `undefined`.

### The default category

When `site.default_category` names a category ([Configuration](configuration.md#site-configuration)),
a post that lists no category is filed under it. It must be defined in
`content/taxonomies/categories.toml`.

### What visitors see

The index answers, at any moment, each term's visible posts (newest first) and pages (by path),
and the visible posts holding every one of up to 8 terms. A hidden item is in no answer, and no
answer counts it ([Statuses and what visitors see](#statuses-and-what-visitors-see)).

## Statuses and what visitors see

| Status | Visitors see it | `date` |
| ------ | --------------- | ------ |
| `draft` (the default) | Never. | Optional. |
| `published` | From its `date`; a published page without a date always. | Required for a post. |
| `scheduled` | From its `date`. | Required. |
| `private` | Never: only signed-in admins see it. | Required for a post. |

`published` and `scheduled` differ only in intent: a published item whose date is still to come
is held until then, exactly as a scheduled one is, and a scheduled item whose date has passed is
shown, exactly as a published one is. An item becomes visible at its date's instant, that instant
included. A page is visible only when every page above it is, so a page under a draft or private
page is hidden, and a page under a page scheduled later appears with it.

A hidden item is answered as a missing one wherever visitors look: no listing, archive, feed,
sitemap, or search result shows it, and its address gives the same answer as an address that names
nothing. Administration still sees every item.

A sticky post (`sticky = true`) comes before the others in the main listing of the latest posts,
newest first among the sticky posts, and only while it is visible: a sticky draft, or a sticky
post scheduled for later, is not listed. Every other listing keeps date order.

What visitors see depends only on the commit and the moment: the same commit at the same moment
always gives the same answers. `whisper content list --at MOMENT` shows it for any moment
(docs/guide/usage.md).

## Dates

Every date is stored in UTC, as a date and time that ends in `Z`, without quotes in either format:

```toml
date = 2026-12-17T08:30:00Z
```

An offset such as `+02:00` is not a time zone: it says how far a clock is from UTC at one moment, and
nothing about other dates. So files hold only the moment, in UTC, and the site's time zone,
`site.time_zone` in `site.toml` (docs/guide/configuration.md), holds the rules that turn it into the
local time people see: in addresses, in date archives, in templates, and in listings. With
`time_zone = "Europe/Paris"`, the date above is shown as 09:30 on 17 December. Changing the time zone
changes what is shown, never what is stored.

Seconds may be left out, and fractions of a second have at most nine digits. A day alone
(`2026-12-17`), a time without `Z` (`2026-12-17T09:30:00`), and another offset
(`2026-12-17T09:30:00+01:00`) are refused.

## Hierarchy

A page names the page it is below with `parent`, by its path. The parent must be a page whose file
exists: a parent whose file has problems of its own is not reported again. A page may not be its
own ancestor, and a hierarchy may be at most 10 levels deep, the top page being level 1. Two posts
may not share a slug, and neither may two pages with the same parent.

## Addresses

Every item that is not a draft has one public address, from its slug, its date, its author, its
category, and its parents' slugs, as `site.toml` sets them (docs/guide/configuration.md, Permalinks):
`/2026/12/17/hello-world/` by default for a post, and `/about/team/` for a page below `about`. A
draft without a date has none until it is given one. Addresses are compared without capitals and
however accents are stored, so `/About/` names the page `about`, and is redirected to its
canonical address `/about/`. Changing a slug, a date, a category, or a parent changes the address,
and the old one [redirects to it](#when-an-address-changes).
The home address shows the latest posts, unless the site names a
[front page](configuration.md#the-front-page): while visitors see that page, it is at the home
address, and the latest posts are at the address of the posts page, if one is named.
No two items, and no item and an archive or listing, may share an address, and no item may take
the shape of an archive or of a numbered page: `whisper validate` reports each with its fix.
`whisper content list` shows each item's address, and `whisper address resolve` tells what any
address names at a moment (docs/guide/usage.md).

### When an address changes

When a commit changes an address visitors could see, the old one redirects to the present one by
itself, permanently and in one step, however often it changed. This covers:

- an item whose slug, date, category, author, or parent changes, and every page below a page whose
  slug changes;
- an item whose file is renamed or moved while its body stays the same, byte for byte, and no other
  file of those commits has that body. To rename a file and edit its body, use two commits: the
  rename first;
- every item, term archive, and listing that a change of `[permalinks]`, or of a type's or
  taxonomy's settings, moves, with the numbered pages of archives and listings.

The old addresses are found in the repository's history at each `whisper rebuild-index`, so nothing
is written into content files, and a deleted index loses none. An address counts only if visitors
could see it while its commit was the last one, by the time of the next commit: renaming a draft, or a
scheduled item before its date, leaves no redirect.

- Content wins: when another item takes an old address, visitors see that item.
- A redirect in `site.toml` from an address wins over an automatic one.
- When several items had one address, the last to leave it that visitors see is the one it leads to.
- An old address of an item that is deleted, or hidden from visitors, is not found, as if it had
  never been.
- The home address and the archives of dates and authors never redirect by themselves.

`whisper redirect list` shows every redirect and where it leads (docs/guide/usage.md), and
`permalinks.automatic_redirects = false` turns automatic ones off.

## The body

The body is [CommonMark](https://spec.commonmark.org/0.31.2/) with GitHub's additions: tables,
strikethrough, task lists, footnotes, and bare web addresses as links. `whisper content render`
prints what visitors get (docs/guide/usage.md). Where a body holds HTML, GitHub's and CommonMark's rules
say what is HTML and what is text.

### Links and images

Write a link to another item as the path of its file, from the folder of the file it is in. It also
works in an editor and on GitHub:

```md
See [about us](../../pages/about.md), or [the team](../../pages/about.md#team).

![A bowl of soup](../../../media/2026/soup.jpg)
```

Visitors get a link to the item's present address, whatever its slug, date, or the permalink
settings become. When they do not see the item at the moment, or it has no address, they get the
link's text without a link, so nothing tells that the item exists.

| Written | Leads to |
| ------- | -------- |
| `../pages/about.md#team` | The item of that file, and the section in it. The file must exist, and be named exactly so, capitals included. |
| `../../media/2026/soup.jpg` | The file in `media/`, at `/media/2026/soup.jpg` below the base address. It must exist, and be named exactly so, capitals included. |
| `/shop/` | That address on the site, the base address's path included. It is kept as written, and not checked, since something other than content may answer it. |
| `library:photos/2026/start.jpg` | That medium of the [library](media.md#media-with-a-service) `photos`, which `site.toml` must name. |
| `https://…`, `http://…`, `mailto:…`, `tel:…` | There. |
| `#team` | A section of the item itself. |

- Write a space in a path as `%20`, and `%` as `%25`.
- Images, and anything else the page loads by itself, must be a file in `media/`, a medium of a library, or an
  `https://` address.
- Anything else is refused: other schemes, such as `javascript:`, a user name or password in the
  address, and a path that leaves `content/` and `media/`.

### Pictures need a text

Somebody who cannot see a picture hears or reads its text instead, and so does everybody when it does not load. So each
picture says what it shows, or that it tells a reader nothing. A picture that says neither is the problem `missing-alt`.

| Where | With a text | Without meaning for the reader |
| ----- | ----------- | ------------------------------ |
| In a body | `![A bowl of soup](../../../media/2026/soup.jpg)` | `<img src="../../../media/2026/line.svg" alt="">` |
| In front matter | `featured_image = { file = "2026/soup.jpg", alt = "A bowl of soup" }` | `featured_image = { file = "2026/line.svg", decorative = true }` |

- `![](soup.jpg)` is a problem too, since nothing tells whether the text was left out on purpose.
- Say what the picture tells a reader at this place, in at most 1,000 characters. "Picture of" adds nothing.
- `whisper validate` warns with `alt-is-file-name` when the text is only the name of the file, and with `link-without-name`
  when a picture without a text is all there is in a link: nobody could tell where that link leads.
- A picture in `media/` gets its width and height in the page, so the text below it stays where it is while the picture
  loads. If you write a `width` or `height` yourself, yours stay.

### Sections

Each heading has an anchor made from its text: in lowercase, with a hyphen for every run of
characters other than letters and digits. `## Getting started` is at `#getting-started`, and
`## Überblick & Ziele` at `#überblick-ziele`. A second one with the same text gets `-1`, the next
`-2`, and one without any letter or digit is `section`. An `id` written in HTML is kept, and no
heading takes it.

### HTML

A body may hold HTML, of these elements:

`a`, `abbr`, `b`, `bdi`, `bdo`, `blockquote`, `br`, `caption`, `cite`, `code`, `col`, `colgroup`,
`dd`, `del`, `details`, `dfn`, `div`, `dl`, `dt`, `em`, `figcaption`, `figure`, `h1`, `h2`, `h3`,
`h4`, `h5`, `h6`, `hr`, `i`, `img`, `input`, `ins`, `kbd`, `li`, `mark`, `ol`, `p`, `pre`, `q`,
`rp`, `rt`, `ruby`, `s`, `samp`, `section`, `small`, `span`, `strong`, `sub`, `summary`, `sup`,
`table`, `tbody`, `td`, `tfoot`, `th`, `thead`, `time`, `tr`, `u`, `ul`, `var`, `wbr`.

Each may have `dir`, `id`, `lang`, and `title`; `a` may have `href` and `aria-label`; `code` a
`class` that starts with `language-`; `input` is only the disabled checkbox of a task list; and:

| Element | Attributes |
| ------- | ---------- |
| `blockquote` | `cite` |
| `col` | `span` |
| `colgroup` | `span` |
| `del` | `cite`, `datetime` |
| `details` | `open` |
| `img` | `alt`, `height`, `sizes`, `src`, `srcset`, `width` |
| `ins` | `cite`, `datetime` |
| `li` | `value` |
| `ol` | `reversed`, `start`, `type` |
| `q` | `cite` |
| `td` | `align`, `colspan`, `rowspan` |
| `th` | `align`, `colspan`, `rowspan`, `scope` |
| `time` | `datetime` |

Anything else is a problem, and never reaches visitors. A site can permit more in
`site.toml` (docs/guide/configuration.md, HTML in content), except what would run script or change the
page as a whole. Text that looks like HTML, such as `Vec<String>`, is read as an element: write it
between backticks, or write `&lt;` for `<`. Comments are dropped, and an element left open is
closed where its part of the body ends.

Where a site permits `style`, only colours, fonts, sizes, and the like stay. `rgb()`, `calc()`, and `min()` may be used in
them. Functions that the cleaning does not know, such as `var()`, are cut off, together with everything that follows
them in the same `style`: of `width: 1px; color: var(--brand); height: 2px`, only the width has an effect. Use a class
of the theme for such a look.

### Components

A body may hold components that the site's plugins offer, such as `<acme-shop-notice kind="warning">`, and show a
pattern with `<use-pattern name="letters" />`. [Components and patterns](components.md) says how, and which
problems they have.

## Limits

| Limit | Value |
| ----- | ----- |
| File size | 16 MiB |
| Front matter size | 64 KiB |
| YAML nesting | 16 levels |
| Page levels | 10 |
| Title | 200 characters |
| Slug | 100 characters |
| Excerpt | 1,000 characters |
| Address of a medium | 2,048 characters |
| Text or caption of a picture | 1,000 characters |
| Pictures in a gallery | 200 |
| Attachments | 50 |
| Elements inside each other in a body | 100 |
| Attributes on one HTML tag | 100 |
| Unclosed formatting, such as `<b>` | What a browser would repeat in each later paragraph may make the HTML 4 times as long, plus 1 MiB. |
| `&` and the like in one run of text | A browser's work on them is bounded; only text of several hundred thousand comes near. |
| Problems listed per file | 50; the rest are counted |

## Problems

Each problem names its code, the file, the line and column where there is one, the field, what was
expected, and how to fix it. Text quoted in a message is cut to 60 characters, with control
characters escaped, and the body is never quoted.

| Code | Meaning |
| ---- | ------- |
| `missing-front-matter` | The file does not start with `+++` or `---`, or the front matter is never closed. |
| `syntax` | The front matter is not valid TOML or YAML, or uses a refused YAML feature. |
| `not-utf8` | The file is not UTF-8 text. |
| `byte-order-mark` | The file starts with a byte-order mark. |
| `too-large` | The file or its front matter is over its limit. |
| `is-link` | A link under `content/`. |
| `unreadable` | A file or folder that cannot be read. |
| `unexpected-file` | Anything under `content/` that is not an `.md` file in `posts/`, `pages/`, or a declared type's folder, the `.toml` file of a declared taxonomy in `taxonomies/`, or an `.md` file directly in `patterns/`; a folder of an undeclared type suggests the nearest declared one. |
| `unknown-setting` | A field that items do not have, or a custom field its kind does not declare, which suggests the nearest declared one. |
| `field-of-other-kind` | `sticky` on a page, or `parent` on a post. |
| `missing-setting` | A required field or required custom field is missing, or a published post, or item of a dated type, has no `date`. |
| `wrong-type` | A value of the wrong type, such as a quoted date, `sticky = "yes"`, or a string for an `integer` field. |
| `invalid-value` | A value its rules refuse, such as a custom field's value outside its `min` and `max` or a list naming a value twice. |
| `credential-in-address` | The featured image's address, or that of a link or image in the body, holds a user name or password. |
| `duplicate-slug` | Two posts, two items of one dated type, or two pages or items of one hierarchical type with the same parent, share a slug. |
| `duplicate-path` | Two paths differ only in capitals or composed form. |
| `unknown-author` | The author is not an admin in the policy. |
| `unknown-parent` | The parent is not an item of the same kind: a page for a page. |
| `page-cycle` | The page is its own ancestor. |
| `page-too-deep` | The page is more than 10 levels deep. |
| `unknown-term` | A term reference, or `site.default_category`, names no term of a taxonomy whose terms must be defined. |
| `ambiguous-term` | A one-slug reference is the last slug of several terms; write the whole path. |
| `missing-parent` | A term file defines a term below a path it does not define. |
| `duplicate-term` | A term file defines a path twice, or an item lists one term twice. |
| `wrong-kind` | A taxonomy's field on a kind it does not classify, a path of more than one slug in a flat taxonomy, or a reference to an item of a kind its field does not take. |
| `unknown-reference` | A reference field names no item of the site. |
| `unknown-library` | A medium is said to be in a [library](media.md#media-with-a-service) that `site.toml` does not name. |
| `address-collision` | Two items, or an item and a term's archive, a type's listing, or the search page, have one address, compared without capitals or how accents are stored; reported at each item. |
| `reserved-address` | An item's address has the shape of a date archive or a numbered page, or lies under the author base, a taxonomy's base, or the search page, whether or not there is something; or is that of a feed of the posts or of a type's listing; or is below `/media/`, where the site's media is. |
| `no-address` | A post that is not a draft has no category while the site has no default category, so a structure with `{category}` gives it no address. |
| `missing-alt` | A picture has neither a text nor says that it needs none ([Pictures need a text](#pictures-need-a-text)). |
| `unknown-media` | A file in `media/` that an item names does not exist, has other capitals, or is one that visitors cannot get, such as a link; also the site's [icon](discovery.md#the-icon). The nearest name is suggested. |
| `wrong-media` | A medium of a sort that its place does not take, such as a sound as the featured image, or an [icon](discovery.md#the-icon) that is no square PNG of at least 512 pixels. |
| `unknown-link` | A link in the body to a content file that does not exist, or whose name has other capitals. |
| `bad-link` | A link or image in the body whose address is not one of [those that may be written](#links-and-images). |
| `insecure-address` | An image, or something else the page loads by itself, from an `http://` address. |
| `html-not-permitted` | An element, an attribute, or a style that [content may not hold](#html), or a tag that is not finished. |
| `too-complex` | A body over one of the [limits](#limits) on elements inside each other, attributes on one tag, unclosed formatting, or `&` in one run of text, which would take too long to render. |
