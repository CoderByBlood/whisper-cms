# Data Model: Navigation Menus

## Domain

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `menu::MenuName` | text | 1–32 small letters, digits, `-`, `_`; begins with a letter |
| `menu::LocationName` | text | 1–32 small letters, digits, `_`; begins with a letter |
| `menu::Label` | text | 1–200 characters; the rules of `ShownText`: no control or direction characters, no space at the ends |
| `menu::MenuAddress` | text | `/…` on the site, or `https`, `http`, `mailto`, `tel`; the rules of links in content; no `//`, no credentials; at most 2,000 bytes |
| `menu::MenuTarget` | `FrontPage`, `Item(ContentId)`, `Term(TermId)`, `Listing(ContentKind)`, `Address(MenuAddress)` | |
| `menu::Entry` | `label: Option<Label>`, `target: Option<MenuTarget>`, `below: Vec<Entry>` | A label is required without a target and with an address. Without a target, `below` is not empty |
| `menu::Menu` | `entries: Vec<Entry>` | At most 500 in all and 5 levels. May be empty |
| `menu::Menus` | menus by name; assignments from `LocationName` to `MenuName` | At most 32 menus. Each assigned menu exists. In `SiteConfiguration`, and in its fingerprint only when there are any |
| `menu::Seen` | `address`, `name` | What visitors see of a target; absent when they see nothing |
| `menu::ShownEntry` | `label`, `address: Option`, `below` | The marks are made with the values of a page |
| `theme::Locations` | description (`ShownText`, at most 500 characters) by `LocationName`; `over(parent)` | At most 16, also in the result. In `extension::Templates` |
| `proposal::MenuProposal` | `location`, `at: Start or End`, `entry` (label required; address, or entries below, or both), `condition` | In `Proposal::Menu`. At most 5 levels |
| `proposal::AcceptanceRule` | and `Menus`, key `menus` | For pages, not for feeds |
| `proposal::ProposalKind` | and `Menu` | Its label is `menu <location>` |
| `theme::Lookup` | and `Menu(LocationName)` | |

## Application

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `menus::PreparedMenus` | for each assigned location its unmarked entries and their `Value`; address → places of the entries | For one commit. Only what visitors see |
| `menus::KeptMenus` | `Arc<PreparedMenus>`, `Validity` | In `RenderedItems` |
| `menus::PageMenus` | for each declared location `assigned` and the marked entries, those of plugins included | For one page |
| `menus::LeftOut` | place of the entry, reason | For the command: `missing`, `draft`, `private`, `scheduled` with the moment, `parent-hidden` (the content above the item is not seen), `unlisted` (a type or a tag with nothing that visitors see, or posts without a page of their own), `below-left-out` (the entry above it in the menu is left out), `empty-heading` |

## Rules of showing, in order

1. Find out each target at the moment. One that is not seen leaves out its entry with everything below it.
2. The label is the entry's own, or else the name of the target.
3. From the lowest level up: leave out headings without a target that have nothing below them.
4. Put accepted entries of plugins at the start and at the end, each in the order of the plugins and then of the proposals.
5. Mark by address (research R4): `current` for the entry, `above_current` for those that contain one.

Steps 1 to 3 are kept. Steps 4 and 5 are for each page.

## Life of an assignment

`site.toml` has it, whatever the theme. A location that the active theme does not have is kept and shown nowhere; `primary` is always shown on built-in pages.
