# Contract: What Theme Authors See

No new problem code. New reasons, each with its line and column:

| Code | When | What to do |
| --- | --- | --- |
| `template-branches` | the name of an attribute depends on an `if`, a loop, a `with`, or a block | write the whole name in each branch |
| `template-unsafe-place` | a `:` or a character reference comes after a value that begins an address | give the whole address as one value, or write the scheme in the template |
| `template-unsafe-place` | a value after a scheme that is not permitted | use `http:`, `https:`, `mailto:`, or `tel:` |
| `template-unsafe-place` | a value in a `<meta>` that is or can be a refresh | let the handler answer with a redirect |
| `template-unsafe-place` | a value in an attribute that HTMX runs | put it in a hidden field that `hx-include` names, or in the address; for `hx-sse` and `hx-ws`, write `sse-connect` and `ws-connect` |
| `template-unsafe-place` | a value after something that browsers read in different ways, inside `<svg>`, `<math>`, `<select>`, or `<frameset>` | the message names the cause and its line: write `<title></title>` instead of `<title/>`, leave out CDATA, write no `<` in the element |
| `template-unsafe-place` | a value right after `<` or a part of an end tag in `<title>` or `<textarea>` | write the end tag in one piece, and `&lt;` for any other `<` before a value |
| `template-unsafe-place` | a value right after `&` or a part of a character reference that begins an address | give the whole address as one value, or write `&amp;` |
| `template-unsafe-place` | a block of the layout inside another block, in another place than the layout shows it | use it in the same place, or give it another name |
| `template-unsafe-place` | a partial in a `<select>`, or after a drawing whose elements are not closed in order, that browsers may read in different ways there | move the include out |
| `template-unsafe-place` | `super()` where the layout's block is not of the same place | write `{{ super() }}` where the block is in the same place as in the layout |

What stays possible:

```jinja
<option value="a"{% if chosen %} selected{% endif %}>
<div {% if wide %}class="wide"{% endif %} id="main">
<a href="{{ url }}#comments">, <a href="{{ url }}&amp;page=2">, <a href="https://{{ host }}/">
<svg viewBox="0 0 8 8"><title>{{ name }}</title><path d="M0 0h8v8z"/></svg>
<button hx-get="{{ next }}" hx-trigger="click" hx-target="#list">
```

## A start after an update

- Text: `index       built for this version, 120 posts, 8 pages`
- JSON: `"index": "renewed"`
- Commands that need the index and do not build it end as for an index of another commit, and name both versions.

## Settings

`[html]` in `site.toml` refuses the attributes of HTMX that hold code, as it refuses `onclick`.
