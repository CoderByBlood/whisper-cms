# Contract: Library

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Behaviour |
| ---- | --------- |
| `domain::widget::Shown::plain(&self, marked: Option<&str>, is_current: impl Fn(&str) -> bool) -> CleanedHtml` | The plain form; `marked` is the language of the host's own words on a site in another one, and `is_current` says which addresses lead to the page. Pure and total |
| `domain::html::has_identifiers(cleaned: &str) -> bool` | Whether an element of HTML that `InsertionMarkup::snippet` gave has an `id`; one that is only in a text or a value does not count. Pure and total |
| `domain::widget::sizes(counts) -> sizes` | 1 to 5 for each tag, in whole numbers. Pure |
| `Proposal::parse` | Also widget proposals. Never panics, whatever a module gives |
| `application::regions::prepare(&Visitors, &SiteConfiguration, &impl InsertionMarkup) -> Result<(PreparedRegions, Validity), IndexError>` | Reads only through `Visitors`. Only a damaged index fails. In the span `whisper.regions.prepare` |
| `application::regions::for_page(prepared, regions, widgets, here) -> PageRegions` | Steps 3 and 4 of the [data model](../data-model.md); shares every widget that does not change |
| `application::proposals::decide_widgets(proposals, (rules, placed), kind, path) -> Vec<Decision>` | Pure. `proposals` are pairs of a plugin and what it proposes, as `judge` takes them too; `placed` has the widgets of plugins in the regions that the theme declares. The one decision that the page and the report use |
| `application::regions::review_regions(file, site, plugins, content, markup, moment) -> (Vec<Problem>, Vec<Notice>)` | The errors and notices of [configuration](configuration.md) |
| `application::regions::not_shown(index, site, markup, offers) -> Result<Vec<(String, WhyNotShown)>, IndexError>` | The warning of the server: each setting that is wrong, and why. `offers` says whether a widget of a plugin is there |
| `application::regions::list_regions(store, checked_out, site, plugins, markup, (moment, only)) -> Result<Vec<ListedRegion>, RegionError>` | `whisper region show`. `RegionError::Unknown` for a region that neither the site nor the theme has |
| `application::serving::start` | Its markup must also be an `InsertionMarkup`, to check the HTML of widgets |
| `RenderedItems::get_or_prepare(moment, make) -> Result<Arc<Prepared>, E>` | Port, changed: menus and regions together, for the time in which both hold. All else as before |
| `Answers::answer` | Port, extended: `BeforePage` has `widgets` too |

No new port and no `dyn`. `testkit`: the fakes of the two ports, the suite `rendered_items`, and `plain_regions`, a plain reading of the rules for random sites.
