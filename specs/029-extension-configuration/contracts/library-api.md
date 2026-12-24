# Contract: Library API

| Item | Crate | Contract |
|------|-------|----------|
| `setting::*` | domain, new | [data-model.md](../data-model.md). Pure. `SettingDeclaration::new(...) -> Result<_, DeclarationProblem>`; `check(&self, …) -> Result<SettingValue, SettingProblem>`; `SettingsPlace::{path, parse}`. A `compile_fail` doctest: a `SettingValue` cannot be made without a declaration |
| `extensions::settings::declarations(node) -> Result<SettingDeclarations, Vec<Problem>>` | application, new | for a manifest and for what a project declares; both give the same problems |
| `extensions::settings::check_settings(…) -> CheckedSettings` | application, new | for all environments at once, every problem in one run. Never fails because of a file |
| `CheckPorts` | application, changed | `check_installed`, `load_installed`, and `install_package` also take the folder `settings` and the site's environments and base address |
| `Access::with_settings(self, Arc<Settings>)` | domain, new | keeps them only if `read-settings` is granted |
| `Sandbox::run` | application, port with the same signature | links `whispercms:settings` for modules that import it, and answers from `Access`. Conformance suite `sandbox` extended: every phase, every result, a capacity that is too small, and two extensions one after the other |
| `TemplateEngine` | application, port with the same signature | the filter `css`. Conformance suite `template_engine` extended: every value in `<style>`, in `style="…"`, and in text |
| `Toolchain::build` | application, port | `Built` has `settings`. Conformance suite `toolchain` extended |
| `PackageFiles`, `ConfigurationFiles` | application, unchanged | the files below `settings/` are read through them, from the commit or the working copy |

No new port. The fakes in `testkit` of the changed suites change with them.
