# Contract: Manifest, Settings Files, Policy, Reports, and Templates

## Manifest

```toml
[capabilities.read-settings]
need = "required"

[settings.currency]
type = "choice"
values = ["EUR", "USD"]
label = "Currency"
description = "The currency of all prices."
required = true

[settings.days]
type = "integer"
min = 1
max = 90
default = 14

[settings.rates]
type = "group"
description = "What sending costs."
max_count = 50

[settings.rates.fields.country]
type = "text"
max_length = 2
required = true

[settings.rates.fields.price]
type = "decimal"
min = 0
default = 4.5
```

| Setting | For | Meaning |
|---------|-----|---------|
| `type` | all | `text`, `long_text`, `integer`, `decimal`, `boolean`, `date`, `choice`, `color`, `address`, `media`, or `group`; needed |
| `label`, `description` | all | for people |
| `required`, `default` | all | one of them at most. A default of a group is an array of tables |
| `list` | all but `group` | the value is a list |
| `min_count`, `max_count` | lists and groups | at most 1,000 |
| `min`, `max` | `integer`, `decimal`, `date` | a date in UTC |
| `min_length`, `max_length` | `text`, `long_text` | at most 10,000 |
| `values` | `choice`, needed there | 1 to 100 |
| `fields` | `group`, needed there | declared in the same way; no group among them |

The types of custom fields take what these take, with one difference: an `address` may also be a path on the site that begins with one `/`. A `date` is, as there, a date and time in UTC, such as `2026-12-24T08:00:00Z`, here and in settings files; a local time, a day alone, or another offset is `invalid-value`, with UTC as the help. In a manifest and in settings files it is TOML's date-time without quotes; in a project's declarations it is a text, and the build writes the date-time. Templates show it in the site's time zone with the filter `date`. A `color` is `#rgb`, `#rgba`, `#rrggbb`, or `#rrggbbaa`.

Problems, each at its place: the codes that `site.toml` has for a field (`unknown-setting`, `wrong-type`, `invalid-value`, `missing-setting`); `too-many-settings` for more than 100, fields of groups counted; `capability-not-requested` for `settings` without `read-settings`, and the one for the reverse.

## Settings files

`settings/acme/shop/settings.toml`, for every environment:

```toml
schema = 1

[settings]
currency = "EUR"

[[settings.rates]]
country = "AT"

[[settings.rates]]
country = "DE"
price = 6.9
```

`settings/acme/shop/settings.staging.toml`, only what differs in `staging`:

```toml
schema = 1

[settings]
days = 1
```

Each value replaces the one below it as a whole. A file has at most 1 MiB, and the values of an extension 64 KiB as JSON.

| What | Code | Validate, install | Start |
|------|------|-------------------|-------|
| a mistake in the shared file, or that of the server's environment; a needed value that is missing there; more than 64 KiB | as above; `settings-too-large` | problem | the extension is not loaded |
| the same for another environment | the same | problem | warning |
| a file for an environment that the site does not have | `unknown-environment` | problem | warning |
| anything else below `settings/` | `unexpected-file` | problem | warning |
| values for an extension that declares none | `unknown-setting` | problem | the extension is not loaded |
| files for an extension that is not installed | `settings-not-installed` | notice | notice |

A problem in a group is at `rates[2].price`, counted from 1. An unknown name gets the nearest one as help. Messages never have a value from a settings file. The help of `unexpected-file` names files that tools leave behind, such as `.DS_Store`. `install` never fails because of them.

## Policy

```toml
[grants."acme/shop"]
capabilities = ["read-settings"]
```

`read-settings` allows: *read the settings that you give this extension in `settings/acme/shop/`*. In `policy/signers.toml`, `settings/acme/shop/*` permits the settings of one extension, and `settings/*/settings.staging.toml` those of all extensions for `staging`.

## Reports

`validate`, `install`, and `serve` list each setting in the manifest's order: name, type, rules, description, and whether it is needed or its default. With a site, also where its value comes from in each environment: `shared`, `own`, `default`, or `none`, never the value. For each needed one without a value, `validate` and `install` show the file and the lines to add, with a placeholder of the right type. `install` over an older version names what no longer fits, is missing, or is no longer read. The section ends with: *Everybody who can read the site's repository can read settings. Keep passwords and keys in the secrets store.*

In JSON: `settings` in `extension-report.schema.json`, and `extensions.settings` in `serve.schema.json`.

## Templates

Templates of a theme with the grant have `settings`: `{{ settings.columns }}`, `{% for rate in settings.rates %}`. A value of that name that the handler gives comes first.

The new filter `css` is the only way to a value in `<style>` and in `style="…"`, and must be the last one there:

```html
<style>:root { --accent: {{ settings.accent|css }}; --columns: {{ settings.columns|css }} }</style>
```

It writes a `color` or a number, and nothing for a missing value. Any other value stops the rendering (`wrong-kind`). Elsewhere it does the same, and the output is escaped as usual. `template-unsafe-place` in these places now names the filter as help.

## Telemetry

Nothing new is counted: a refusal is `denied` for `read-settings`, and an extension that is not loaded is counted with its reason, as before. The span of loading has the number of settings. No value, and no text from a settings file but names, is in any log, metric, or trace.
