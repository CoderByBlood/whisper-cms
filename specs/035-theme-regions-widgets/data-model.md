# Data Model: Theme Regions and Widgets

## Domain

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `widget::Title` | text | At most 200 characters; the rules of `menu::Label` |
| `widget::WidgetName` | text | 1–32 small letters, digits, `-`; begins with a letter |
| `widget::PluginWidget` | `plugin: ExtensionId`, `name: WidgetName` | Written `acme/shop:offers` |
| `widget::Heading` | `Usual`, `None`, `Own(Title)` | `Usual` when nothing is written, `None` for `title = ""` |
| `widget::Kind` | `RecentPosts { kind, term, count, dates }`, `Categories { taxonomy, counts, nested }`, `TagCloud { taxonomy, count }`, `Search`, `Archives { by, count, counts }`, `Html(text)`, `Menu(MenuName)`, `Plugin(PluginWidget)` | [Settings](contracts/configuration.md) with their limits. The kind of recent posts has dates; the taxonomy of categories has levels |
| `widget::Widget` | `heading`, `kind` | |
| `widget::Regions` | widgets by `LocationName` | At most 16 regions with 32 widgets each. In `SiteConfiguration`, and in its fingerprint only when there are any |
| `widget::Shown` | the links, terms, periods, entries, or address of a widget of the core | What visitors see; `plain()` gives its HTML |
| `extension::Templates` | and `regions: Locations` | At most 16, also with those of the parent |
| `extension::Manifest` | and `widgets`: description (`ShownText`) by `WidgetName` | Plugins only; at most 16 |
| `proposal::WidgetProposal` | `name`, `title: Option<Title>`, `html`, `condition` | In `Proposal::Widget`; its label is `widget <name>` |
| `proposal::AcceptanceRule` | and `Widgets`, key `widgets` | For pages, not for feeds |

## Application

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `regions::PreparedRegions` | for each region its widgets in order, each with its unmarked `Value`, or the place of one of a plugin; address → places of the links | For one commit. Only what visitors see |
| `serving::Prepared` | `menus: PreparedMenus`, `regions: PreparedRegions` | What `RenderedItems` keeps, with one `Validity` |
| `regions::PageRegions` | for each region of the theme the widgets of one page, marked, those of plugins included | |
| `regions::WhyNotShown` | `NothingToList`, `NoSearch`, `Missing` (term, plugin, or widget), `Html`, `EmptyMenu`, `NotLoaded` (the plugin has problems), `NotGranted` (it may not propose), `Discarded` (the theme refuses widgets of plugins) | For the command and for notices |

## Rules of showing, in order

1. Find out what each widget of the core shows at the moment. One with nothing is left out.
2. The heading is the owner's, or none, or the usual one of the kind.
3. For a page: put each accepted widget of a plugin at each place where the owner has it; leave out those places for which there is none.
4. Mark the links that lead to the page, by the rule of menus (`menu::LeadsTo`).

Step 1 and step 2 are kept. Steps 3 and 4 are for each page.

## Life of a placement

`site.toml` has it, whatever the theme. A region that the active theme does not have is kept and shown nowhere.
