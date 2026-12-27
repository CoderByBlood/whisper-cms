# Sitemap, crawlers, and icon

What search engines and browsers ask a site for, WhisperCMS writes by itself: the sitemap, `robots.txt`, each page's canonical address, and the site's
icon. This guide is for [owners](#for-owners), for authors of [themes](#for-authors-of-themes), and for authors of [plugins](#for-authors-of-plugins).

## For owners

A new site needs no settings for any of this. Look at it on your own computer: run `whisper serve`, and open `/sitemap.xml` and `/robots.txt`
below the address that it prints.

### The sitemap

`/sitemap.xml` lists the address of everything that visitors can read, so that search engines find it: the front page, each post, page, and item of your own
[types](configuration.md#custom-content-types), the listings, and the archives of categories, tags, and authors that have something in them. A site with
more than 2,000 addresses gets several files, and `/sitemap.xml` lists these.

Drafts, private items, and items with a date in the future are not in it, and nothing tells of them. An item with a date is there
within a minute after its moment.

WhisperCMS writes the sitemap once after something changed: content, settings, or extensions. It is kept with the
[content index](usage.md#whisper-rebuild-index---format-humanjson), and is not made again for each request. Until the first one is written, crawlers are told to
come again in ten seconds.

To leave parts out, or to turn it off, use the [settings](configuration.md#sitemap):

<!-- owner: sitemap -->
```toml
[sitemap]
without_types = ["pages"]
without_taxonomies = ["tags"]
authors = false
```

There is no setting for a single item. A plugin can keep one out, such as [the one below](#a-whole-plugin).

Give the address of the sitemap to the search engines whose tools you use. The others find it in `robots.txt`.

### Sites that nobody should find

One [environment](configuration.md#search-engines) of a site is for the public: `production`, or the only one there is. Every other one asks search engines
not to list it. Name another one if yours has another name, or turn search engines away from all of the site, such as while you build it:

<!-- owner: discovery -->
```toml
[discovery]
public_environment = "live"
search_engines = false
```

At its start, `whisper serve` says whether search engines may list the site. If not, every answer has the header `X-Robots-Tag: noindex, nofollow`,
there is no sitemap, and pages say it as well. `robots.txt` still lets crawlers read, as they would not learn of it otherwise.

**This protects nothing.** It is a request, and honest crawlers follow it. Anybody who knows the address can read the site. Keep what is secret
off the server, or put the server where only you can reach it.

### Crawlers

`robots.txt` says what crawlers may read, and names the sitemap. These [settings](configuration.md#crawlers) add rules for all crawlers and for single ones:

<!-- owner: robots -->
```toml
[robots]
disallow = ["/internal/"]

[robots.crawlers.GPTBot]
disallow = ["/"]
```

This is a request too. A page that crawlers may not read can still be listed, as others may link to it. Keep the page readable and let a plugin
say `noindex`, if search engines should not list it.

### The icon

The icon is in the tabs of browsers, in bookmarks, and on the home screens of telephones.

1. Make a square picture of at least 512 by 512 pixels, and save it as a PNG file.
2. Put it into the folder `media` of your site, such as `media/icon.png`.
3. Name it in `site.toml`, below `[site]`:

   <!-- owner: icon -->
   ```toml
   icon = "icon.png"
   ```

4. Run `whisper validate`, which says so if something is wrong with the picture. Commit both files.

Browsers make it smaller themselves. If a [library](media.md) makes variants of your pictures, they get the sizes that they need. If the icon does
not appear, your theme does not have [the line for it](#for-authors-of-themes).

### Look at all of it

| To see | Do |
| ------ | -- |
| what is wrong | `whisper validate` |
| what is at an address | `whisper address resolve /sitemap.xml` |
| whether search engines may list the site | the start of `whisper serve` |
| what a page tells them | the source of the page in the browser, between `<head>` and `</head>` |
| what a plugin or theme did to the sitemap | the log of `whisper serve --log info`: `an extension decided about the sitemap`, with how many addresses it left out and added |

### If you know WordPress

| In WordPress | Here |
| ------------ | ---- |
| `/wp-sitemap.xml` | `/sitemap.xml`; the old address and those of its files lead to it |
| Discourage search engines from indexing this site | `search_engines = false`, and by itself wherever the site is not public |
| Site Icon | `site.icon` |
| a file `robots.txt`, or the filter `robots_txt` | `[robots]`, and [`[discovery]`](extensions.md#tell-crawlers-what-not-to-read) of a plugin |
| the filters `wp_sitemaps_…` | a function [`sitemap`](#filter-the-sitemap) of a plugin or a theme |
| the filter `wp_robots` | a proposal of a plugin |
| `rel="shortlink"`, the generator | nothing: there are no short addresses, and the version is nobody's business |

## For authors of themes

One line in the `<head>` of each page writes everything of this guide that belongs there:

<!-- theme: line -->
```html
{{ discovery.head }}
```

It is there in the theme that `whisper extension new` writes. It writes the canonical address, what search engines may do with the page, and the icon,
each only if there is something to say. Each value is there by itself too, for a theme that writes its own:

| Value | What it is |
| ----- | ---------- |
| `discovery.head` | the lines, as HTML |
| `discovery.canonical` | the complete address of the page, without a query; items, listings, archives, and their further pages have one |
| `discovery.robots` | what search engines may do, such as `max-image-preview:large` or `noindex` |
| `discovery.icon` | the icon, if the site has one: its `address`, its `type` and `width` if they are known, `touch` for home screens, and `sizes`, each with an `address` and perhaps a `width` |

- `<title>` stays the work of your theme. Do not write a canonical address or an icon beside the line.
- A page at an address of your theme's own has no canonical address. Give your template one if it needs it.
- An older WhisperCMS does not know `discovery`, and writes nothing there. Say `host_interface = "^0.3.15"` if your theme needs it.
- A [test](themes.md) can say `kept_out = true` to show what a page says when the site keeps search engines out.

A theme can filter the sitemap, as a plugin can. **Use it for pages of the theme itself**, such as an address that the theme answers. What
search engines find of the content is for a plugin to decide: with another theme, everything that yours decided would be gone. This
theme has a shop at `/shop/`, which the sitemap would not have by itself:

<!-- shop: rust src/lib.rs -->
```rust
//! A theme with a shop, which search engines should find.

use whispercms::Host;
use whispercms::sitemap::Addition;
use whispercms::theme::{Answer, Request, Site};

fn page(request: &Request, _: &impl Site) -> Answer {
    Answer::page("page").with("title", &request.path)
}

fn own_pages(_: &impl Host) -> Vec<Addition> {
    vec![Addition::at("/shop/")]
}

whispercms::theme! {
    fallback: page,
    address("/shop/"): page,
    sitemap_additions: own_pages,
}
```

<!-- shop: assemblyscript assembly/index.ts -->
```ts
// A theme with a shop, which search engines should find.

import { Answer, Request } from "@whispercms/sdk";
import { Addition } from "@whispercms/sdk/sitemap";

export function fallback(request: Request): Answer {
  return Answer.page("page").with("title", request.path);
}

export function shop(request: Request): Answer {
  return fallback(request);
}

export function sitemapAdditions(): Addition[] {
  return [new Addition("/shop/")];
}
```

A new theme also shows lists, for which it reads content. This one does not, so its settings no longer name `read-content`. In `Cargo.toml`:

<!-- shop: rust Cargo.toml -->
```toml
[package.metadata.whispercms]
optional = []
```

In AssemblyScript, `package.json` names the address as well:

<!-- shop: assemblyscript package.json -->
```json
{
  "whispercms": {
    "optional": [],
    "routes": { "/shop/": "shop" }
  }
}
```

A test asks for what it decides:

<!-- shop: both tests/shop.toml -->
```toml
format = 1
site = "site"

[[test]]
name = "adds the shop to the sitemap"
moment = 2026-12-21T09:00:00Z

[[test.step]]
sitemap = true
expect.adds = ["/shop/"]
expect.leaves_out = []
```

## For authors of plugins

### Filter the sitemap

A plugin with a function `sitemap` is asked about each entry before the sitemap is written: `true` keeps it, `false` leaves it out. An entry has:

| Value | What it is |
| ----- | ---------- |
| `kind` | what is there: the front page, an item, a listing, the archive of a term or of an author, or what an extension added |
| `address` | the address, from the `/` after the host |
| `changed` | when it was changed last, if that is known |
| `items` | how many items a listing or an archive has |

`site.entry_item(entry)`, in AssemblyScript `site.entryItem(entry)`, gives the item, and `entry_text`, `entryText`, the item with its text; any other
[published content](extensions.md#published-content) can be looked up as well. Ask only when you need it, as each item is read from the index.

A function `sitemap_additions`, in AssemblyScript `sitemapAdditions`, gives addresses to add. An address counts only if visitors find
something there that the sitemap does not have by itself: a page of the theme, an [endpoint](extensions.md#endpoints) that answers `GET`, or an archive of a
date. The log says what was not added and why.

- An extension is asked when the sitemap is written, and not when a crawler reads it. Whoever answers differently each time is heard only after the next change.
- What visitors do not see is never asked about. What the owner left out stays out, and the front page stays in.
- Several plugins are asked in the [order of the site](configuration.md), each only about what is left, and the theme last.
- If a function fails or needs too long, the sitemap is written without anything that this extension decided, also earlier. The log says so, and it is asked
  again after the next change. A call has the limits of [an invocation](extensions.md#what-an-invocation-may-take), and gets 20 entries or fewer.
- The build requests the capability `guide-crawlers` for these functions, and `read-content` for lookups. The owner grants both.

### Keep a page out of search results

Two things belong together, as leaving an address out of the sitemap does not stop search engines that find a link to it: leave the item out, and
propose the words `noindex` for its page. Do not tell crawlers in `robots.txt` to stay away, as they would not read the words then.

The page says it only with a theme: the built-in pages take nothing from plugins.

### A whole plugin

This plugin describes pages for search engines, gives social networks a title, a text, and a picture, and keeps out of search results what the author marks as
`unlisted`. It leaves empty posts and tags with a single post out of the sitemap. Begin with a [new project](extensions.md#start-a-project) `acme/seo`, delete the files in
`tests/`, and replace this file:

<!-- discovery: rust src/lib.rs -->
```rust
//! Describes pages for search engines and previews, and keeps out of the sitemap what nobody should find.

use whispercms::site::{FieldValue, Item};
use whispercms::sitemap::{Entry, Kind};
use whispercms::{ContentResolved, Host, Insert, Meta, setting};

setting! {
    /// The address of the site, such as `https://example.com`, for previews, which need whole addresses.
    pub Origin = "origin": address
}

/// Whether the author marked the item as one that search engines leave out.
fn unlisted(item: &Item) -> bool {
    item.fields.get("unlisted") == Some(&FieldValue::Bool(true))
}

/// The excerpt, or else the first 150 characters of the text.
fn description(item: &Item) -> Option<String> {
    let text = item.excerpt.as_ref().or(item.text.as_ref())?;
    Some(text.chars().take(150).collect())
}

fn describe(_: &ContentResolved, host: &impl Host) {
    let Ok(Some(item)) = host.site().shown_text() else {
        return;
    };
    let mut all = vec![Meta::property("og:title", &item.title)];
    if let Some(description) = description(&item) {
        all.push(Meta::name("description", &description));
        all.push(Meta::property("og:description", &description));
    }
    if let Ok(Some(origin)) = host.setting(&Origin) {
        let whole = |address: &String| format!("{origin}{address}");
        if let Some(address) = &item.address {
            all.push(Meta::property("og:url", &whole(address)));
        }
        if let Some(image) = &item.image {
            all.push(Meta::property("og:image", &whole(image)));
        }
    }
    if unlisted(&item) {
        all.push(Meta::name("robots", "noindex"));
    }
    for meta in all {
        // A refusal is in the log of a site that tries the plugin out.
        let _ = host.propose(Insert::head_end(meta));
    }
}

fn keep(entry: &Entry, host: &impl Host) -> bool {
    match &entry.kind {
        // An archive of a single post says nothing that the post does not.
        Kind::Term(taxonomy) if taxonomy == "tags" => entry.items != Some(1),
        Kind::Item(kind) => {
            // Only posts are left out when they are empty, so that nothing else is read with its text.
            let post = kind == "post";
            let site = host.site();
            let found = if post {
                site.entry_text(entry)
            } else {
                site.entry_item(entry)
            };
            let Ok(Some(item)) = found else {
                return true;
            };
            let empty = post && item.text.as_deref().is_none_or(str::is_empty);
            !unlisted(&item) && !empty
        }
        _ => true,
    }
}

whispercms::plugin! {
    content_resolved: describe,
    sitemap: keep,
    settings: [Origin],
}
```

In AssemblyScript, `package.json` gets a setting, and the code is in `assembly/index.ts`:

<!-- discovery: assemblyscript package.json -->
```json
{
  "whispercms": {
    "settings": {
      "origin": {
        "type": "address",
        "description": "The address of the site, such as `https://example.com`, for previews, which need whole addresses."
      }
    }
  }
}
```

<!-- discovery: assemblyscript assembly/index.ts -->
```ts
// Describes pages for search engines and previews, and keeps out of the sitemap what nobody should find.

import { ContentResolved, Item, Place, propose, site } from "@whispercms/sdk";
import { Entry } from "@whispercms/sdk/sitemap";
import { Settings } from "./settings";

// Whether the author marked the item as one that search engines leave out.
function unlisted(item: Item): bool {
  const fields = item.fields;
  const index = fields.names.indexOf("unlisted");
  return index >= 0 && fields.values[index].boolean();
}

// The excerpt, or else the first 150 characters of the text.
function description(item: Item): string | null {
  const excerpt = item.excerpt;
  const text = excerpt == null ? item.text : excerpt;
  if (text == null) return null;
  const points = text.codePointAt(149) > 0xffff ? 151 : 150;
  return text.substring(0, points);
}

// Proposes `property` with the whole address of `path`, if the site and the item have both.
function whole(origin: string | null, property: string, path: string | null): void {
  if (origin == null || path == null) return;
  propose.property(Place.HeadEnd, property, origin + path);
}

export function contentResolved(_: ContentResolved): void {
  const item = site.shownText();
  if (item == null) return;
  propose.property(Place.HeadEnd, "og:title", item.title);
  const about = description(item);
  if (about != null) {
    propose.meta(Place.HeadEnd, "description", about);
    propose.property(Place.HeadEnd, "og:description", about);
  }
  const settings = Settings.read();
  if (settings != null) {
    whole(settings.origin, "og:url", item.address);
    whole(settings.origin, "og:image", item.image);
  }
  if (unlisted(item)) propose.meta(Place.HeadEnd, "robots", "noindex");
}

export function sitemap(entry: Entry): bool {
  // An archive of a single post says nothing that the post does not.
  if (entry.kind == "term" && entry.type == "tags") return entry.items != 1;
  if (entry.kind != "item") return true;
  // Only posts are left out when they are empty, so that nothing else is read with its text.
  const post = entry.type == "post";
  const item = post ? site.entryText(entry) : site.entryItem(entry);
  if (item == null) return true;
  const text = item.text;
  const empty = post && (text == null || text.length == 0);
  return !unlisted(item) && !empty;
}
```

Test it with a small site of its own, in the folder `tests/site`. Its `site.toml` has the field with which authors mark an item, and so must every site
that uses it:

<!-- discovery: both tests/site/site.toml -->
```toml
schema = 1

[site]
title = "Harbour"
base_address = "https://example.com/"

[environments]
production = "main"

[fields.posts.unlisted]
type = "boolean"

[fields.pages.unlisted]
type = "boolean"
```

A post in `tests/site/content/posts/boats.md`:

<!-- discovery: both tests/site/content/posts/boats.md -->
```markdown
+++
title = "Boats"
author = "ana"
status = "published"
date = 2026-12-01T00:00:00Z
tags = ["sea"]
+++
All about *boats*.
```

And a page that nobody should find, in `tests/site/content/pages/thanks.md`:

<!-- discovery: both tests/site/content/pages/thanks.md -->
```markdown
+++
title = "Thanks"
author = "ana"
status = "published"

[fields]
unlisted = true
+++
Thank you.
```

The test, in `tests/seo.toml`:

<!-- discovery: both tests/seo.toml -->
```toml
format = 1
site = "site"

[settings]
origin = "https://example.com"

[[test]]
name = "describes a post"
moment = 2026-12-21T09:00:00Z

[[test.step]]
send = "content.resolved"
shows = "/2026/12/01/boats/"
expect.proposals = [
  { insert = "head-end", meta = { property = "og:title", content = "Boats" } },
  { insert = "head-end", meta = { name = "description", content = "All about boats." } },
  { insert = "head-end", meta = { property = "og:description", content = "All about boats." } },
  { insert = "head-end", meta = { property = "og:url", content = "https://example.com/2026/12/01/boats/" } },
]

[[test]]
name = "leaves out what nobody should find"
moment = 2026-12-21T09:00:00Z

[[test.step]]
sitemap = true
expect.leaves_out = ["/tag/sea/", "/thanks/"]
```

`whisper extension test` says in plain words what differs. A step `robots = true` tests what an extension
[declares for crawlers](extensions.md#tell-crawlers-what-not-to-read).
