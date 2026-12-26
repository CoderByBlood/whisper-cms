# Contract: Host Interface 0.3.10 and Templates

New in 0.3.10 are only `[parent]` and `[defaults]` in the manifest. No function, export, or message changes, and the SDKs need no change. Modules for `^0.3` work as before.

## In templates of a child

| Written | Means |
| ------- | ----- |
| `{% include "parts/footer" %}`, `{% extends "layout" %}` | The resolved theme's: the child's if it has one, else the parent's. The same in the parent's templates |
| `{% extends "parent:single" %}`, `{% include "parent:parts/footer" %}` | The parent's own, whatever the child has. What it names in turn is the resolved theme's |
| `asset("logo.svg")` | The address of the resolved theme's file |
| `settings.accent` | A setting of either theme |

`parent:` is allowed in every template of a child, for every template of the parent, HTML with HTML and XML with XML. In any other theme it is `template-missing`.

## What the parent's code sees

What it sees without a child. It is told neither that there is one nor its name. Its settings have the child's defaults where the site gives none.
