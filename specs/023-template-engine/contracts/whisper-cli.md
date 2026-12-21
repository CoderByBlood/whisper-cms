# Contract: Command Line

Exit statuses of existing commands do not change. JSON schemas in `docs/schemas/` are extended.

## `whisper extension validate`, `install`, `validate`, and `serve`

A theme's template problems are problems of the package, with their codes (research R10), file, line, and column, shown
as every other problem is:

```text
error[template-unsafe-place]: a value cannot be put inside `<script>`
  --> extensions/acme/plain/templates/post.html:12:18
  = help: put the value in a `data-` attribute of an element and read it from there
```

The report of `extension validate` and `install` names the language and the templates, after the line of the files:

```text
templates  jinja, 14 templates
```

JSON: `templates: { language, names: [...] }`, with the names in order, or `null` for a package without templates. The
names are those of the package's files in `templates/`, all of which compiled. `whisper serve` tells of a refused theme
as of any refused package: a warning with its first problem's code, and the site is served without it.

## `whisper theme render`

```text
whisper theme render <FOLDER> <TEMPLATE> [--context FILE] [--time-zone ZONE] [--format human|json]
```

| Outcome | Standard output | Standard error | Exit |
| --- | --- | --- | --- |
| Rendered | the HTML (`human`), or `{"outcome": "rendered", "html": "…"}` (`json`) | nothing | 0 |
| Problems in the theme or context | nothing (`human`), or `{"outcome": "refused", reason, message, files}` (`json`), as other reports give problems | the problems (`human`) | 1 |
| Rendering failed | nothing (`human`), or `{"outcome": "failed", "failure": {reason, template, line, column}}` (`json`) | the failure (`human`) | 1 |
| The folder or the context file cannot be read | nothing (`human`), or `refused` with `not-found` or `unreadable` (`json`) | the error (`human`) | 66 |
| Usage, an unknown time zone, or a name that is no template's | — | clap's message | 2 |

Every JSON report also has `"format": 1`. Nothing is written; the module is not run; an unsigned folder is accepted. `$html`
values are cleaned as content bodies are, with the built-in list of permitted HTML, and their links kept as written. In a JSON
context, `null` fields are left out, and problems other than syntax have no line. Schema: `docs/schemas/theme-render.schema.json`.
