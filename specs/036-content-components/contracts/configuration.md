# Contract: Content, Patterns, and Manifests

## In a body

```markdown
<acme-shop-notice kind="warning">

Do not **shake** the tin.

</acme-shop-notice>

<acme-shop-facts time="10" servings="4" difficulty="easy" />

Press <acme-shop-key>K</acme-shop-key> to go on.

<use-pattern name="letters" />
```

- A component for blocks stands on its own, with empty lines around it and around its inside. One with `inline = true` stands in a sentence or on its own.
- Names of tags and values may have capitals. Values need quotes if they have spaces or one of `"'=<>` and the backtick.
- A `text` or a `choice` with line breaks is read as one line. A tag whose `>` starts a line is a quotation, as Markdown has it.
- `/>` ends a single tag. A component without an inside may also be written with an end tag and nothing between.

## Patterns

`content/patterns/<name>.md`: a body without front matter. The name is a slug.

## Problems of uses

Errors of `whisper validate`, at the line and column of the tag. They never keep a commit from being indexed or a server from starting.

| Code | When |
| ---- | ---- |
| `unknown-component` | The plugin is there and has components, but not this one; with the nearest |
| `component-taken` | Two plugins of the site have this tag; with both |
| `unknown-value` | A value that is not declared, with the nearest; or one given twice |
| `invalid-component-value` | The wrong type, out of its limits, not in the list, or an address that breaks the rules of links; with what is allowed |
| `missing-value` | A required value is not there |
| `misplaced-component` | Not closed, closed in another order, an end without a beginning, an inside where none may be, or a component for blocks in a sentence. One that is not closed and one that is not opened are two mistakes |
| `unknown-pattern` | No such pattern, with the nearest; or a `use-pattern` without a name |
| `pattern-loop` | It shows itself; with the way. Told in each pattern of the way, and where an item uses one |
| `too-many-components` | A bound: 16 components deep, 4 patterns deep, 1,000 uses, 1 MiB added, or a limit of bodies that the whole breaks |

Errors that refuse a commit, as they do for bodies: what refuses an item's body too, `pattern-front-matter`, and a file in `content/patterns/` that is no `<name>.md`. Files whose names start with a dot are passed over. Mistakes with components within a pattern are errors as in an item, and refuse nothing.

| Notice | When |
| ------ | ---- |
| `missing-component` | No sound, trusted plugin of the site has it: once for each component, with the number of items, the first 10 places, why if a plugin was refused, and the nearest name |
| `inside-not-formatted` | The inside begins without an empty line and has text |
| `unused-pattern` | Nothing shows it |
| `component-form-not-used` | A template of the site's theme shows a component that the site does not have ([forms of themes](host-interface.md)) |

## `extension.toml` of a plugin

```toml
host_interface = "^0.3.13"

[components.facts]
description = "Time, servings, and difficulty of a recipe"
form = '''
<ul>
  <li>Time: {{ time }} minutes</li>
  {% if servings %}<li>Servings: {{ servings }}</li>{% endif %}
</ul>
'''

[components.facts.values.time]
type = "integer"
description = "Minutes"
required = true
min = 1
```

| Key of `[components.<name>]` | Type | Default |
| ---- | ---- | ------- |
| `description` | text, at most 500 characters | required |
| `form` | text, at most 4 KiB | required |
| `inside` | boolean | `false` |
| `inline` | boolean | `false` |

| Key of `[components.<name>.values.<value>]` | For |
| ---- | --- |
| `type`: `text`, `integer`, `decimal`, `boolean`, `choice`, `date`, `address`, `media` | all, required |
| `description`, `required`, `default` | all; the default of an `address` is a full `https` one or begins with `/`, that of a `media` is an `https` one |
| `min_length`, `max_length` | `text` |
| `min`, `max` | `integer`, `decimal`, `date` |
| `values` | `choice`, required |

`inside` is no name of a value. At most 32 components with 32 values each. No capability and no grant is needed. In a theme it is an error.

## The plain form

| Written | Meaning |
| ------- | ------- |
| HTML | Elements and attributes that a body may have on every site; no `id`; comments are refused |
| `{{ name }}` | The value, as text; nothing if there is none |
| `{{ name\|date("%-d %B %Y") }}` | A date in the site's time zone, with the codes of templates |
| `{{ inside }}` | The inside |
| `{% if name %}`, `{% if name == "text" %}`, `!=`; `{% elif … %}`, `{% else %}`, `{% endif %}` | Between whole elements. A value alone: it is there, and not `false` |

- `{{ inside }}` is there exactly once on every way through if `inside = true`, else never. For blocks it is not in `p`, a heading, or another element for text.
- With `inline = true`, only elements for text.
- A value in an attribute: `href` takes an `address`, `src` a `media`, each as the whole. Attributes with limited values take none. An attribute whose only value is missing or `false` is left out.
- An image without its `src` shows its `alt` instead, and a link without its `href` shows what is in it, as in a body.
- Unknown names, values never used, and comparisons with a text that a `choice` does not have are errors. Only a `text` or a `choice` can be compared, and a `boolean` is not shown as text.
- Entries, rows, and cells stand only in their list or table, and blocks not in an element for text, so that a browser reads the form as it is written. At most 32 elements and conditions stand inside each other.
- `&` begins one of `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&nbsp;`, or a number such as `&#160;`. Other characters are written as they are.
- An address in the form itself begins with `/` or with a scheme that a body may use.

Mistakes have the code `component-form`, with the line and column within the form.
