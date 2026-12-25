# Contract: Library

| Item | Behaviour |
| ---- | --------- |
| `domain::theme::hierarchy::names(&Step) -> Vec<TemplateName>` | Pure and total. The same step gives the same names |
| `domain::theme::hierarchy::never(&TemplateName) -> Option<Never>` | Whether a name looks like a step, or is one or two letters away from one, and cannot be one, and the closest that can |
| `Visitors::front()` → `Option<InForce>`, `Visitors::address_now(&Target)` | What is at the home address at the visitor's moment, and where a target is then. The only way in `application`, outside rebuilds, to the address of the listing of the posts and of a page. Terms, dates, feeds, and the search have the same address at every moment, so they may come from the build record |
| `ContentIndex::around(moment, &ContentId)` → `Around` | Port, new method. `IndexError::Damaged` only. Nothing for a hidden item, an unknown one, or a hierarchical kind |
| `ContentIndex::children(kind, parent, at)` | Port, new parameter: with a moment, only the children visible then. The index leaves the others out without reading them, so the top pages in every footer cost little on a site with thousands |
| `configuration::add_theme(ports, Package)` → `ThemeAdded` | Use case of `whisper theme add`, and the last part of `init`. All or nothing. Typed errors as in the CLI contract. `Change::name`, `Change::before`, `ThemeAdded::outcome`, `ThemeAdded::headline`, and `AddThemeError::reason` have the words of the reports |
| `extensions::Embedded` implements `PackageFiles` | A package held in memory, read-only. In `whisper`, for the package in the binary |
| `ThemeSettingFile` | **New port**, `application`: `with_theme(text, id) -> Result<String, NotAdded>`, adds one line and changes no other byte. Adapter in `adapter-config` |

`testkit`: the fake index and the suite `content_index` get `around`; a fake and the suite `theme_setting_file` are new.
