# Data Model: Template Engine

## TemplateLanguage (domain)

`jinja`; other languages may be added later. Read from `extension.toml` `template_language`. Rules (research R16): required when a theme has a template;
refused in a plugin (`template-language`); an unknown name is refused, listing `TemplateLanguage::ALL`.

## TemplateName (domain)

The path of a template below `templates/`, without `.html`, with `/` between parts: as `PackagePath` allows (at most 8 parts, 200
bytes). A file in `templates/` whose name does not end in `.html` is `template-not-html`.

## Value and CleanedHtml (domain)

| Variant | Holds | Notes |
| --- | --- | --- |
| `Text` | UTF-8 text | dates are RFC 3339 text |
| `Integer` | i64 | |
| `Decimal` | finite f64 | shown in Rust's shortest form that reads back the same, `.` as point |
| `Bool` | true or false | |
| `List` | values in order | |
| `Fields` | named values, sorted by name | loops go in name order |
| `Html` | `CleanedHtml` | only from `RenderedContent`; never from JSON |

Missing is the absence of a field (research R5).

## Compiled templates (adapter-templates)

Per theme: a minijinja environment holding every template as the guard rewrote it; for each template, the offsets of the guard's
insertions (to map positions back), its layout and partials, and its blocks with the escaping state of each. Made once per check;
kept in `LoadedExtension::templates` for loaded themes. Immutable.

## TemplateLimits (domain)

`TEMPLATE` 1 MiB, `TEMPLATES` 1,000, `NESTING` 64, `DEPTH` 32 (checked at compile time), `OUTPUT` 8 MiB, `WORK` 2,000,000 fuel, `RANGE` 10,000 (research R6).

## TemplateProblem (application)

Code, file, line and column (from 1, in characters), message, help. Converts into the `Problem` of package checks.

## RenderFailure (domain)

Reason (`too-large`, `too-much-work`, `wrong-kind`, `no-template`), template, line, column. Never holds a context value.

## States of escaping (adapter-templates)

Text, RCDATA, raw text (refused), comment (refused), tag, attribute name, before value, value (double, single, unquoted: refused) ×
kind (plain, URL at start, URL after start, srcset, event or style: refused). Each output gets the escaper of its state (research R3).
