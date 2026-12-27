# Contract: Manifest, Settings, and Site

## A child's `extension.toml`

```toml
schema = 1
id = "acme/harbour"
version = "0.1.0"
kind = "theme"
host_interface = "^0.3.10"

[parent]
id = "whispercms/default"
version = "^0.1"

[defaults]                      # of settings that the parent declares
accent = "#7a1f3d"

[templates.offers.wide]         # optional, as for any theme
name = "Wide page"
kinds = ["page"]

[accepts]                       # optional; what is left out is as the parent says
scripts = false
```

| Case | Problem |
| ---- | ------- |
| `[parent]` without `id` or `version`, or with a wrong one | `missing-setting`, `invalid-value` |
| `[parent]` or `[defaults]` in a plugin; `[defaults]` without `[parent]` | `not-a-child` |
| `host_interface` permits hosts before 0.3.10 | `incompatible-host`, with the line to write |
| The theme names itself | `own-parent` |
| `module.wasm`, `routes`, `events`, `emits`, `listens`, `endpoints`, `services`, `[discovery]` (since feature 38), or a capability other than `read-settings` | `child-with-code`, one for each, with what to do instead |
| `templates.hierarchy` | `child-with-code`: the parent's code decides it |
| No `[parent]` and no module | `missing-file`, as before |

## The pair

| Case | Problem | Place |
| ---- | ------- | ----- |
| The parent is not installed | `parent-not-installed` | child, `parent.id` |
| It is refused itself | `parent-refused`, with its first reason | child, `parent.id` |
| It is a plugin | `parent-not-a-theme` | child, `parent.id` |
| It has a parent | `parent-has-parent`, with all three names | child, `parent.id` |
| Its version is outside the range | `parent-version`, with both | child, `parent.version` |
| Another template language | `template-language` | child, `template_language` |
| Paths that differ only in capitals | `case-differs` | child's file |
| A default that the parent does not declare, or that breaks its rule | those of a settings file | child, `defaults.<name>` |
| A setting that both declare | `setting-taken` | child, `settings.<name>` |
| A template, block, or asset that is not in the resolved theme | the present codes | the file with the mistake; the help names the child's file that caused it |
| Too many files, bytes, templates, offers, or settings together | the present codes | child's folder |

## The site

`site.theme` names the child. Nothing names the parent. `whisper validate` reports a pair that does not fit at `site.theme` as `theme-refused`, with the parent's name.

Settings stay in `settings/<publisher>/<name>/settings[.<environment>].toml` of the theme that declares them. Order: environment, shared, child's default, parent's default.

The policy trusts both publishers and grants the parent what it requires. A child needs a grant only for `read-settings`.
