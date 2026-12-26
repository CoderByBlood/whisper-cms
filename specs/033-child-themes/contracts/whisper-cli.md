# Contract: Command Line

All of these work without network and without the tools of a programming language. Reports in JSON follow the schemas in `docs/schemas/`.

## Finding the parent

`--parent FOLDER`, else the site of `--site` or of this computer's settings, else the default theme in `whisper`. The report says which. Without any: `parent-not-found`, status 66.

## `whisper extension new FOLDER --id PUBLISHER/NAME --parent PARENT [--site DIR]`

`PARENT` is a package folder, or the name of a theme that is installed or is the default theme. Not together with `--language`, `--kind`, or `--sdk`; one of `--language` and `--parent` is required. Writes `extension.toml` with the parent and `^<its version>`, `tests/pages.toml` with a small site, `README.md`, and `.gitignore`. The project builds and its tests pass unchanged. A parent that has a parent is refused.

## `whisper theme parts [PROJECT] [--parent FOLDER] [--site DIR] [--format human|json]`

Every template, asset, and setting of the resolved theme, one a line, with one of:

| State | Meaning |
| ----- | ------- |
| `inherited` | The parent's |
| `overridden` | The child's, in place of the parent's |
| `added` | Only the child's |

## `whisper theme take FILE… [--project PROJECT] [--parent FOLDER] [--site DIR]`

Copies files of the parent, such as `templates/parts/footer.html`, into the project. All or none.

| Case | Result | Status |
| ---- | ------ | ------ |
| The parent has it, the project does not | copied | 0 |
| The project has it | `already-there`; nothing written | 1 |
| The project is not a child theme | `not-a-child`; nothing written | 65 |
| The parent does not have it | `not-in-parent`, with the closest name; nothing written | 1 |

## `whisper extension build | test | validate`

Take `--parent` and `--site`. For a child, `build` starts no other program. `validate` lists what the child overrides and adds, in JSON as `parent`, `overrides`, and `adds`. Without the parent it reports what it checked, then `parent-not-found`, status 66.

A test file accepts `expect.theme = "acme/harbour"`: the theme that the page's template must be from.

## `whisper extension install`, `whisper theme add`

| Case | Result | Status |
| ---- | ------ | ------ |
| A child without a parent that fits | Installed, with the notice `parent-needed` | 0 |
| A theme with which an installed child does not fit | `child-does-not-fit`, with each problem and the way out: install a child that fits first, or delete it; nothing written | 1 |

## `whisper validate`, `serve`, `theme names`, `theme render`

`validate` lists for each child its parent, both versions, and the files that it overrides and adds. The start report has the child, `parent` with its name and version, and the source `child` for settings. `theme names` tells for each template that is there which theme it is from. `theme render` takes `--parent`.
