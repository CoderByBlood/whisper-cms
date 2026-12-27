# Contract: Template Languages

What a template may contain, as of this feature; what later features added is noted, and the full list is in
[the guide](../../../docs/guide/templates.md#the-language). This feature offers `jinja`. Anything that is not permitted is a problem when the
theme is checked: `template-syntax`, `template-unknown-tag`, or `template-unsafe-output`.

## `jinja`

**Delimiters**:

- `{{ … }}` outputs a value, `{% … %}` is a tag, and `{# … #}` is a comment.
- A `-` next to a delimiter (`{{-`, `-%}`) trims the whitespace on that side.

**Expressions**:

- Literals: strings in `"` or `'`, integers, decimals, `true`, `false`, `none`; lists `[a, b]` and maps `{"a": b}`, which are used
  for `with`.
- Lookups: `a.b`, `a["b"]`, `a[0]`, `a[-1]`, `a[key]`.
- Comparisons: `==`, `!=`, `<`, `<=`, `>`, `>=`; `and`, `or`, `not`, `in`, `not in`.
- Joining: `a ~ b` joins text.
- Shown values: text as it is, numbers in decimal, booleans as `True` and `False` (as in Jinja), and a missing value as nothing.
- Filters `x|f`, `x|f(a)`, and tests `x is t`, `x is not t`, from the table of research R11. Later features added filters, such as `css`; the guide has them all.
- Calls: only `range(n)`, `range(a, b)`, `super()`, and `loop.cycle(a, b)`; since feature 25 also `asset("…")`, and since feature 34
  (AD-140) `loop(…)` in a loop that ends in `recursive`.

**Tags**:

| Tag | Meaning |
| --- | --- |
| `{% if c %}…{% elif c %}…{% else %}…{% endif %}` | condition |
| `{% for x in xs %}…{% else %}…{% endfor %}`, `{% for x in xs if c %}`, `{% for k, v in fields\|items %}` | loop, with an else for none; it offers `loop.index`, `index0`, `first`, `last`, and `length` (not `previtem` or `nextitem`) |
| `{% include "name" %}` | a partial, with the current context |
| `{% with a = e, b = e %}…{% endwith %}` | names for values, for example around an include |
| `{% set x = e %}` | a name for a value |
| `{% extends "name" %}` | the layout, first in a template; text outside blocks must be whitespace |
| `{% block name %}…{% endblock %}` | a block; `{{ super() }}` shows the layout's content of it |
| `{% raw %}…{% endraw %}` | text as written |

**Refused**:

- tags: `macro`, `call`, `import`, `from`, `filter`, `autoescape`, `do`, `break`, `continue`, and `set` blocks;
- names that aren't literal strings in `include` and `extends` (since feature 33 such a name may begin with `parent:`, AD-137), and `include … ignore missing`;
- method calls, `safe`, and every name starting with `__`.

## Escaping

Every output is escaped for its place (research R3). An output in a place where no escaper is allowed is `template-unsafe-place`.
`escape` and `e` are accepted and do nothing.
