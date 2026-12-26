# Contract: Library

| Item | Behaviour |
| ---- | --------- |
| `domain::theme::inheritance::merge(child, parent) -> Merged` | Pure and total. The child's value for a key of both, with the origin of each. Independent of the order of the input |
| `Offers::over`, `AcceptanceRules::over` | Pure. `over` an empty value changes nothing |
| `application::themes::inherit(engine, child: &Parts, parent: &Parts) -> Result<ResolvedTheme, Unfit>` | The rules of the data model, in their order. The same input gives the same result or the same problems. Never panics, whatever a package has |
| `themes::parent_of(files, documents, top, theme) -> Option<ExtensionId>` | What the manifest says before it is checked. `None` for anything unreadable, whose problem the check tells |
| `TemplateEngine::compile` | Port, extended: `TemplateSource::original` marks a parent's own template. It is compiled only if another names it as `parent:<name>`, and is never in `names`, `has`, or `parts`. Without originals nothing changes |
| `TemplateEngine::render` | `RenderFailure::original` tells which of two templates of a name failed |
| `PackageFolder::replace` | Port, extended: removes a `module.wasm` that the new files do not have |
| `extensions::check_installed`, `load_installed` | A child that does not fit is among the refused. `SiteSettings::theme` says whose defaults count |
| `extensions::install_package` | New error `ChildDoesNotFit`, before anything is written |
| `extensions::build_child` | Builds a child with its parent, without the port `Toolchain` |
| `extensions::load_child_trial` | Loads a child and its parent for a test, as one theme |
| `themes::listed`, `themes::taken` | The parts of a resolved theme with whose each is; files of the parent, all or none, and the closest path for one that it does not have |
| `templates::render` | Takes whose a template is, so that its span and its warning name the theme of the template |

No new port and no `dyn`. `testkit`: the fake engine and the suites `template_engine` and `folder` get the new cases; `plain_inheritance` is a plain reading of the rules, for random pairs.
