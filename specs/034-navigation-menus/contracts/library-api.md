# Contract: Library

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Behaviour |
| ---- | --------- |
| `domain::menu::Menu::shown(&self, seen: impl Fn(&MenuTarget) -> Option<Seen>) -> Vec<ShownEntry>` | Steps 1 to 3 of the [data model](../data-model.md). Pure and total |
| `domain::menu::LeadsTo::{of, is}` | The rule of step 5: whether an address leads to the page asked for. Pure |
| `Locations::over` | Pure. As `Offers::over` |
| `Proposal::parse` | Also menu proposals. Never panics, whatever a module gives |
| `application::menus::prepare(&Visitors, &SiteConfiguration) -> Result<KeptMenus, IndexError>` | Reads only through `Visitors`. Only a damaged index fails |
| `application::menus::for_page(prepared, locations, here) -> PageMenus`, `PageMenus::with(entries, base, here)` | Step 5, and step 4 for the entries of plugins; share every entry that does not change |
| `application::menus::list_menus(store, commit, site, moment, only)`, `missing_targets(index, site)` | For `whisper menu show` and the warning of the server |
| `application::proposals::decide_entries(proposals, (rules, locations), kind, path) -> Vec<Decision>` | Pure. The one decision that the page and the report use |
| `application::menus::review_menus(file, site, installed, content, moment) -> (Vec<Problem>, Vec<Notice>)` | The errors and notices of [configuration](configuration.md) |
| `RenderedItems::get_or_prepare(moment, make) -> Result<Arc<PreparedMenus>, E>` | Port, extended. What was kept if its validity holds the moment, else what `make` gives. An error is not kept. After a `make` that panics, the next call is as if that one had not been |
| `TemplateEngine::fields_read(&Templates, value: &str)` | Port, extended. Each constant field of `value` that a template reads, as `FieldRead` with template, line, and column, in order. A name that the template itself gives a value is not among them |
| `Answers::answer` | Port, extended: takes a `proposals::BeforePage { detour, entries }`, what plugins proposed before the page, in place of only the detour. `RequestPhases` gives it |

No new port and no `dyn`. `testkit`: the fakes of the three extended ports, the suites `rendered_items` and `template_engine`, and `plain_menus`, a plain reading of the rules for random menus.
