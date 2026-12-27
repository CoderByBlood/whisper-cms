# CLI Contract: Content Rendering Pipeline

## `whisper validate` and `whisper rebuild-index` (changed)

Each problem has the item's file, line, and column, and a help text. Text of the body is never shown.

| Code | Example message | Example help |
| ---- | --------------- | ------------ |
| `unknown-link` | the link names no item of the site | check the path; it starts from this file's folder |
| `unknown-link` | the link differs from `content/pages/About.md` in capitals | write it as the file is named |
| `bad-link` | the address is a relative path that is neither a content file nor in `media/` | link to the item's `.md` file, or write the whole address, starting with `/` |
| `bad-link` | the address does not start with `https:`, `http:`, `mailto:`, or `tel:` | … |
| `insecure-address` | the address must not use `http://` for what the page loads by itself | use `https://`, or add the file to `media/` |
| `credential-in-address` | as for other addresses | |
| `html-not-permitted` | `<iframe>` is not permitted | remove it, or permit it in `[html.elements]` of `site.toml` |
| `html-not-permitted` | `<script>` is never permitted; the attribute `onclick` is never permitted | remove it |
| `html-not-permitted` | the attribute `class`, or its value, is not permitted here | remove it, or permit it in `[html]` of `site.toml` |
| `html-not-permitted` | an element that HTML does not have, such as `<svg>` | to show it as text, write it between backticks, or write `&lt;` for `<` |
| `missing-alt` | the picture has no text (feature 37) | write what it shows, or `<img src="…" alt="">` if it tells a reader nothing |
| `unknown-media` | there is no such file in `media/` (feature 37) | add the file, or check the path |
| `unknown-library` | `site.toml` names no library `photos` (feature 37) | name it in `site.toml` |
| `too-complex` | the body has more than 100 elements inside each other | … |
| `reserved-address` | `/media/about/` is below the address of the site's media | change the slug |
| `invalid-value` | `site.toml`: `html.elements.script` can never be permitted: it runs script | remove it |

At most 50 problems are listed a file, as before. Exit statuses are unchanged.

## `site.toml`: `[html]` (new, optional)

| Setting | Type | Default | Allowed values |
| ------- | ---- | ------- | -------------- |
| `html.attributes` | array of strings | — | Attributes permitted on every permitted element. |
| `html.elements.<name>` | array of strings | — | The attributes of an element: a new one, or more for a built-in one. |

## `whisper content render ITEM [--at MOMENT] [--format human|json]` (new)

`ITEM` is the item's path under `content/`, without `.md`, such as `posts/2026/hello`.

```text
$ whisper content render pages/about
<h2 id="team">Team</h2>
<p>Write to <a href="/2026/12/17/hello/">us</a>.</p>
```

JSON follows `docs/schemas/content-render.schema.json`:

```json
{"outcome": "rendered", "commit": "…", "moment": "2026-12-19T00:00:00Z", "item": "pages/about",
 "html": "<h2 id=\"team\">…", "outline": [{"level": 2, "text": "Team", "anchor": "team"}]}
```

Exit statuses are those of `whisper content list`; an item that does not exist and one over a limit
are 65, with `not_found` and `too_complex`.
