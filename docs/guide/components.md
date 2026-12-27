# Components and patterns

A component is a small piece that you put into the text of a post or a page: a notice, the facts of a recipe, a button. You write it as a tag with a few values, a plugin says what it is, and the theme decides how it looks. A
pattern is a piece of text of your own that several posts show. Your posts stay plain Markdown: without the plugin, and in every other tool, visitors still read your words.

- [Use a component](#use-a-component) and [use a pattern](#use-a-pattern) are for authors.
- [Offer components in a plugin](#offer-components-in-a-plugin) is for authors of plugins.
- [Show a component in a theme](#show-a-component-in-a-theme) is for authors of themes.
- [Coming from WordPress](#coming-from-wordpress) says what is the same and what is not.

## Use a component

Components come with plugins; WhisperCMS has none of its own. These examples use two of a plugin `acme/hello`. See what your site has:

<!-- component: commands -->
```sh
whisper component list
```

<!-- component: list -->
```text
acme-hello-facts  Time, servings, and difficulty of a recipe (acme/hello)
  time            whole number, from 1, required: Minutes
  servings        whole number, from 1 to 100
  difficulty      easy, medium, or hard; "medium" if left out

  <acme-hello-facts time="1" />

used nowhere

acme-hello-notice  A notice that stands out from the text around it (acme/hello)
  kind             note or warning; "note" if left out: How much it matters

  <acme-hello-notice>

  Text

  </acme-hello-notice>

used nowhere
```

Each has an example that you can copy. This is a whole post with both, `content/posts/soup.md`:

<!-- component: content/posts/soup.md -->
```markdown
---
title: Tomato soup
author: ana
status: published
date: 2026-12-20T09:00:00Z
---
A soup for a cold day.

<acme-hello-facts time="25" servings="4" difficulty="easy" />

<acme-hello-notice kind="warning">

Do not **shake** the tin. See [who we are](../pages/about.md).

</acme-hello-notice>

Serve it hot.
```

1. **Leave an empty line before and after each component.** One that stands in a sentence needs none: `Press <acme-hello-key>K</acme-hello-key>`.
2. **Write values as `name="value"`**, in any order. A `"` in a value is written `&quot;`.
3. **End it with `/>`** if nothing stands inside, and with `</…>` otherwise.
4. **Leave an empty line after the first tag and before the last one.** What stands between them is Markdown as anywhere else, also with other components, up to 16 inside each other.

Then check it:

```sh
whisper validate
```

It names every mistake with its file, line, and column, and what is allowed there. A server also starts with mistakes: visitors get the post without the component, but with everything that stands inside it.

### Values

| Type | Write | Example |
| ---- | ----- | ------- |
| text | anything | `label="Sign up"` |
| whole number, number | digits, with a point | `time="25"`, `weight="1.5"` |
| yes or no | `true` or `false`; the name alone means `true` | `open="true"`, `open` |
| one of a list | one of the words, as `whisper component list` shows them | `kind="warning"` |
| date | a date and time in UTC; visitors see it in the time zone of the site | `on="2026-12-26T18:00:00Z"` |
| address | what a [link](content.md#links-and-images) can lead to | `to="../pages/about.md"` |
| picture or file | what an [image](content.md#links-and-images) can show, also of a [library](media.md#media-with-a-service) | `file="../../media/soup.jpg"`, `file="library:photos/soup.jpg"` |

Values are always text, never HTML: `label="<b>Go</b>"` shows the signs as they are. An address of an item leads to it wherever it moves, as a link does.

### When a component is not there

If the plugin was removed or cannot be loaded, visitors get what stands inside the tags, and nothing of the tags or values. `whisper validate` gives the notice `missing-component`, with the posts. When the plugin comes back, so do the
components, without a change of any post. To find every use of one, also of a missing one, name it: `whisper component list acme-hello-notice`.

## Use a pattern

Put a text that several posts show in a file of its own, `content/patterns/letters.md`. It has only the text, without front matter:

<!-- component: content/patterns/letters.md -->
```markdown
<acme-hello-notice>

A new recipe every Friday: [write to us](../pages/about.md).

</acme-hello-notice>
```

Then show it wherever you want, on a line of its own:

<!-- component: use -->
```markdown
<use-pattern name="letters" />
```

- **Change the file, and every post changes** with the next commit.
- The name is lowercase letters, digits, and `-`. A pattern has no address of its own, and is found by the search only in the posts that show it.
- Links and images in it are written as seen from its own folder.
- A pattern can show others, up to 4 inside each other, but not itself.
- To start a post from a text and change it there, copy the text instead.

## Problems

These are errors of `whisper validate`. None of them stops a server, and the rest of the post is shown.

| Problem | What is wrong | What to do |
| ------- | ------------- | ---------- |
| `unknown-component` | The plugin has no component of this name. | Take the name that the message suggests. |
| `component-taken` | Two plugins have components of the same name. | Use only one of the plugins. |
| `unknown-value` | The component has no such value, or it is there twice. | Correct or delete it. |
| `invalid-component-value` | The value does not fit. | The message says what fits. |
| `unknown-library`, `unknown-media` | A value names a library or a file in `media/` that is not there. | Take the name that the message suggests. |
| `missing-value` | A value that is required is not there. | Write it. |
| `misplaced-component` | It has no end, or an end without a beginning, something stands inside where nothing may, or it stands in a sentence and must not. | Look at the four rules [above](#use-a-component). |
| `unknown-pattern` | There is no such pattern. | Take the name that the message suggests, or make the file. |
| `pattern-loop` | A pattern shows itself, perhaps through another. | Delete one of the uses. |
| `too-many-components` | More than one item may show: 1,000 components and patterns, 16 components or 4 patterns inside each other, 1 MiB of text that they add. | Split the item. |

Two more are about the files of patterns, and keep the commit from being shown, as other problems with files of [content](content.md#problems) do:

| Problem | What is wrong | What to do |
| ------- | ------------- | ---------- |
| `pattern-front-matter` | The file begins with front matter. | Delete it; a pattern is only a text. |
| `unexpected-file`, `invalid-value` | A file in `content/patterns/` is no pattern, or its name is none. | Name it `<name>.md`, with lowercase letters, digits, and `-`, or put it elsewhere. |

## Offer components in a plugin

A component is **declared**, never programmed: a name, the values that it takes, and its plain form. No code of the plugin runs for it, and it needs no capability. A [new project](extensions.md#start-a-project) has the component
`notice`, with its test. This adds `facts`, in Rust at the end of `Cargo.toml`:

<!-- component: rust Cargo.toml -->
```toml
[package.metadata.whispercms.components.facts]
description = "Time, servings, and difficulty of a recipe"
form = '''
<ul>
  <li>Time: {{ time }} minutes</li>
  {% if servings %}<li>Servings: {{ servings }}</li>{% endif %}
  <li>{{ difficulty }}</li>
</ul>
'''

[package.metadata.whispercms.components.facts.values]
time = { type = "integer", description = "Minutes", required = true, min = 1 }
servings = { type = "integer", min = 1, max = 100 }
difficulty = { type = "choice", values = ["easy", "medium", "hard"], default = "medium" }
```

And in AssemblyScript below `whispercms.components` in `package.json`, where the form is a list of lines:

<!-- component: assemblyscript package.json -->
```json
{
  "facts": {
    "description": "Time, servings, and difficulty of a recipe",
    "form": [
      "<ul>",
      "  <li>Time: {{ time }} minutes</li>",
      "  {% if servings %}<li>Servings: {{ servings }}</li>{% endif %}",
      "  <li>{{ difficulty }}</li>",
      "</ul>"
    ],
    "values": {
      "time": { "type": "integer", "description": "Minutes", "required": true, "min": 1 },
      "servings": { "type": "integer", "min": 1, "max": 100 },
      "difficulty": { "type": "choice", "values": ["easy", "medium", "hard"], "default": "medium" }
    }
  }
}
```

Authors write it as `<acme-hello-facts …>`: the `id` of the plugin with a `-` for the `/`, and the name. A test in `tests/facts.toml` shows it as an author would write it:

<!-- component: both tests/facts.toml -->
```toml
format = 1

[[test]]
name = "shows the facts of a recipe"
component = '<acme-hello-facts time="25" servings="4" />'
expect = { html = "<ul><li>Time: 25 minutes</li><li>Servings: 4</li><li>medium</li></ul>" }

[[test]]
name = "wants a time"
component = '<acme-hello-facts servings="4" />'
expect = { problems = ["missing-value"] }
```

```sh
whisper extension build
whisper extension test
```

`html` is what visitors get, without the white space between blocks. `problems` lists the [problems](#problems) that the use must have; without it, there may be none. Such a test has no steps. In it, `../pages/about.md` leads to `/about/`,
`../../media/a.png` to `/media/a.png`, and there are no patterns.

[Extensions](extensions.md#components) has every setting. A component with `inside = true` has something between its tags, and one with `inline = true` stands in a sentence. Changing a name, or a value that was not required to one that is,
breaks posts that use it: give the new one a name of its own, and leave the old one.

### The plain form

The plain form is what visitors get while no theme shows the component in its own way, and what feeds always have. So write it to make sense without any style.

| Write | It shows |
| ----- | -------- |
| HTML | Elements and attributes that [every site permits in its content](configuration.md#html-in-content), but no `id` and no comments. |
| `{{ time }}` | The value `time`; nothing if there is none. |
| `{{ on\|date("%-d %B %Y") }}` | A date in the time zone of the site, with the codes of [templates](templates.md). |
| `{{ inside }}` | What stands between the tags. |
| `{% if servings %} … {% else %} … {% endif %}` | One part or the other: whether the value is there, and not `false`. |
| `{% if kind == "warning" %} … {% elif kind != "note" %} … {% endif %}` | A `text` or a `choice` compared with a text. |

- With `inside = true`, every way through the form has `{{ inside }}` exactly once, so that no words of an author are lost. Without, it is nowhere.
- A condition stands around whole elements, never within a tag.
- In an attribute, `href` takes an `address`, and `src` a `media`, each alone: `href="{{ to }}"`. An attribute whose only value is missing is left out.
- Every value is used somewhere.

This is not the language of a theme's templates, only a small part of it: there are no loops and no other filters. `whisper extension build` names each mistake in the form with its line and column.

## Show a component in a theme

A theme shows components in their plain form without doing anything. To give one a look of its own, add a template with its tag as the name, `templates/components/acme-hello-notice.html`:

<!-- component: templates/components/acme-hello-notice.html -->
```jinja
<aside class="notice notice-{{ values.kind }}">
{{ inside }}
</aside>
```

It works in a theme and in a [child theme](child-themes.md), and has all of the language of [templates](templates.md), with your partials and assets. It gets these values and nothing of the page:

| Value | What it is |
| ----- | ---------- |
| `values` | What the author wrote, by name, with the defaults: numbers as numbers, `true` or `false`, dates for the filter `date`, and addresses ready for a link. One that was not given is missing. |
| `inside` | What stands between the tags, as HTML, in which other components already have the look of the theme. |
| `html` | The plain form, for a theme that only wants to put something around it. |

- **Show `inside`.** Otherwise the words of the author are lost.
- The theme's templates show this form wherever they show the `body` of an item. Feeds, excerpts, the search, and the [built-in pages](themes.md#the-built-in-pages) keep to the plain form.
- If the template fails, that component has its plain form, and the server logs `a template failed to render`. The same happens to the rest of a page once its forms have written 8 MiB.
- `whisper validate` gives the notice `component-form-not-used` for a template whose component no plugin of the site has. A theme for many sites can ignore it.
- Try it without a site: `whisper theme render . components/acme-hello-notice --context notice.toml`, with `values` and `inside` in the [file](templates.md).

## Coming from WordPress

| In WordPress | Here |
| ------------ | ---- |
| Shortcode, `[notice kind="warning"]…[/notice]` | a component, `<acme-hello-notice kind="warning">…</acme-hello-notice>` |
| `add_shortcode()` with a function | `components` in the settings of a plugin, without code |
| `shortcode_atts()` | the values with their types and defaults, which WhisperCMS checks |
| Block of a plugin | a component |
| Attributes of a block, `block.json` | the values |
| Inner blocks | `inside = true` |
| Blocks of WordPress itself, such as headings, lists, and images | Markdown |
| Dynamic block, such as the latest posts | not here: a component shows only what is written in the post. See [widgets](widgets.md), or a template of the theme |
| Synced pattern, or reusable block | a pattern |
| Pattern that is not synced | not here: copy the text |
| Style of a block in `theme.json`, or a template of the theme | `templates/components/<tag>.html` |

Unlike a shortcode, a component whose plugin is gone does not leave its tag in the text that visitors read.
