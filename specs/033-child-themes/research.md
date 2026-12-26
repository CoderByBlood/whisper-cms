# Research: Child Themes

Facts about the code were read on 2026-12-25 at `ac0aebf`. Nothing was measured for this plan; what must be is said at the end.

## R1. How a theme names its parent

**Decision**: a table in the child's `extension.toml`:

```toml
[parent]
id = "whispercms/default"
version = "^0.1"
```

Both keys are required. `version` is a range as in `host_interface`. The range type is shared, under a name that fits both uses.

**Rationale**: the manifest is signed, so nobody but the child's publisher can change the parent. A table leaves room for what later features need.

**Alternatives**: `parent = "whispercms/default@^0.1"` (a syntax of its own to parse and explain); a setting of the site (the pair would then not be what the child's author tested).

## R2. What a child's package has

**Decision**: `extension.toml`, `files.sha256`, `files.sha256.sig`, `templates/`, `assets/`. No `module.wasm`. The rule "every extension has a module" becomes "every extension without a parent has one, and none with a parent".

| In a child's manifest | |
| --------------------- | --- |
| `id`, `version`, `kind = "theme"`, `host_interface`, texts, `[parent]` | as for any theme |
| `template_language` | optional; must be the parent's |
| `[templates.offers]`, `[accepts]`, `[settings]`, `[defaults]` | allowed |
| `[capabilities.read-settings]` | allowed, and needed for settings of its own, as for any extension |
| `routes`, `events`, `emits`, `listens`, `endpoints`, `services`, every other capability, `templates.hierarchy` | refused, `child-with-code`, or as belonging to the parent |

`host_interface` stays required. It says which manifest and which template functions the package expects. `[parent]` and `[defaults]` come with host interface **0.3.10**, by the rule that `[templates]` followed with 0.3.9: a range that permits older hosts is refused with the line to write.

**Alternatives**: an empty module (needs a compiler, which FR-017 forbids, or one that `whisper` writes and nobody can read).

## R3. When and where the two become one

**Decision**: once, after both packages passed their own checks, in a new use case `application::themes::inherit`. It takes the parts of both, applies the rules of `domain::theme::inheritance`, compiles the resulting templates together, and gives a `ResolvedTheme` or problems. All of these use it: start, `whisper validate`, install, `extension build`, `validate`, and `test`, and `theme names`, `render`, `parts`, and `take`.

At a start the packages are read in the order of their names, in portions, so a parent can come before the child that needs it. So the manifest of the site's theme is read first, only to learn which package is its parent. That first reading decides only what is kept and prepared. Both packages then go through all checks like any other, and the parent's name is taken again from the checked manifest.

| | Start | `whisper validate`, install |
| --- | --- | --- |
| Active child and its parent | resolved; the parent's module is prepared and tried | resolved |
| Other children | checked alone, like other themes that do not show the site | each resolved with its parent |

**Rationale**: a request sees one theme with one set of compiled templates and one table of assets, exactly as today, so inheritance costs nothing then (FR-018). A site without a child reads one small manifest twice.

**Alternatives**: ask the child and then the parent at each lookup (slower, and partials that the parent includes would need it inside the engine); write a merged package to disk (nobody signed it).

## R4. Templates: names, and the parent's original

**Decision**: the templates of both are compiled together by name, the child's in place of the parent's. A child's template can reach the parent's by `parent:` before its name, in `extends` and in `include`:

```jinja
{% extends "parent:single" %}
{% block main %}{{ super() }}<p>Thank you for reading.</p>{% endblock %}
```

- A file name cannot contain `:`, so no file can have such a name.
- `parent:x` is the parent's own `x`, whether the child has an `x` or not. What that template names in turn is resolved as everywhere, so the child's partials apply in it too.
- The engine gets the parent's templates a second time, marked as originals, and compiles only those that a template of the child names. Others cannot cause a problem, and are not counted.
- Originals are never chosen by the hierarchy, offered, or listed.
- Circles are found by the check that exists.
- A child of a parent without that template gets `template-missing`, which is how a new parent that dropped it is noticed (US2).
- Only a child's files may write `parent:`. In a theme without a parent it is a missing template, and the help says why.

A child's layout without a block that a template of the parent fills is a problem that the check has today. It stands at the parent's file, because the fault shows there, and now names the child's file that caused it.

**Alternatives**: `{% extends "single" %}` in `single.html` meaning the parent's (WordPress habits do not suggest it, the same line means something else in another file, and a partial could not wrap its original); the publisher in the name, `whispercms/default:single` (long, and it breaks when a parent is renamed).

## R5. Assets

**Decision**: one table for the resolved theme: path → version, and the theme whose file it is. The address stays `/assets/<path>?v=<first 16 digits of the file's SHA-256>`, so it changes exactly when the file does (FR-009), and never tells whose file it is. A style sheet that names a picture by a relative address, without a version, gets the resolved file; such an address is revalidated each time, as today.

Two paths in the two themes that differ only in capitals are a problem at the child's file, `case-differs`, for templates too. Almost always the child meant to override, and the result would otherwise depend on how the author's disk treats capitals.

## R6. Offers, hierarchy, acceptance, routes

- **Offers**: the parent's, with the child's in place for the same template. The limit of 50 holds for the result.
- **Hierarchy**: whether the host chooses templates is a property of the code, so it is the parent's. The names are looked up in the resolved theme, without a change to `hierarchy::names`.
- **Acceptance**: rule by rule, what the child says counts, and otherwise the parent's. Today the domain type keeps only refusals. It gets what was said, `true` or `false`, so that a child can accept what its parent refuses. For a theme alone nothing changes.
- **Routes**: the parent's. Everything that asks for the active theme's routes, offers, or rules asks the resolved theme: addresses, hidden routes, content that names a template, and proposals.
- **Notices** such as `template-never-used` are made for the resolved theme and told for the child's files only.

## R7. Settings

**Decision**: a child's `[defaults]` is a third layer below the two files of the site. Its values are read by the parent's declarations with the code that reads a settings file, so types, rules, dates, near names, and messages are the same.

```text
settings.<environment>.toml  over  settings.toml  over  [defaults] of the child  over  default of the parent
```

- A required setting of the parent for which the child has a default needs no value from the site.
- A value that breaks a rule, or an unknown name, is a problem at its place in the child's manifest.
- Reports show the source `child` beside `own`, `shared`, `default`, and `none`.
- The defaults count only while that child is the site's theme. So the site's theme becomes known where settings are checked.
- Files stay at `settings/<publisher>/<name>/` of the theme that declares the setting.
- The child's own settings are resolved as those of any extension. Templates get both in `settings`, made once at the start. The parent's code gets only its own.
- A name that both declare is `setting-taken`, at the child's declaration.

**Alternatives**: the child repeats the declaration with another default (it could loosen the rules, and would go stale).

## R8. Whose code, whose name

**Decision**: the active theme has two names. The one of the **code** (the parent) is used for its state and quarantine, invocations, access, log lines, and metrics. The one of the **site's choice** (the child) is used in reports. An asset is read from the package of the theme whose file it is. A failure of a rendering names the template and its theme.

The answer's span gets `template_theme`. Development headers and the test runner get the same. Nothing is added to what visitors get.

## R9. When the pair does not fit

**Decision**: a child whose parent cannot be used is *refused*, as a package with a problem is, with one of these codes: `parent-not-installed`, `parent-refused`, `parent-not-a-theme`, `parent-version`, `own-parent`, `parent-has-parent`, or the codes of what no longer fits. The existing way of a refused theme then does the rest: the server starts, warns, and shows the built-in pages. The parent is loaded but shows nothing. `whisper validate` reports it in the child's package and at `site.theme`, there with the parent's name.

A fault of the pair is a fault of the child: a parent does not know its children, and stays usable by itself and by others.

## R10. Installing in an order that works

**Decision**:

| Installed is | The pair | Result |
| ------------ | -------- | ------ |
| A child | does not fit, or the parent is missing | Installed, with a notice saying what is still needed. `whisper validate` reports it as a problem until then |
| A parent, or a new version of it | an installed child does not fit | **Refused**, `child-does-not-fit`, with each problem. Nothing is written |

So the order "child first, then parent" always works when both have new versions, and no switch is needed. An owner who no longer wants the child deletes its folder first. The check reads the installed children, resolves each with the offered parent, and happens before the first file is written. `whisper theme add` installs through the same use case and refuses alike.

**Alternatives**: a warning only (written before it is read, and FR-026 asks for the reverse); a switch to go ahead (one more thing to know, for something that the order already solves).

## R11. The project of a child

**Decision**: the project is a folder with `extension.toml` written by hand, `templates/`, `assets/`, `tests/`, `README.md`, and `.gitignore`. `whisper extension build` recognises it by `extension.toml` with `[parent]`, checks the pair, and copies the three into `package/` with the manifest byte for byte. Then seal, sign, validate, and install as for any package. No tool but `whisper` is started.

- `whisper extension new FOLDER --id … --parent whispercms/default` writes it. `--parent` takes the place of `--language`, `--kind`, and `--sdk`.
- `whisper theme parts [PROJECT]` lists what can be overridden. `whisper theme take FILE… [--project]` copies files of the parent into the project, and never overwrites.

**Alternatives**: the project is the package (tests and notes would be files of the package, which are refused).

## R12. Where the authors' commands find the parent

**Decision**, first match counts, and the report says which it was:

1. the package folder in `--parent`;
2. the theme installed in the site of `--site`, or else of this computer's settings, if there are any;
3. the default theme that `whisper` holds, if that is the parent.

Without any, `new`, `build`, `test`, `parts`, and `take` refuse with `parent-not-found`. `extension validate` checks what it can, says what it could not check, and ends with the same reason and not with success (FR-025). For a check without the parent, missing templates and assets are left out, as the parent may have them.

The built package holds nothing of the parent, so which one was found changes only what is checked.

## R13. The default theme as a parent

Read for this plan: the footer is a partial, so it can be overridden today. Two wishes that the spec names are not easy:

- **Colours**: `layout.html` has no place for another style sheet. A child would have to copy all of `site.css` for one line, and would miss every later repair of it.
- **A logo**: the site's name in the header is in no block.

**Decision**: `layout.html` gets two blocks, `head` before `</head>`, empty, and `brand` around the site's name. Pages stay the same, byte for byte. It is done in the starter, which is the theme's only source.

**Consequence**: the package changes, so the project's owner must sign it again, once. Without it the feature works, but the guide's example for colours would be a copy of the whole style sheet.

## R14. Speed

Nothing is added to a request but at most one lookup of a template's theme for its span. The present benchmarks watch this. At a start with a child, the parent's templates are compiled alone, as part of its own check, and then together with the child's. **Not measured**: whether that stays below 10 % (SC-005). It is among the first tasks. If it does not, the check of the pair can replace the one alone at a start, which is a change of code, not of the bound.
