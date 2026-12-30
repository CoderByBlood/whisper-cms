# Templates

A theme ([Extensions](extensions.md)) shows a site with **templates**: HTML files with places for
values, such as a post's title. WhisperCMS checks every template when the theme is checked, and
escapes every value for the place where it appears, so a value can never add markup, a script, or a
link that the template does not have.

This version of WhisperCMS checks and compiles a theme's templates whenever it checks the theme, and
`whisper theme render` renders them for their author. The theme's handlers choose which one shows a page to
visitors, and with which values: [Themes](themes.md).

## Templates in a theme

- Templates are the files in `templates/` whose names end in `.html`, for pages, or in `.xml`, for
  [feeds](#xml-templates). Every other file there is a problem (`template-not-html`).
- A template's **name** is its path in `templates/` without `.html`: `templates/parts/nav.html` is
  `parts/nav`. The name of an XML template keeps its ending: `templates/feed.xml` is `feed.xml`.
- The manifest names the language they are written in, with `template_language = "jinja"`. A theme
  with templates must name it; a plugin names none.
- A theme has at most 1,000 templates, each of at most 1 MiB of UTF-8 text. A [child theme](child-themes.md) and its parent have as many together.
- In a child theme, `parent:` before a name in `extends` and `include` means the parent's own template: `{% extends "parent:layout" %}`. Every
  other name is that of the child's template, if there is one, and otherwise the parent's.

To try a template, give `whisper theme render` the theme's folder, the template's name, and a
context with the values it shows. The folder need not be signed, nothing is written, and the theme's
module is not run:

```console
$ whisper theme render plain post --context context.toml --time-zone Europe/Lisbon
```

The context is a JSON file, or TOML when its name ends in `.toml`. A value written as
`{ "$html" = "…" }` in TOML, or `{"$html": "…"}` in JSON, is HTML, cleaned as the body of a post is;
every other value is text, a number, a boolean, a list, or fields. Dates are text in RFC 3339, such
as `"2026-03-01T09:30:00Z"`. [Usage](usage.md) describes the command's options and its JSON report.

## The language

`jinja` is the language of [Jinja](https://jinja.palletsprojects.com/) and Twig, with fewer tags and
filters.

- `{{ … }}` shows a value, `{% … %}` is a tag, and `{# … #}` is a comment.
- A `-` next to a delimiter, as in `{{-` or `-%}`, removes the whitespace on that side.

**Values**:

- Literals: text in `"` or `'`, integers, decimals, `true`, `false`, `none`, and lists `[a, b]`.
- Lookups: `post.title`, `post["title"]`, `tags[0]`, `tags[-1]`, `fields[key]`.
- Comparisons: `==`, `!=`, `<`, `<=`, `>`, `>=`; and `and`, `or`, `not`, `in`, `not in`.
- `a ~ b` joins text.
- Filters, `title|upper` or `title|truncate(40)`, and tests, `post.image is defined`, as the tables
  below list them.
- Calls: only `asset("css/site.css")`, `range(n)`, `range(a, b)`, `super()`, and `loop.cycle(a, b)`.

Text is shown as it is, numbers in decimal, booleans as `True` and `False` (as in Jinja), and a
missing value as nothing. A missing value is false in a condition and empty in a loop, and its
fields are missing too, so `{{ post.image.alt }}` shows nothing when a post has no image. Using a
value as what it is not, such as looping over a number, stops the rendering (`wrong-kind`).

**Tags**:

| Tag | Meaning |
| --- | --- |
| `{% if c %}…{% elif c %}…{% else %}…{% endif %}` | A condition. |
| `{% for x in xs %}…{% else %}…{% endfor %}` | A loop, with an `else` for when there are no items. `{% for x in xs if c %}` skips items, and `{% for key, value in fields\|items %}` goes through fields. Inside, `loop.index`, `loop.index0`, `loop.first`, `loop.last`, and `loop.length` say where it is. |
| `{% for x in xs recursive %}…{{ loop(x.below) }}…{% endfor %}` | A [loop that shows itself again](#values-below-values) for other values. |
| `{% include "name" %}` | Shows the partial `name` with the same values. |
| `{% with a = e, b = e %}…{% endwith %}` | Gives values names inside it, for example around an include. |
| `{% set x = e %}` | Gives a value a name. |
| `{% extends "name" %}` | Builds on the layout `name`; it comes first. |
| `{% block name %}…{% endblock %}` | A part that a layout places and a template fills; `{{ super() }}` shows the layout's own content of it. |
| `{% raw %}…{% endraw %}` | Text shown as written, braces and all. |

These are refused, each with a problem: the tags `macro`, `call`, `import`, `from`, `filter`,
`autoescape`, `do`, `break`, and `continue`; `set` with an end tag; `include` and `extends` with a
name that is not one piece of quoted text, or with `ignore missing`; method calls
such as `x.items()` (use the `items` filter); `safe`; and every name that begins with `__`.

### Values below values

A menu has entries with entries below them. A loop that ends in `recursive` shows itself again with `loop(…)`, for as many levels as there are:

```jinja
<ul>
{% for entry in menus.primary.entries recursive %}
  <li>{{ entry.label }}{% if entry.below %}<ul>{{ loop(entry.below) }}</ul>{% endif %}</li>
{% endfor %}
</ul>
```

`loop(…)` is an output of its own, directly in its loop: not in another loop or block inside it, nor in its `else`. It is used where the HTML is as it
was at the start of the loop, so not in an attribute. An `if` or `else` of the loop counts only for the values that it
begins with: to skip entries on every level, write `{% if %}` inside the loop. A loop that never ends makes the page fail.

## Layouts, blocks, and partials

A **layout** is a template with blocks, such as the page around every post. A template that begins
with `{% extends "base" %}` builds on the layout `base`: it fills the blocks it names, and shows
nothing else, so only whitespace may be outside its blocks. Each block is defined once in a
template, and the layout must have it.

A **partial** is a template that others include, such as a menu. It is shown with the values of
where it is included, and it is included only where HTML text is: not inside a tag, `<svg>`, or
`<math>`.

Layouts and partials are named in quotes, so a theme is checked whole: a template that names one the
theme does not have (`template-missing`), templates that include each other in a circle
(`template-circle`), and chains of more than 32 layouts and partials (`template-too-deep`) are
problems.

## Filters

| Filter | Gives |
| --- | --- |
| `default(value)` | `value` if the value is missing or empty |
| `length` | the number of items, fields, or characters |
| `lower` | the text in small letters |
| `upper` | the text in capitals |
| `trim` | the text without whitespace at its start and end |
| `truncate(n)` | at most `n` characters, ending in `…` when shortened |
| `join(between)` | the items as text, with `between` between them |
| `first` | the first item |
| `last` | the last item |
| `items` | the fields as a list of `key` and `value`, in the order of their names |
| `date(format)` | a date in RFC 3339 shown with `strftime` codes in the site's time zone |
| `rss_date` | a date in RFC 3339 as an RSS feed writes it, in UTC |
| `atom_date` | a date in RFC 3339 as an Atom feed writes it, in UTC |
| `number(decimals)` | the number with `decimals` digits after `.` |
| `urlencode` | the text encoded for the query of an address |
| `css` | a colour or a number for a style, and nothing for a missing value; anything else stops the rendering |
| `picture(sizes=…, class=…, loading=…)` | the `<img>` of a medium with its text, and nothing for a missing value; each argument can be left out |
| `file_size` | a number of bytes as people say it, such as `12 KB`, and nothing for a missing value |
| `escape` | the value unchanged: every output is escaped already |
| `e` | the value unchanged, as `escape` |

`date` takes the codes of `strftime`, such as `%Y-%m-%d %H:%M` or `%-d %B %Y`, and `%Z` for the
time zone's abbreviation.

`settings` has the values of the theme's own [settings](themes.md#settings), such as `settings.columns`, and `{% for rate in settings.rates %}` goes through the entries of
a group. A setting without a value is missing. If the handler gives a value called `settings`, that one is shown.

## Tests

| Test | Gives |
| --- | --- |
| `defined` | whether the value is there |
| `undefined` | whether the value is missing |
| `none` | whether the value is `none` |
| `empty` | whether the value is missing, or empty text, list, or fields |
| `even` | whether the number is even |
| `odd` | whether the number is odd |
| `in(values)` | whether the value is one of `values` |

## Escaping

Every value is escaped for where it is shown. A template never marks a value as safe: only HTML that
WhisperCMS cleaned, such as the body of a post, is shown as HTML.

| Where | What is done |
| --- | --- |
| Text, and the text of `<title>` and `<textarea>` | `&`, `<`, `>`, `"`, and `'` are written as entities. Cleaned HTML is shown as it is. |
| An attribute's value in quotes | The same. |
| The start of an address in quotes: `href`, `src`, `action`, `formaction`, `cite`, `poster`, `data`, `background`, `ping`, `xlink:href`, and the [addresses of HTMX](#htmx) | The address must be relative or begin with `http:`, `https:`, `mailto:`, or `tel:`; any other, such as `javascript:`, becomes `about:invalid#whisper`. Then as an attribute. |
| Later in such an address, as in `href="/tags/{{ tag }}/"` | Every character but letters, digits, `-`, `.`, `_`, `~`, and `/` is percent-encoded, `:` among them, so a value cannot change the address's scheme. A template cannot write a `:` after a value that begins an address, nor a value after a scheme other than those four. |
| `srcset` and `imagesrcset` | Each address is checked as at the start. |
| Inside `<style>`, and in a `style` attribute in quotes | Only with the filter `css` last, as in `<style>:root { --accent: {{ settings.accent\|css }} }</style>`. It shows a colour, such as `#0a84ff`, or a number. |

Values cannot be shown in places where escaping cannot be made safe. Each is a problem
(`template-unsafe-place`) that says what to do instead:

- inside `<script>`: put the value in a `data-` attribute, and read it from the script;
- inside `<style>` or `style="…"` without the filter `css` as the last one: add it, or choose a class in the
  template;
- inside an element whose text is raw, such as `<noscript>`, `<iframe>`, `<xmp>`, or `<plaintext>`;
- inside an HTML comment, `<!DOCTYPE>`, or CDATA: use a template comment `{# … #}`;
- in an event attribute (`on…`), `srcdoc`, or the values of an SVG animation;
- in an attribute that [HTMX](#htmx) runs;
- in the `content` of a `<meta http-equiv="refresh">`: let the handler answer with a redirect;
- in an attribute without quotes: write `name="{{ value }}"`;
- in the name of a tag or an attribute;
- right after `<` in `<title>` or `<textarea>`, or right after `&` at the start of an address: write `&lt;` or `&amp;`.

Every branch of an `if`, every loop body, every `with`, and every block must end where it begins in
the HTML: a branch that opens a tag or an attribute closes it (`template-branches`). A name is written
whole in one branch. Whole attributes can be in branches.

`{{ super() }}`, and a block of the layout that is inside another block, stand where they have the same place in the HTML as in the layout.

Some refusals, and what to write instead:

| Refused | Instead |
| --- | --- |
| `<div {% if on %}hid{% endif %}den>` | `<div {% if on %}hidden{% endif %}>` |
| `<a href="{{ scheme }}:{{ rest }}">` | `<a href="{{ address }}">` |
| `<a href="ftp://{{ host }}/">` | `<a href="https://{{ host }}/">` |
| `<meta http-equiv="refresh" content="0; url={{ url }}">` | `<a href="{{ url }}">` |
| `<svg><title/><g id="{{ id }}"></g></svg>` | `<svg><title></title><g id="{{ id }}"></g></svg>` |
| `<svg><![CDATA[a]]><desc>{{ text }}</desc></svg>` | `<svg>a<desc>{{ text }}</desc></svg>` |
| `<button hx-get="/more/" hx-vals='{"tag": "{{ tag }}"}'>` | `<input type="hidden" name="tag" value="{{ tag }}"><button hx-get="/more/" hx-include="[name=tag]">` |

### Drawings, formulas, and choices

Browsers do not all read what is inside `<svg>`, `<math>`, `<select>`, and `<frameset>` in the same way. So values are shown there, and after them, only
where every way gives the same. Icons and charts as programs write them need no change. Refused are values after one of these, and the
problem names its line:

- CDATA: leave it out, and write `&lt;` for `<`;
- `<title/>`, `<style/>`, `<script/>`, and their like with `/>`: write `<title></title>`;
- a `<` in the text of such an element: move the element out of the drawing or the choice.

If the elements in a drawing are not closed in their order, the same holds for the rest of the template.

### HTMX

WhisperCMS knows the attributes of [HTMX](https://htmx.org) 1 and 2, in every spelling, also with `data-` before them:

| Attributes | Values |
| --- | --- |
| `hx-get`, `hx-post`, `hx-put`, `hx-patch`, `hx-delete`, `hx-push-url`, `hx-replace-url`, `sse-connect`, `ws-connect` | Addresses, checked and escaped as in `href`. |
| `hx-on`, `hx-on:click` and its other forms, `hx-vals`, `hx-vars`, `hx-headers`, `hx-request`, `hx-trigger`, `hx-sse`, and `hx-ws` | None: HTMX runs what is in them. Put the value in a hidden field that `hx-include` names, or in the address. For `hx-sse` and `hx-ws`, write `sse-connect` and `ws-connect`. |
| Others, such as `hx-target` | Text, as in any attribute. |

Without a value, all of them can be in a template, as in `<button hx-get="{{ next }}" hx-trigger="click" hx-target="#list">`.

**The attributes of other frameworks are not known.** If one runs what is in an attribute, such as `x-on:click`, or shows it as HTML, such as `v-html`, never show a value there: WhisperCMS
escapes it as text, which does not stop the framework.

## Limits

| Limit | Value | Problem |
| --- | --- | --- |
| A template | 1 MiB | `template-too-large` |
| Templates of a theme | 1,000 | `template-too-many` |
| Tags inside each other in one template | 64 | `template-syntax` |
| Layouts and partials inside each other | 32 | `template-too-deep` |
| A rendered page | 8 MiB | `too-large` |
| The work of one rendering | 2,000,000 steps | `too-much-work` |
| The numbers of one `range(…)` | 10,000 | `too-much-work` |

Work is counted, not timed, so every machine stops a rendering at the same point. An ordinary page
takes less than a hundredth of it.

## XML templates

A template whose name ends in `.xml` makes a [feed](themes.md#make-a-feed). It has the same language, with these differences:

- Every value is escaped as XML, in text and in attributes in quotes, which are the only places for one. A value in a tag's name, an
  attribute without quotes, a comment, a CDATA section, or a processing instruction is a problem (`template-unsafe-place`).
- HTML, such as `{{ item.body }}`, is written as the text that readers turn into HTML again: `&lt;p&gt;`. Never put it in CDATA.
- `rss_date` and `atom_date` write a date as each format has it: `Thu, 17 Dec 2026 08:30:00 +0000` and `2026-12-17T08:30:00Z`.
- An XML template can include and extend only XML templates, and one for pages only those for pages.
- A theme with an XML template has a route for feeds, and one with such a route has an XML template (`feed-template`).

[A podcast](themes.md#a-podcast) is a whole example.

## Problems

A theme whose templates have problems is refused, with every problem at its file, line, and column,
by `whisper extension validate`, `extension install`, `validate`, and `serve`, which serves the site
without it.

| Code | When | What to do |
| --- | --- | --- |
| `template-syntax` | A tag or a value is not written as the language has it. | Correct it as the message says. |
| `template-unknown-tag` | A tag that templates do not have, or one that is refused. | Use the tags above. |
| `template-unsafe-place` | A value is shown where it cannot be escaped safely. | Do as the message says. |
| `template-unsafe-output` | A filter or test that templates do not have, such as `safe`. | Use the filters and tests above. |
| `template-branches` | A branch, loop, `with`, or block ends in another place of the HTML than it begins. | Close every tag and attribute where it is opened. |
| `template-missing` | A template names a layout, partial, or block that the theme does not have. | Correct the name, or add the template. |
| `template-circle` | Templates include or build on each other in a circle. | Break the circle. |
| `template-block-twice` | A template defines a block twice. | Rename one of them. |
| `template-too-deep` | More than 32 layouts and partials inside each other. | Include fewer partials inside each other. |
| `template-too-large` | A template of more than 1 MiB. | Move parts of it into partials. |
| `template-too-many` | A theme of more than 1,000 templates. | Merge templates, or delete those the theme does not use. |
| `template-encoding` | A template that is not UTF-8. | Save it as UTF-8. |
| `template-not-html` | A file in `templates/` whose name ends neither in `.html` nor in `.xml`. | Rename it, or move it to `assets/`. |
| `feed-template` | A theme has a route for feeds and no template whose name ends in `.xml`, or such a template and no route for feeds. | Add what is missing, or delete the other. |
| `template-asset-missing` | `asset("…")` names a file that the theme does not have in `assets/`. | Check the name: it is the path below `assets/`. |
| `template-language` | A theme has templates and names no language, or one that this version does not have; or a plugin names one. | Name `jinja`, or delete `template_language` from a plugin. |

A rendering that stops says why, with the template, line, and column where it stopped:

| Reason | Means |
| --- | --- |
| `too-large` | the page is too large |
| `too-much-work` | the template did too much work |
| `wrong-kind` | a value is not of the kind that its use needs |
| `no-template` | the theme has no such template |

## A small theme

The theme `acme/plain` has a layout, a menu, and a template for posts. Its manifest,
`extension.toml`:

```toml
schema = 1
id = "acme/plain"
version = "1.0.0"
kind = "theme"
host_interface = "^0.3"
template_language = "jinja"
routes = ["GET fallback"]
```

The layout, `templates/base.html`:

```html
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{% block title %}{{ site.title }}{% endblock %}</title>
<link rel="stylesheet" href="{{ asset("site.css") }}">
</head>
<body>
{% include "parts/nav" %}
<main>
{%- block main %}{% endblock -%}
</main>
</body>
</html>
```

Its style sheet, `assets/site.css`, is the one line `body { margin: 0 }`. `asset("site.css")` gives its
address, with a version that changes when the file does, so that browsers may keep it for a year.

The menu, `templates/parts/nav.html`:

```html
<nav>
{%- for item in menu %}
<a href="{{ item.url }}">{{ item.label }}</a>
{%- endfor %}
</nav>
```

The post, `templates/post.html`:

```html
{% extends "base" %}

{% block title %}{{ post.title }} – {{ super() }}{% endblock %}

{% block main %}
<article>
<h1>{{ post.title }}</h1>
<p><time datetime="{{ post.date }}">{{ post.date|date("%-d %B %Y, %H:%M") }}</time></p>
{{ post.body }}
{%- if post.tags %}
<ul>
{%- for tag in post.tags %}
<li><a href="/tags/{{ tag|lower }}/">{{ tag }}</a></li>
{%- endfor %}
</ul>
{%- endif %}
</article>
{% endblock %}
```

A context, `context.toml`:

```toml
menu = [
  { url = "/", label = "Home" },
  { url = "/about/", label = "About us" },
]

[site]
title = "Ana's notes"

[post]
title = "Soup & bread"
date = "2026-03-01T09:30:00Z"
tags = ["Food", "Winter"]
body = { "$html" = "<p>Hot <em>soup</em>, fresh bread.</p>" }
```

`whisper theme render plain post --context context.toml --time-zone Europe/Lisbon` shows:

```html
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Soup &amp; bread – Ana&#39;s notes</title>
<link rel="stylesheet" href="/assets/site.css?v=b4d5deb2f19a59cc">
</head>
<body>
<nav>
<a href="/">Home</a>
<a href="/about/">About us</a>
</nav>

<main>
<article>
<h1>Soup &amp; bread</h1>
<p><time datetime="2026-03-01T09:30:00Z">1 March 2026, 09:30</time></p>
<p>Hot <em>soup</em>, fresh bread.</p>

<ul>
<li><a href="/tags/food/">Food</a></li>
<li><a href="/tags/winter/">Winter</a></li>
</ul>
</article>
</main>
</body>
</html>
```
