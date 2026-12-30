# Themes

A **theme** decides how a site looks. It is an [extension](extensions.md): a signed package with a WebAssembly
module, [templates](templates.md), and assets, such as style sheets. The module's **handlers** choose, for each kind
of page, which template shows it and which values the template gets. WhisperCMS finds the content, runs the handler
in a sandbox, renders the template, and sends the page.

Exactly one theme shows a site, the **active** theme, which `site.toml` names. Without one, or when it fails, visitors
get the site's content on WhisperCMS's [built-in pages](#the-built-in-pages).

A new site has the [default theme](default-theme.md), which is also what you start from when you write one.

- To use another theme: [Choose a theme](#choose-a-theme).
- To change some parts of one, without code: [Child themes](child-themes.md).
- To write one: [Write a theme](#write-a-theme), in Rust or in AssemblyScript.

## Choose a theme

1. Install the theme's package in the working copy of the site, as [Use an extension](extensions.md#use-an-extension)
   describes. `whisper extension install` lists the theme's routes, what it requests, and the lines that grant that.
2. Name it in `site.toml`:

   ```toml
   [site]
   theme = "acme/plain"
   ```

3. Run `whisper validate`. It reports a theme that is not installed, is refused, or has addresses that the site
   needs itself ([Problems](#problems)).
4. Commit the changes with your signature, and start the server with that commit. Its line `theme` names the theme. A server that runs already
   takes the theme up [by itself](live-content.md#what-comes-into-force-by-itself), once it can show every kind of page.

Other themes may be installed. They are checked, and never run. To go back to the built-in pages, delete the setting.
A theme that fails to make a kind of page that the present one makes does not come into force, and the log says which.

## Write a theme

You need `whisper`, and for Rust the target `wasm32-unknown-unknown`, or for AssemblyScript Node.js, as for a
[plugin](extensions.md#start-a-project).

### Start

```sh
whisper extension new plain --id acme/plain --kind theme --language rust
cd plain
whisper extension build
whisper extension test
```

With `--language assemblyscript`, run `npm install` before you build. The new project is a whole theme:

| Files | What they are |
| ----- | ------------- |
| `src/lib.rs`, or `assembly/index.ts` | One handler for every kind of page, which leaves the choice of the template to WhisperCMS. |
| `templates/` | The pages, each named after what it shows. `layout.html` is what is around each of them, and `parts/words.html` has every word of the theme's own. |
| `assets/` | The style sheet, and the script of the [light and dark modes](#light-and-dark-modes). |
| `tests/pages.toml` | A test that asks for every kind of page. |
| `tests/front-page.toml`, `tests/front-page/` | A test of a site with a page as its front page, and that site. |
| `tests/menus.toml`, `tests/menus/` | A test of a site with a menu in each location, and that site. |
| `tests/widgets.toml`, `tests/widgets/` | A test of a site with a widget of each kind, and that site. |
| `tests/site/` | The small site that the tests show. |

Change the templates and the style sheet for another look. For that alone you need no line of Rust or AssemblyScript, and to change only a few of them,
a [child theme](child-themes.md) is less to keep up with. If others may make children of your theme, read [what they build on](child-themes.md#for-authors-of-themes-that-others-change).
If your templates have attributes of HTMX or a similar framework, read [which of them can show values](templates.md#htmx).

A project from an earlier version of `whisper` goes on as it is: it names each template in its code. To have WhisperCMS choose instead, add
`templates = { hierarchy = true }` to its settings, answer with `hierarchy()`, and name the templates as [the table](#which-template-shows-a-page) does.

### See it on your site

Seal and sign the package, install it in a site, and choose it there:

```sh
whisper extension seal package
ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256
whisper extension install package --site path/to/site
```

After a change, build, seal, sign, and install again with `--replace`, and commit. A server that runs takes it up by itself.
`whisper extension test` is quicker while you work: it needs no key, no server, and no commit.

### Handlers

A handler gets the request, and gives an **answer**. This theme shows posts with others of the same author, has
addresses of its own, `/topics/<name>/`, and shows everything else with one template. In the new project, put it in the
place of the starter's handler, and delete the starter's tests: `tests/pages.toml`, `tests/front-page.toml`, `tests/menus.toml`,
`tests/widgets.toml`, and, in Rust, `tests/pages.rs`.

In Rust, `src/lib.rs`:

<!-- example: rust src/lib.rs -->
```rust
//! Posts with others of their author, and a page for each topic.

use whispercms::theme::{Answer, Items, Request, Site};

/// A post, and at most five of its author's.
fn post(_: &Request, site: &impl Site) -> Answer {
    let answer = Answer::page("single").value("item", "found.item");
    let author = site.found().item().map(|item| item.author);
    let latest = Items::of("post").author(&author.unwrap_or_default());
    match site.items(&latest.per_page(5)) {
        Ok(_) => answer.value("others", "lookup.1.items"),
        // The site does not grant `read-content`.
        Err(_) => answer,
    }
}

/// `/topics/<name>/`: the posts of the category `<name>`.
fn topic(request: &Request, site: &impl Site) -> Answer {
    let name = request.segment("name").unwrap_or_default();
    match site.items(&Items::of("post").term("categories", name)) {
        Ok(list) if list.total > 0 => Answer::page("topic")
            .with("heading", name)
            .with("total", list.total)
            .value("posts", "lookup.1.items")
            .header("cache-control", "max-age=300"),
        _ => Answer::page("404")
            .status(404)
            .with("heading", "No such topic"),
    }
}

/// Everything else.
fn any(_: &Request, _: &impl Site) -> Answer {
    Answer::page("any").value("found", "found")
}

whispercms::theme! {
    fallback: any,
    post: post,
    address("/topics/{name}/"): topic,
}
```

In AssemblyScript, `assembly/index.ts`:

<!-- example: assemblyscript assembly/index.ts -->
```ts
// Posts with others of their author, and a page for each topic.

import { Answer, Items, Request, site } from "@whispercms/sdk";

/** A post, and at most five of its author's. */
export function post(request: Request): Answer {
  const answer = Answer.page("single").value("item", "found.item");
  const item = site.found().item;
  const latest = Items.of("post").author(item != null ? item.author : "");
  // Without the capability `read-content`, there is no list.
  if (site.items(latest.perPage(5)) == null) return answer;
  return answer.value("others", "lookup.1.items");
}

/** `/topics/<name>/`: the posts of the category `<name>`. */
export function topic(request: Request): Answer {
  const segment = request.segment("name");
  const name = segment != null ? segment : "";
  const list = site.items(Items.of("post").term("categories", name));
  if (list == null || list.total == 0) {
    return Answer.page("404").status(404).with("heading", "No such topic");
  }
  return Answer.page("topic")
    .with("heading", name)
    .with("total", list.total)
    .value("posts", "lookup.1.items")
    .header("cache-control", "max-age=300");
}

/** Everything else. */
export function fallback(request: Request): Answer {
  return Answer.page("any").value("found", "found");
}
```

There, a function's name says what it answers, and `package.json` binds the others. Both themes also run where a site
does not grant them `read-content`, because their settings name it in `optional`. In `package.json`:

<!-- example: assemblyscript package.json -->
```json
{
  "whispercms": {
    "kind": "theme",
    "routes": { "/topics/{name}/": "topic" },
    "optional": ["read-content"]
  }
}
```

In `Cargo.toml`:

<!-- example: rust Cargo.toml -->
```toml
[package.metadata.whispercms]
optional = ["read-content"]
```

The templates are the same in both languages. `templates/any.html`:

<!-- example: both templates/any.html -->
```html
{% extends "layout" %}

{% block title %}{{ found.item.title|default(site.title) }}{% endblock %}

{% block main %}
{%- if found.item %}
<h1>{{ found.item.title }}</h1>
{{ found.item.body }}
{%- elif found.kind == "not-found" %}
<h1>Not found</h1>
{%- else %}
<h1>{{ found.term.name|default(site.title) }}</h1>
{%- for item in found.items %}
<p><a href="{{ item.address }}">{{ item.title }}</a></p>
{%- endfor %}
{%- endif %}
{% endblock %}
```

`templates/topic.html`:

<!-- example: both templates/topic.html -->
```html
{% extends "layout" %}

{% block main %}
<h1>{{ heading }}: {{ total }}</h1>
{%- for post in posts %}
<p><a href="{{ post.address }}">{{ post.title }}</a></p>
{%- endfor %}
{% endblock %}
```

### Test it

`tests/topics.toml` asks for addresses of the site beside it, as a visitor would, and says what each must give:

<!-- example: both tests/topics.toml -->
```toml
format = 1
site = "site"

[[test]]
name = "a topic has its posts"
moment = 2026-12-21T09:00:00Z

[[test.step]]
get = "/topics/boats/"
[test.step.expect]
outcome = "completed"
route = "/topics/{name}/"
status = 200
template = "topic"
headers = { cache-control = "max-age=300" }
context = { heading = "boats", total = 3 }
page = ["<h1>boats: 3</h1>", ">First</a>"]
page-without = ["Third"]

[[test.step]]
get = "/topics/cars/"
expect = { status = 404, page = ["No such topic"] }

[[test]]
name = "a post is shown without the right to look up others"
moment = 2026-12-21T09:00:00Z
grants = ["log"]

[[test.step]]
get = "/2026/12/17/first/"
expect = { route = "post", context = { "item.title" = "First" }, denied = { read-content = 1 } }
```

```sh
whisper extension build
whisper extension test
```

The harness answers as a server does, with the same checks, limits, and capabilities. Only the package is run: a
`theme` in the `site.toml` of the test's site is ignored. The second test runs the theme as on a site that does not grant
it `read-content`.

These keys come beside those of [plugins' tests](extensions.md#test):

| Key | Type | Meaning |
| --- | ---- | ------- |
| `site` | text | The folder of a site, relative to the test file: `site.toml`, `content/`, and `media/`. Required. |
| `[[test]]` `moment` | date and time | The moment of every request of the test. Required. |
| `[[test.step]]` `get` | text | The address to ask for, with its query. A theme has `get`, and a plugin `send`. |
| `headers` | table of texts | The headers of the request. |
| `proposals` | array of tables | What plugins propose for the answer, in the order of the plugins: each a [proposal](extensions.md#proposals), with `from`, the plugin's name. |
| `expect.route` | text | What the route answers, without its method: `post`, `item:recipes`, `/topics/{name}/`, `fallback`. |
| `expect.status` | integer | The status of the answer. |
| `expect.template` | text | The template that was rendered. |
| `expect.theme` | text | The theme that the template is from, as `publisher/name`: the one that is tested, or its parent. |
| `expect.tried` | array of texts | The names of templates that were tried, in order; the last one is the template that was rendered. See [which template shows a page](#which-template-shows-a-page). |
| `expect.headers` | table of texts | Headers of the answer; two of one name are joined with `, `. |
| `expect.context` | table | Values that the template got, by their paths, such as `"item.title"`: texts, numbers, and booleans. |
| `expect.page` | array of texts | Texts that the page has. |
| `expect.page-without` | array of texts | Texts that it does not have. |
| `expect.redirect` | text | The address that visitors are sent to. |
| `expect.built_in` | boolean | Whether the answer is the built-in feed, as the theme has no route for it. |
| `expect.entries` | array of texts | The addresses of the pages of the entries of a feed, in order, such as `["/2026/12/17/first/"]`. |
| `expect.decisions` | array of texts | What becomes of each proposal, in order: `applied`, `discarded`, `conflict`, `no-place`, `not-here`, `too-large`, or `no-theme`. |

The step's page, status, and headers are those that a visitor gets, with the proposals that the theme accepts. A proposal
that WhisperCMS would refuse to the plugin is a mistake of the test file. A script's address counts as granted there.

Besides the outcomes of plugins, `expect.outcome` may be `bad-answer`, for an [answer](#answers) that cannot be used, and
`not-called`, for an address that WhisperCMS answers without the theme, such as a redirect of the site. When a theme
fails, the step has no page: a test never passes on a built-in page. A feed that the theme has no route for is the built-in
one, with the outcome `not-called`. A feed that breaks a rule is a `bad-answer`, and `expect.fault` can have the rule, the
line, and the column.

In Rust, `whispercms-test` has the same: `Plugin::build(…).test(…).site(…).moment(…).send(Step::get(…))`, with
`Expect::route`, `status`, `template`, `tried`, `header`, `context`, `page`, `page_without`, `redirect`, `built_in`, `entry`, and `decision`, and
`Step::proposal`.

### Add a search

Every site has a [search](configuration.md#search) unless its owner turned it off, and WhisperCMS finds the results. A theme gives
it a box and a page. A new theme has both; to add them to another, take these three steps.

1. **The box.** `site.search` is the address of the search page, and is missing if the site has none. Put this where the box
   should be, best in the layout. It works without a script, and the name `q` is what the search page reads:

```html
{%- if site.search %}
<form role="search" action="{{ site.search }}">
<label for="search">Search</label>
<input type="search" id="search" name="q" value="{{ list.search }}" maxlength="200">
<button type="submit">Find</button>
</form>
{%- endif %}
```

   `list.search` is what was typed, so that the box still has it on the page of results. It is empty where `list` is not
   what a search found.

2. **The page.** `templates/search.html` shows what was found:

<!-- example: both templates/search.html -->
```html
{% extends "layout" %}

{% block main %}
<h1>Search</h1>
{%- if list.search %}
<p role="status">{{ list.total }} found for “{{ list.search }}”</p>
{%- endif %}
{%- for item in list.items %}
<p><a href="{{ item.address }}">{{ item.title }}</a></p>
{%- endfor %}
{% endblock %}
```

3. **The answer.** In a theme that leaves the choice to WhisperCMS, as a new one does, the name of the file is enough. In
   another, a handler for the route `search` names it: `Answer::page("search").value("list", "found")` in Rust, with
   `search: search,` in `theme!`; in AssemblyScript, `Answer.page("search").value("list", "found")` in an exported function
   `search`.

Without the route, `fallback` gets the searches, with `found.kind` `search`. A test asks for the page as for any other:
`get = "/search/?q=boats"`. The words are a stranger's text: templates escape them, so never give them to a script. To show items
by words elsewhere, such as posts like this one, see [lookups](#lookups).

## Routes

A **route** says which addresses a handler answers. The build writes them into the [manifest](extensions.md#the-manifest),
as `GET` and one of these:

| Route | What it answers | Rust: `theme!` | AssemblyScript |
| ----- | --------------- | -------------- | -------------- |
| `home` | the listing of posts, each page of it | `home` | `home` |
| `post` | a post | `post` | `post` |
| `page` | a page | `page` | `page` |
| `item:recipes` | an item of the declared type `recipes` | `item("recipes")` | `routes` |
| `listing:recipes` | the listing of that type | `listing("recipes")` | `routes` |
| `archive:categories` | the archive of a term of a taxonomy: `categories`, `tags`, or a declared one | `archive("categories")` | `routes` |
| `author-archive` | the archive of an author | `author_archive` | `authorArchive` |
| `date-archive` | the archive of a year, a month, or a day | `date_archive` | `dateArchive` |
| `search` | the page of a [search](configuration.md#search), each page of it | `search` | `search` |
| `not-found` | an address with nothing that visitors see | `not_found` | `notFound` |
| `/topics/{name}/` | addresses of the theme's own | `address("/topics/{name}/")` | `routes` |
| `feed`, `feed:rss`, `feed:rss /podcast/` | [feeds](#make-a-feed) | `feed`, `feed("rss")`, `feed("rss", "/podcast/")` | `feed`, `routes` |
| `fallback` | every page that no other route answers | `fallback` | `fallback` |

- Every theme has the route `fallback`. A page kind that a site has and the theme does not know goes there, but no feed.
- `routes` are those that `package.json` binds to a function, as in the example above.
- WhisperCMS finds out what is at an address, as `whisper address resolve` shows. A theme cannot change it: it cannot make a
  draft visible or put another page in the place of a post.
- A handler for `GET` also answers `HEAD`. Other methods are refused (405) before a handler runs.
- Redirects, `media/`, the theme's assets, and `/_whisper/health` are answered without the theme. So are the files for
  [crawlers](discovery.md): the sitemap with its parts if the site has one, and, for a site at the top of its host, `/robots.txt` and, if it has an icon, `/favicon.ico`.
- `start` may also be registered, as for a plugin. It runs once when a server starts. Nothing stays in the module's memory
  from it, or from one request to the next.

An **address of the theme's own** has at most 8 segments, and each is either fixed text or a name in braces, which any
one segment matches. No two may match the same address, and none may be below `/_whisper/` or `/assets/`. Content comes
first: `whisper validate` reports an address that content, a listing, an archive, a redirect, or media of the site
could have (`route-taken`), and visitors would see that instead. Like the site's own addresses, they end in `/`, and an
address without it is redirected.

## What a handler gets

### The request

| Rust | AssemblyScript | What it is |
| ---- | -------------- | ---------- |
| `route` | `route` | the route, without its method |
| `method` | `method` | `GET`, also for `HEAD` |
| `path` | `path` | the path, as the visitor asked for it |
| `query`, `query("q")` | `queries`, `query("q")` | the values of the query, decoded; and the first of one name |
| `status` | `status` | the status that a plugin proposes for the page and the theme accepts, such as 410; none, or 0, without one |
| `segments`, `segment("name")` | `segments`, `segment("name")` | what the named segments of the address matched |
| `menus` | the same | what each menu location that the theme declares has, by its name: `assigned`, whether the site chose a menu for it, and `entries`, how many entries are at the top. Empty in a feed |
| `headers` | `headers` | the [headers that events show](extensions.md#the-data-of-an-event), and no other |
| `cut` | `cut` | which values were too long and are cut |
| `moment` | `moment` | the moment of the request, in RFC 3339 |
| `site` | `site` | the site |
| `found` | `found` | the kind of what was found |

`site` has `title`, `description` if there is one, `address`, `home` (the path of the front page), `time_zone`
(`timeZone` in AssemblyScript), `language` if the site names one, such as `en`, `search` (the address of the search page) if it has one, and `feeds` (the addresses of its [feeds](#feeds)) if it has them. A handler never gets the visitor's address, a cookie, or a password. All of an answer is for
`moment`: a post scheduled for later is not there yet, whatever else is asked.

### What was found

`site.found()` gives what is at the address. In a template it is a value of the answer: with `.value("found", "found")`, the
template has `found.item.title`. These are the names in templates and in the paths of `value`. In Rust they are the same, but
`type` is `type_name`; in AssemblyScript they are written `perPage` instead of `per_page`. A value that is not set is not there: a template
shows nothing for it, Rust has `None`, and AssemblyScript `null`.

`found.kind` is `home`, `post`, `page`, `item`, `listing`, `archive`, `author-archive`, `date-archive`, `search`, `feed`, or `not-found`. An item is in
`found.item`:

| Of an item | What it is |
| ---------- | ---------- |
| `kind` | `post`, `page`, or `item` |
| `type` | `post`, `page`, or the name of the declared type |
| `title` | its title |
| `address` | its address on the site, if it has one |
| `slug` | its name in addresses |
| `date` | when it was published, if it is dated |
| `updated` | when it was last updated, if it says so |
| `author` | its author |
| `author_address` (`authorAddress` in AssemblyScript) | the address of its author's posts, if there are any; only on its own page |
| `excerpt` | its excerpt, or the first 55 words of its text |
| `text` | the words of the body as plain text, without markup, up to 64 KiB; only in what a lookup gives [with them](#lookups) |
| `text_cut` | whether there are more words than that |
| `sticky` | whether it stays at the top of listings, if it is dated |
| `image` | the address of its featured image, if it has one |
| `picture` | its featured image with its text and size, a [medium](media.md#media-in-a-theme), if it has one |
| `gallery` | the pictures of its gallery, each a medium; only on its own page, and only if it has any |
| `attachments` | the files to download, each a medium; only on its own page, and only if it has any |
| `media` | the media in its declared fields, such as `media.photo`: a medium, or a list of them for a field with several |
| `parent` | the `title` and `address` of the page above it, if visitors see that |
| `parents` | the `title` and `address` of every page above it, the highest first; only on its own page |
| `terms` | its terms by taxonomy, such as `terms.categories`: each with `name`, `slug`, `path`, and `address` |
| `fields` | the values of its declared fields, such as `fields.servings`; a reference to an item has `title` and `address` |
| `body` | its body, as cleaned HTML; not in listings. A template can give the [components](components.md#show-a-component-in-a-theme) in it a form of the theme's own |
| `identity` | what readers of feeds know it by; only for a feed |
| `summary` | its excerpt as a paragraph of HTML; only for a feed |

The kinds of listings and archives have their values in `found` itself:

| Of a listing | What it is |
| ------------ | ---------- |
| `items` | the items of this page |
| `page` | the number of this page, from 1 |
| `pages` | how many pages there are |
| `total` | how many items there are on all pages |
| `first` | the address of the first page, if this is another one |
| `previous` | the address of the page before, if there is one |
| `next` | the address of the page after, if there is one |
| `last` | the address of the last page, if this is another one |
| `type` | the type of the items, of `home` and `listing` |
| `posts_page` (`postsPage` in AssemblyScript) | the `title`, `address`, and, on the first page, `body` of the [page that shows the posts](configuration.md#the-front-page), if the site has one |
| `term` | the term of an `archive`: `taxonomy`, `name`, `slug`, `path`, `description` if there is one, `address`, and `parents`, the highest first |
| `author` | the author, of an `author-archive` |
| `date` | the `year`, `month`, and `day` of a `date-archive`, as far as it has them |
| `search` | what the visitor typed, of a `search`, if anything: text of a stranger, which templates show as text |
| `feeds` | the addresses of its [feeds](#feeds), `rss` and `atom`, of a front page that shows the latest posts, a `listing`, an `archive`, and an `author-archive`, if there are any |

### Lookups

A handler can ask for more published content, up to 20 times, or 100 times when it [filters the sitemap](discovery.md#for-authors-of-themes). This needs the capability `read-content`, which the build
writes into the manifest when the module uses it, and which a site grants or not.

| Rust | AssemblyScript | What it gives |
| ---- | -------------- | ------------- |
| `site.item("/about/")` | `site.item("/about/")` | the item at an address, with its body |
| `site.items(&Items::of("post"))` | `site.items(Items.of("post"))` | a page of the items of a type, as a listing |
| `.term("categories", "guides/rust")` | the same | only those with a term, or one below it |
| `.author("ana")` | the same | only those of an author |
| `.date("2026-12")` | the same | only those of a year, a month, or a day |
| `.field("servings", Test::AtLeast, 4)` | `.field("servings", ">=", 4)` | only those with such a value; also `Is` `=`, `AtMost` `<=`, and `Contains` `contains`; at most 8 |
| `.ascending("price")`, `.descending("price")` | the same | in the order of a field |
| `.below("/about/")` | the same | only those directly below an item, in the order of their addresses; below `/`, those at the top. For pages, and for types whose items are below each other |
| `.words("boats")` | the same | only those that a [search](configuration.md#search) for these words finds, the best matches first |
| `site.items(&Items::all().words("boats"))` | `site.items(Items.all().words("boats"))` | the same in every type, but for those that the site leaves out of its search |
| `.newest()` | the same | with words: the newest first |
| `.page(2)`, `.per_page(10)` | `.page(2)`, `.perPage(10)` | another page, and its size: the site's own without it |
| `.with_bodies()` | `.withBodies()` | with the bodies |
| `.with_text()`, `site.item_text("/about/")` | `.withText()`, `site.itemText("/about/")` | with the words of the bodies as plain text, without markup, each up to 64 KiB. It needs a WhisperCMS with host interface 0.3.15 or later, which the build cannot see: tell those who install the theme |
| `site.around("/2026/12/17/first/")` | the same | the items published before and after one, as `older` and `newer`; nothing for a page, or where there is no item |
| `site.listings()` | the same | the `name`, `type`, and `address` of the listing of the posts, and of each type that has one |
| `site.menu("primary")` | the same | the entries that a menu location shows on this page, as templates have them in `menus`; nothing if the theme does not declare it |

One lookup uses one of `term`, `author`, `date`, `below`, and fields, all but `below` with words or without; `all` needs words, and has no fields. The site must declare the fields
[`queryable`](configuration.md). What visitors do not see is not found, as if it did not exist.
What the first lookup gave is in the answer's paths as `lookup.1`, such as `lookup.1.items`, that of the second as `lookup.2`, and so
on. When a lookup is not granted, or was one too many, asks for words on a site without a search, or is
for words while too many others are searching, Rust gives a `LookupError`, and AssemblyScript `null` with the
reason in `site.lastError`.

## Answers

| Rust and AssemblyScript | What it does |
| ----------------------- | ------------ |
| `Answer::page("post")`, `Answer.page("post")` | shows the template `post` |
| `Answer::hierarchy()`, `Answer.hierarchy()` | shows the most specific template that fits the page, by its name |
| `Answer::feed("feed.xml")`, `Answer.feed("feed.xml")` | makes a [feed](#make-a-feed) with an XML template |
| `.with("heading", value)` | gives the template a value of the handler's own: text, a number, a boolean, a list, or fields |
| `.value("item", "found.item")` | gives it a value of WhisperCMS, by its path in `found` or `lookup.<n>` |
| `.status(410)` | sets the status: 200 to 203, or 400 to 599; without it, 404 for `not-found`, and 200 otherwise |
| `.header("cache-control", "max-age=300")` | sets a header |
| `Answer::redirect("/about/")`, `Answer.redirect("/about/")` | sends the visitor to an address of the site (302), or for good with `.permanent()` (301) |

**HTML** comes only from templates and from WhisperCMS. A handler can pass a body on, with `value` or as the `body` of an item, and
cannot read or make one; every text that it gives is [escaped](templates.md#escaping). The template also has `site` and, except in a feed, `discovery`,
unless the handler gives a value of that name. `discovery.head` has the lines for search engines and the icon that belong in the `<head>` of
every page: write it in your layout, as [Sitemap, crawlers, and icon](discovery.md#for-authors-of-themes) shows.

A handler that fails, takes too long, or gives an answer that cannot be used fails alone. The visitor gets the
[built-in page](#the-built-in-pages) of what they asked for, whole, or a short error page (500) at an address of the theme's
own. The log says why, with the route, and the failure counts towards [quarantine](extensions.md#quarantine).

### Which template shows a page

With `hierarchy = true` in the [table `[templates]`](extensions.md#the-manifest) and the answer `hierarchy()`, WhisperCMS shows a page with the most specific
template that fits it, by the name of its file. So adding `templates/category-news.html` changes how the category `news` looks, and
nothing else, without a change of code. These are the names, tried from left to right:

| Page | Names |
| ---- | ----- |
| The front page | `front-page`, then those of what it shows: `home` for the latest posts, or those of the page |
| The latest posts | `home`, `index` |
| A post | `single-post-<slug>`, `single-post`, `single`, `singular`, `index` |
| An item of a type | `single-<type>-<slug>`, `single-<type>`, `single`, `singular`, `index` |
| A page | `page-<slug>`, `page`, `singular`, `index` |
| A category | `category-<slug>`, `category`, `archive`, `index` |
| A tag | `tag-<slug>`, `tag`, `archive`, `index` |
| A term of a taxonomy | `taxonomy-<taxonomy>-<slug>`, `taxonomy-<taxonomy>`, `taxonomy`, `archive`, `index` |
| The listing of a type | `archive-<type>`, `archive`, `index` |
| The posts of an author | `author-<name>`, `author`, `archive`, `index` |
| The posts of a year, month, or day | `date`, `archive`, `index` |
| The search | `search`, `index` |
| Nothing there | `404`, `index` |

- A theme that leaves the choice to WhisperCMS must have `index`, which fits every page.
- A term below others has a name with its whole path first: `category-boats/sails` is `templates/category-boats/sails.html`.
- A slug with other letters than `a` to `z` is written as domain names are: `xn--` and more. `whisper theme names` shows it.
- A template that the theme offers, and that the item names with [`template`](content.md#fields-of-a-post), comes before all of these but `front-page`.
- A feed is not chosen this way: its handler names the template.
- The names are those of WordPress, with `.html` in the place of `.php`. There are none with a number, such as `category-6`: use the slug. There are
  none for attachments and embeds, as WhisperCMS has no pages for them. `header` and `footer` are partials of your own, and so is `sidebar`, which shows a [region](widgets.md#show-widgets-in-a-theme).
- `whisper extension build` and `whisper extension validate` warn of a template that no page can ever have, as `template-never-used`.

To see why a page looks as it does, ask for the names of its address. This one is on a site with the default theme:

```console
$ whisper theme names /category/boats/ --site path/to/site
-      category-boats
-      category
used   archive
there  index
```

`used` is the one that shows the page, `there` is one that the theme also has, and `-` is one that you could add. `--format json` gives
[the same for programs](../schemas/theme-names.schema.json). `whisper serve --development` says it in the header
[`X-Whisper-Template`](extensions.md#see-what-plugins-do) of each page, and a test expects it with [`expect.tried`](#test-it).

### Headers

A theme can set these, and an answer with another cannot be used:

| Header | Note |
| ------ | ---- |
| `cache-control` | Without it, `no-cache`: caches ask again before they use a page. |
| `content-language` | |
| `content-security-policy` | Sent beside `base-uri 'none'; object-src 'none'; frame-ancestors 'self'`, which every page has: it can only be stricter. |
| `cross-origin-opener-policy` | |
| `link` | May be given more than once. |
| `permissions-policy` | |
| `referrer-policy` | |
| `retry-after` | |
| `vary` | May be given more than once. |
| `x-robots-tag` | |

`Content-Type` is always `text/html; charset=utf-8`, or that of the feed, and browsers are told not to guess. There is no `Set-Cookie`: what a page keeps, it
keeps in the browser. The theme's own scripts and styles run, in its templates and its assets.

## Feeds

A site has [feeds](configuration.md#feeds) unless its owner turned them off: in RSS and in Atom, for all posts, and for each category,
tag, author, and type of content. WhisperCMS makes them without any help. A theme says where they are, and can make some or all
of them itself.

### Name the feeds of a page

Programs that read feeds look for these lines in the head of a page. A new theme has them in its layout:

<!-- part: theme/templates/layout.html -->
```html
{%- if site.feeds %}
<link rel="alternate" type="application/rss+xml" title="{{ site.title }}" href="{{ site.feeds.rss }}">
<link rel="alternate" type="application/atom+xml" title="{{ site.title }}" href="{{ site.feeds.atom }}">
{%- endif %}
```

`site.feeds` has the addresses of the feeds with all posts, `rss` and `atom`. `found.feeds` has those of the listing, category, tag, or
author that is shown, and of a front page that shows the latest posts. A page that the site chose as its front page has none of its own. Each is missing where there are none. For a link that readers see, pass it on with `.value("feeds", "found.feeds")`, and
write `<a href="{{ feeds.rss }}">Follow this category</a>` between `{% if feeds %}` and `{% endif %}`.

### Make a feed

A route for feeds takes them over from WhisperCMS:

| Route | What it answers | Rust: `theme!` | AssemblyScript |
| ----- | --------------- | -------------- | -------------- |
| `feed` | every feed that no other route answers | `feed` | `feed` |
| `feed:rss`, `feed:atom` | the feeds of one format | `feed("rss")` | `routes` |
| `feed:rss /podcast/`, `feed:atom /news/{name}/` | a feed at an address of the theme's own | `feed("rss", "/podcast/")` | `routes` |

Its handler answers with `Answer::feed("feed.xml")`, in AssemblyScript `Answer.feed("feed.xml")`, and `templates/feed.xml` is an
[XML template](templates.md#xml-templates). `fallback` is never asked for a feed: what has no route is made by WhisperCMS.

For a feed, `found.kind` is `feed`, and `found` has these. All addresses in it, in `site`, and in lookups are whole, with `https://`:

| Of a feed | What it is |
| --------- | ---------- |
| `format` | `rss` or `atom` |
| `of` | what it is about: `site`, `term`, `author`, `type`, or `address` for a feed at an address of the theme's own |
| `term`, `author`, `type` | which one, if `of` says so |
| `title`, `description` | the title, as text, and the description, as HTML |
| `address` | the page that it belongs to |
| `self` | the feed's own address |
| `feeds` | the addresses of the same feed in both formats |
| `identity` | what readers know the feed by |
| `updated` | when an entry last changed; missing without entries |
| `items` | the items, the newest first, as many as the site's owner chose, each with `identity` and `summary`, and with `body` if the owner chose whole texts |

A feed at an address of the theme's own has no `items`, `title`, or `updated`: a [lookup](#lookups) finds its items, each with its `identity`.

**Readers know an entry by its `identity`.** Write it as `guid`, with `isPermaLink="false"`, or as Atom's `id`. It stays the same when the title or the
address changes, so nobody gets an entry twice.

### A podcast

This theme makes feeds that podcast directories take. The episodes are a type of content of their own, whose fields have the sound file, its
size, and its length. The owner declares that in `site.toml`; in the new project it goes at the end of `tests/site/site.toml`:

<!-- podcast-site: site.toml -->
```toml
[types.episodes]
name = "Stories from the harbour"

[fields.episodes.sound]
type = "address"

[fields.episodes.bytes]
type = "integer"

[fields.episodes.seconds]
type = "integer"
```

An episode is a file like any other, `content/episodes/boats.md`, below `tests/site/` in the project:

<!-- podcast: both tests/site/content/episodes/boats.md -->
```markdown
---
title: Wooden boats
author: ana
status: published
date: 2026-12-19T06:00:00Z
fields:
  sound: https://media.example/boats.mp3
  bytes: 14643200
  seconds: 1830
---
How to build a **boat**.
```

In a [new project](#start), add the handler and its route, and leave the rest as it is. In Rust, in `src/lib.rs`:

<!-- podcast-handler: rust src/lib.rs -->
```rust
/// Every feed in RSS.
fn rss(_: &Request, _: &impl Site) -> Answer {
    Answer::feed("rss.xml").value("feed", "found")
}
```

and `feed("rss"): rss,` in `theme!`. In AssemblyScript, in `assembly/index.ts`:

<!-- podcast-handler: assemblyscript assembly/index.ts -->
```ts
/** Every feed in RSS. */
export function rss(request: Request): Answer {
  return Answer.feed("rss.xml").value("feed", "found");
}
```

and `"routes": { "feed:rss": "rss" }` in the `whispercms` of `package.json`. The template is `templates/rss.xml`. The picture, the category, and the name of the show
are its owner's to change:

<!-- podcast: both templates/rss.xml -->
```xml
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
<channel>
<title>{{ feed.title }}</title>
<link>{{ feed.address }}</link>
<description>{{ feed.description }}</description>
<language>{{ site.language or "en" }}</language>
<atom:link rel="self" type="application/rss+xml" href="{{ feed.self }}"/>
{%- if feed.type == "episodes" %}
<itunes:author>{{ site.title }}</itunes:author>
<itunes:image href="https://media.example/show.jpg"/>
<itunes:category text="Leisure"><itunes:category text="Hobbies"/></itunes:category>
<itunes:explicit>false</itunes:explicit>
{%- endif %}
{%- for item in feed.items %}
<item>
<title>{{ item.title }}</title>
<link>{{ item.address }}</link>
<guid isPermaLink="false">{{ item.identity }}</guid>
<pubDate>{{ item.date|rss_date }}</pubDate>
<description>{{ item.body or item.summary }}</description>
{%- if item.fields.sound %}
<enclosure url="{{ item.fields.sound }}" length="{{ item.fields.bytes }}" type="audio/mpeg"/>
<itunes:duration>{{ item.fields.seconds }}</itunes:duration>
{%- endif %}
</item>
{%- endfor %}
</channel>
</rss>
```

The podcast is at `/episodes/feed/`. The site's other feeds in RSS get the same template, and those in Atom are still made by WhisperCMS. The
test, `tests/podcast.toml`, asks for each:

<!-- podcast: both tests/podcast.toml -->
```toml
format = 1
site = "site"

[[test]]
name = "the podcast has its episode"
moment = 2026-12-21T09:00:00Z

[[test.step]]
get = "/episodes/feed/"
[test.step.expect]
route = "feed:rss"
template = "rss.xml"
built_in = false
entries = ["/episodes/boats/"]
page = [
    "<title>Stories from the harbour",
    "<enclosure url=\"https://media.example/boats.mp3\" length=\"14643200\" type=\"audio/mpeg\"/>",
    "<itunes:duration>1830</itunes:duration>",
    "How to build a &lt;strong&gt;boat&lt;/strong&gt;.",
]

[[test.step]]
get = "/feed/"
[test.step.expect]
entries = [
    "/2026/12/19/third/",
    "/2026/12/18/second/",
    "/2026/12/17/first/",
    "/2026/12/14/long-title/",
    "/2026/12/13/a-hundred-tags/",
    "/2026/12/12/wide/",
    "/2026/12/11/right-to-left/",
]
page-without = ["itunes:image", "<enclosure"]

[[test.step]]
get = "/episodes/feed/atom/"
expect = { built_in = true, entries = ["/episodes/boats/"] }
```

### What is checked

WhisperCMS checks each feed of a theme before it is sent, so that no reader gets one that programs cannot use:

- It is well-formed XML in UTF-8, without a document type, processing instructions, or anything of HTML, SVG, or MathML as elements.
- RSS has `rss` with `version="2.0"`, and one `channel` with `title`, `link`, and `description`. Each `item` has a `title` or a `description`, and a `guid`.
- Atom has `feed` with one `id`, `title`, and `updated`, and so has each `entry`. Each entry has an author, its own or the feed's.
- The `guid` or `id` of an entry is the `identity` of an item that this handler was given, and no two entries have the same. The `id` of the feed is
  `found.identity`.
- Dates are written as the format has them: use `rss_date` and `atom_date`.
- Addresses are whole and begin with `https://`, `http://`, or `mailto:`.
- HTML in a text is what the site permits in content. A body or a summary of WhisperCMS always is.
- It has at most 4 MiB.

A feed that breaks a rule, like a handler that fails, costs readers nothing: they get WhisperCMS's own feed instead, with the same entries. At an address
of the theme's own there is none, and the answer is a short error page. The log has the rule, the line, and the column, and
`whisper extension test` shows them.

## Settings

A theme can leave to the site what differs between sites, such as a colour or a logo, so that nobody has to change the theme for it. It declares
[settings](extensions.md#declare-a-setting), and the site gives them values in `settings/<publisher>/<name>/settings.toml`
([set up an extension](extensions.md#set-up-an-extension)). Every template has the values as `settings`, without any code in a handler. Where the site
does not grant `read-settings`, `settings` is missing, and so are its values.

This theme has a colour for its links, and says how many columns there are. In a [new project](#start), put it in the place of the starter's
handlers, and delete the starter's tests: `tests/pages.toml`, `tests/front-page.toml`, `tests/menus.toml`,
`tests/widgets.toml`, and, in Rust, `tests/pages.rs`. In Rust, `src/lib.rs`:

<!-- settings: rust src/lib.rs -->
```rust
//! Shows every page in the colour and the columns that the site chooses.

use whispercms::setting;
use whispercms::theme::{Answer, Request, Site};

setting! {
    /// The colour of links.
    Accent = "accent": color { default: "#336699", label: "Colour" }
}

setting! {
    /// How many columns a wide page has.
    Columns = "columns": integer { min: 1, max: 4, default: 2 }
}

setting! {
    /// The picture above every page.
    Logo = "logo": media
}

fn any(_: &Request, site: &impl Site) -> Answer {
    // A handler can read them too.
    let wide = site.setting(&Columns).is_ok_and(|columns| columns > 2);
    Answer::page("any").value("found", "found").with("wide", wide)
}

whispercms::theme! {
    settings: [Accent, Columns, Logo],
    fallback: any,
}
```

This theme looks nothing up, so its settings no longer name `read-content` among what it can do without. In `Cargo.toml`:

<!-- settings: rust Cargo.toml -->
```toml
[package.metadata.whispercms]
optional = ["log"]
```

In AssemblyScript, `package.json` says the same, and declares the settings. The theme has no other handler, so nothing is left in `routes`:

<!-- settings: assemblyscript package.json -->
```json
{
  "whispercms": {
    "kind": "theme",
    "routes": {},
    "optional": ["log"],
    "settings": {
      "accent": {
        "type": "color",
        "default": "#336699",
        "label": "Colour",
        "description": "The colour of links."
      },
      "columns": {
        "type": "integer",
        "min": 1,
        "max": 4,
        "default": 2,
        "description": "How many columns a wide page has."
      },
      "logo": { "type": "media", "description": "The picture above every page." }
    }
  }
}
```

and `assembly/index.ts` reads them with the class that the build writes:

<!-- settings: assemblyscript assembly/index.ts -->
```ts
// Shows every page in the colour and the columns that the site chooses.

import { Answer, Request } from "@whispercms/sdk";
import { Settings } from "./settings";

export function fallback(request: Request): Answer {
  // A handler can read them too.
  const settings = Settings.read();
  const wide = settings != null && settings.columns > 2;
  return Answer.page("any").value("found", "found").with("wide", wide);
}
```

`templates/any.html` is the same in both. In a style, a value needs the filter [`css`](templates.md#escaping):

<!-- settings: both templates/any.html -->
```html
<!DOCTYPE html>
<html lang="en">
<head>
<title>{{ found.item.title|default(site.title) }}</title>
<style>
a { color: {{ settings.accent|css }} }
main { columns: {{ settings.columns|css }} }
</style>
</head>
<body class="{% if wide %}wide{% endif %}">
{%- if settings.logo %}
<img src="{{ settings.logo }}" alt="">
{%- endif %}
<main>
{%- if found.item %}
<h1>{{ found.item.title }}</h1>
{{ found.item.body }}
{%- endif %}
</main>
</body>
</html>
```

`tests/settings.toml` shows a page with and without values of a site:

<!-- settings: both tests/settings.toml -->
```toml
format = 1
site = "site"

[[test]]
name = "has a look of its own"
moment = 2026-12-21T09:00:00Z

[[test.step]]
get = "/"
[test.step.expect]
status = 200
page = ["a { color: #336699 }", "columns: 2"]
page-without = ["<img", 'class="wide"']

[[test]]
name = "looks as the site chooses"
moment = 2026-12-21T09:00:00Z
settings = { accent = "#C00", columns = 3, logo = "https://pictures.example/logo.svg" }

[[test.step]]
get = "/"
[test.step.expect]
status = 200
page = [
  "a { color: #cc0000 }",
  "columns: 3",
  'class="wide"',
  '<img src="https://pictures.example/logo.svg" alt="">',
]
```

Mistakes in the settings of a theme stop the theme, not the site: until they are corrected and the server starts again, the
[built-in pages](#the-built-in-pages) are shown. `whisper validate` tells of them before a commit.

## What plugins propose

[Plugins](extensions.md#proposals) suggest changes to pages: a status, a redirect, headers, entries of the head, HTML, scripts, entries of menus, and what their widgets show.
The theme has the last word. It accepts everything, unless its settings refuse something:

| Setting | What it is about |
| ------- | ---------------- |
| `status` | statuses |
| `redirect` | redirects |
| `headers` | headers, but not content policies |
| `content_policy` | the header `content-security-policy` |
| `scripts` | scripts, which need their place too |
| `head_start` | everything after `<head>` |
| `head_end` | everything before `</head>` |
| `body_start` | everything after `<body>` |
| `body_end` | everything before `</body>` |
| `menus` | [entries of menus](extensions.md#entries-of-menus) |
| `widgets` | [widgets of plugins](extensions.md#widgets) that the owner places |

A plugin's policy can only be stricter, and so it can stop the theme's own scripts and styles: refuse `content_policy` if the theme cannot do
without them. A page without one of the tags has no such place, and what is for it is left out.

**In feeds**, plugins can add [elements and HTML](extensions.md#additions-to-feeds). These settings, in a table `feeds` inside `accepts`, are for them:

| Setting | What it is about |
| ------- | ---------------- |
| `feeds.status`, `feeds.redirect`, `feeds.headers`, `feeds.content_policy` | the same as above, for feeds; without them, what is said for pages holds for feeds too |
| `feeds.feed` | elements about the feed |
| `feeds.entry` | elements in entries |
| `feeds.entry_text_start` | HTML before the text of each entry |
| `feeds.entry_text_end` | HTML after the text of each entry |

They hold for every feed of the site, those that WhisperCMS makes too. In `Cargo.toml`, `accepts = { feeds = { entry = false } }` keeps plugins out of the
entries.

When a status is accepted, the theme is asked for the page of what is not found. `request.status` says which status it is, the page has it
whatever the answer says, and nothing tells what is really there. If the handler fails then, visitors get what they asked for on a
[built-in page](#the-built-in-pages).

This theme lets no plugin write above its pages, and says when something is gone for good. In a [new project](#start), put it in the place of the
starter's handlers, templates, and tests, and take what the starter offers, `templates.offers`, out of its settings. In Rust, `src/lib.rs`:

<!-- proposals: rust src/lib.rs -->
```rust
//! One page for everything, which says when something is gone for good.

use whispercms::theme::{Answer, Request, Site};

fn any(request: &Request, _: &impl Site) -> Answer {
    Answer::hierarchy()
        .value("found", "found")
        .with("gone", request.status == Some(410))
}

whispercms::theme! {
    fallback: any,
}
```

In AssemblyScript, `assembly/index.ts`:

<!-- proposals: assemblyscript assembly/index.ts -->
```ts
// One page for everything, which says when something is gone for good.
import { Answer, Request } from "@whispercms/sdk";

export function fallback(request: Request): Answer {
  return Answer.hierarchy().value("found", "found").with("gone", request.status == 410);
}
```

In `Cargo.toml`, the theme's table gets one more line:

<!-- proposals: rust Cargo.toml -->
```toml
[package.metadata.whispercms]
optional = ["log"]
accepts = { body_start = false }
```

In `package.json`, its settings get the same:

<!-- proposals: assemblyscript package.json -->
```json
{
  "whispercms": {
    "kind": "theme",
    "optional": ["log"],
    "accepts": { "body_start": false }
  }
}
```

`templates/index.html`, which shows every page, as there is no other:

<!-- proposals: both templates/index.html -->
```html
<!DOCTYPE html>
<html lang="en">
<head><title>{{ found.item.title|default(site.title) }}</title></head>
<body>
{%- if gone %}
<h1>No longer here</h1>
{%- elif found.item %}
<h1>{{ found.item.title }}</h1>
{{ found.item.body }}
{%- else %}
<h1>{{ site.title }}</h1>
{%- endif %}
</body>
</html>
```

Its test, `tests/proposals.toml`, says what plugins propose, without any plugin:

<!-- proposals: both tests/proposals.toml -->
```toml
format = 1
site = "site"

[[test]]
name = "plugins write below a page and not above it"
moment = 2026-12-21T09:00:00Z

[[test.step]]
get = "/2026/12/17/first/"
proposals = [
    { from = "acme/shop", insert = "body-end", html = "<p>Closed on Mondays.</p>", when = { kinds = ["post"] } },
    { from = "acme/shop", insert = "body-start", html = "<p>Buy now!</p>" },
    { from = "acme/seo", header = ["x-robots-tag", "noindex"] },
]
[test.step.expect]
decisions = ["applied", "discarded", "applied"]
headers = { x-robots-tag = "noindex" }
page = ["<h1>First</h1>", "<p>Closed on Mondays.</p></body>"]
page-without = ["Buy now!"]

[[test.step]]
get = "/2026/12/17/first/"
proposals = [{ from = "acme/shop", status = 410 }]
expect = { status = 410, decisions = ["applied"], page = ["No longer here"], page-without = ["First"] }
```

## Assets

The files in `assets/` are served as they were signed, at `/assets/` below the site's base address. `asset("site.css")` in a
template, or `site.asset("site.css")` in a handler, gives such an address with a version, `/assets/site.css?v=b4d5deb2f19a59cc`,
which changes when the file does, so browsers keep it for a year. The name is the path below `assets/`. A template that names a file that is
not there is a problem of the theme (`template-asset-missing`). Without the version, the address works too, and browsers ask
again each time.

The name of a file must end in one of these:

| Of | Endings |
| -- | ------- |
| Styles and scripts | `css`, `js`, `mjs`, `wasm`, `json`, `map`, `webmanifest`, `xml`, `xsl`, `xslt`, `rss`, `atom` |
| Images | `jpg`, `jpeg`, `jfif`, `png`, `gif`, `webp`, `avif`, `apng`, `bmp`, `ico`, `tif`, `tiff`, `heic`, `svg` |
| Fonts | `woff`, `woff2`, `ttf`, `otf` |
| Sound and video | `mp3`, `m4a`, `aac`, `oga`, `ogg`, `opus`, `wav`, `flac`, `weba`, `mp4`, `m4v`, `webm`, `ogv`, `mov`, `vtt` |
| Documents | `pdf`, `txt`, `md`, `csv`, `ics`, `epub`, `rtf`, `doc`, `docx`, `xls`, `xlsx`, `ppt`, `pptx`, `odt`, `ods`, `odp`, `zip`, `gz`, `tar`, `7z` |

## Light and dark modes

A new project shows how a theme has both without cookies and without help from the server, so that pages stay the same
for everyone and can be cached.

1. `assets/site.css` has a pair of colours for each use. `color-scheme: light dark` lets the device choose, and the attribute
   `data-mode` of the page overrules it:

   <!-- part: theme/assets/site.css -->
   ```css
   :root {
     color-scheme: light dark;
     --page: light-dark(#ffffff, #14171c);
   ```

   <!-- part: theme/assets/site.css -->
   ```css
   :root[data-mode="dark"] {
     color-scheme: dark;
   }
   ```

2. `assets/mode.js` keeps the visitor's choice in the browser's local storage, and sets the attribute from it:

   <!-- part: theme/assets/mode.js -->
   ```js
   const choice = kept();
   if (choice === "light" || choice === "dark") root.dataset.mode = choice;
   ```

3. `templates/layout.html` loads the script in the `<head>`, without `defer` or `async`, so that it runs before the page is
   drawn. Otherwise a dark page would flash white first:

   <!-- part: theme/templates/layout.html -->
   ```html
   <script src="{{ asset("mode.js") }}"></script>
   <link rel="stylesheet" href="{{ asset("site.css") }}">
   ```

4. The switch is a button that the layout hides, and the script shows: without scripts, the device's mode is used, and
   there is no button that does nothing.

## The built-in pages

WhisperCMS shows the site on plain pages of its own when no theme is named, when the named one cannot be loaded, and whenever the theme
gives no answer: its handler failed, it is in quarantine, or no place was free for it.

- They are there for the front page, every post, page, and item of a declared type, listings, archives, and *not found*. They have
  the site's title, the content with its title, date, author, picture, body, gallery, and files to download, and links to the other pages of a listing. Their head names
  the feeds, and has the lines of [`discovery.head`](discovery.md#for-authors-of-themes).
- The feeds that no route of the theme answers are WhisperCMS's own too, and so is every feed while the theme fails.
- They do not show declared fields: only a theme knows what those mean. They have no [widgets](widgets.md) either.
- They follow the device's light or dark mode, need no script, and cannot be configured.
- Caches do not keep them, so visitors see the theme again as soon as it answers.
- An address of the theme's own has none. While the theme fails, visitors get a short error page there: 500, or 503 while the
  theme is in quarantine or has no free place, with the seconds to wait in `Retry-After`.

They ignore what [plugins propose](extensions.md#proposals). A theme that answers 404 for a published item, and a plugin that suggests a
status, hide it only while the theme works: a built-in page shows it. Keep what must not be seen as a draft.

## Limits

An invocation of a handler has [the limits of every invocation](extensions.md#what-an-invocation-may-take), and themes have 16 places of their
own, apart from those of plugins. Rendering has [the limits of templates](templates.md#limits). Besides these:

| What | At most |
| ---- | ------- |
| Routes of a theme | 200 |
| Segments of an address of a theme's own | 8 |
| An answer | 1 MiB |
| A feed that a theme makes | 4 MiB |
| Values inside each other in an answer | 32 |
| Headers of an answer | 20 |
| Names and values of all headers of an answer | 8 KiB |
| The value of a header | 4,096 characters |
| Parts of a path of `value` | 16 |
| Lookups of a call | 20; 100 in one that filters the sitemap |
| Items of a lookup | 100 |
| Items of a lookup with bodies or texts | 20 |
| Bodies and texts of all lookups of a call | 8 MiB |
| Conditions on fields in a lookup | 8 |

A lookup takes 10,000 units of an invocation's work.

## Problems

[Extensions](extensions.md#problems) lists every problem of a package and what to do, and [Templates](templates.md#problems) those of
templates. These are of themes only:

| Code | Reported by | When |
| ---- | ----------- | ---- |
| `route-syntax`, `route-method`, `route-kind` | the build, and every check of the package | a route is not written as one, has another method than `GET`, or names a page kind that does not exist |
| `route-twice`, `route-overlap` | the same | two routes answer the same |
| `route-reserved` | the same | an address below `/_whisper/` or `/assets/` |
| `route-too-many`, `route-fallback` | the same | more than 200 routes, or none for `fallback` |
| `routes-without-handler`, `not-for-kind`, `theme-events` | every check of the package | the module does not answer routes, uses what only plugins may, or subscribes to other events than those of the sitemap |
| `asset-type` | the same | a file in `assets/` with another ending than those above |
| `template-asset-missing` | the same | a template names a file that is not in `assets/` |
| `theme-not-installed`, `theme-not-a-theme`, `theme-refused` | `whisper validate` | what `site.theme` names cannot show the site |
| `route-taken`, `assets-taken` | `whisper validate` | the site needs an address of the theme itself; `whisper serve` warns, and content comes first |

`whisper validate` also gives the notice `theme-not-chosen` when themes are installed and `site.toml` names none.
