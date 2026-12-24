# Data Model: Extension Configuration

Everything is read once at the start and never changes. Nothing is stored but the files in Git.

## `domain::setting` (new)

| Type | Fields | Rules |
|------|--------|-------|
| `SettingName` | a `FieldName` | 1 to 64 small letters, digits, `_`; a letter first |
| `SettingType` | the nine types shared with `FieldType`, and `Color` | no `reference` |
| `ContentDate` | an instant (feature 09) | made only from a date and time in UTC (`ContentDate::parse`); written with `Z` |
| `Color` | the text, in small letters, 6 or 8 digits | made only from `#` and 3, 4, 6, or 8 hexadecimal digits |
| `SettingAddress` | an `https` address, or a path on the site | a path begins with one `/`, as `SitePath` |
| `SettingDeclaration` | name, label, description, `required`, `Shape` | label 1 to 200 characters, description at most 500, each on one line |
| `Shape` | `Single { type, rules, list, default }`, or `Group { fields, counts, default }` | rules are those of its type in contracts/configuration.md; counts of lists and groups at most 1,000, the fewest not above the most; `required` and a default exclude each other; a default keeps every rule |
| `GroupField` | as `SettingDeclaration`, with `Single` only | so a group in a group cannot be written |
| `SettingDeclarations` | in the manifest's order | at most 100, the fields of groups counted; names are unique |
| `SettingValue` | a single value, a list, or entries of a group | made only by checking against a declaration |
| `Settings` | the values of one extension in one environment, each as JSON and all as a template's `Value` | at most 64 KiB; `Debug` shows names only |
| `SettingsPlace` | extension and `Option<EnvironmentName>` | gives the path, and reads one; both ways are inverse |

`SettingDeclaration::check(value) -> Result<SettingValue, SettingProblem>` is the only way to a value. A `SettingProblem` has the entry and field of a group, and what is expected, but no value.

## Which value applies

| Environment's file | Shared file | Default | Result |
|--------------------|-------------|---------|--------|
| a value | anything | anything | that value |
| — | a value | anything | the shared value |
| — | — | there is one | the default |
| — | — | — | none; a problem if it is `required` |

An empty list, and a group without entries, is no value at its place: the next one applies. A field of an entry that has no value gets the field's default.

## Changed types of `domain`

| Type | Change |
|------|--------|
| `Capability` | `ReadSettings`, `read-settings`; plugins and themes |
| `HostCall`, `Phase` | `SettingsRead`; allowed wherever `LogWrite` is |
| `Manifest`, `project::{Built, Settings}`, `compose` | `settings: SettingDeclarations` |
| `Access` | `settings: Option<Arc<Settings>>`, only with the capability |
| `ThemeAnswer::context` | takes `settings`, as it takes `site` |
| `trial::Trial` | `settings: GivenSettings` and `refused_settings`, those of the whole file merged in when it is read; `settle` gives the `Settings`, or `Unsettled` with every `RefusedSetting` and difference |

## `application::extensions::settings` (new)

| Item | Purpose |
|------|---------|
| `declarations(node)` | reads the table `settings` of a manifest, or what a project declares |
| `SettingsFiles` | the files below `settings/`: those of an extension, those of extensions that are not installed, and those that are none |
| `check_settings(declarations, files, environments, site)` | `CheckedSettings`: for each environment its `Settings` or problems, and which settings have a value of their own there |

## The settings of an extension at the start

1. The package passed its check, and the grant was decided.
2. Its shared file and those of all environments are read and checked.
3. The server's environment has problems: the extension is refused, with all of them. Only others have: a warning, and it goes on.
4. `Access` gets the values if the capability is granted.
5. The module is prepared, and `start` runs. It can read them already.
