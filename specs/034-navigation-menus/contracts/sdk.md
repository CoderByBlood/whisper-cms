# Contract: SDKs and Starters

| Rust | AssemblyScript | What it does |
| ---- | -------------- | ------------ |
| `request.menus.get("primary")`: `Option<MenuState { assigned, entries }>` | `request.menus` | Which locations have something |
| `site.menu("primary")`: `Result<Option<Vec<MenuEntry>>, _>` | `site.menu("primary")` | What is in one |
| `host.propose(MenuItem::new("Shop", "/shop/").at_end("primary"))` | `propose.menu(Menu.end("primary", item))` | An entry of a plugin |
| `.below(item)`, `MenuItem::heading("More")` | `.below(item)`, `MenuItem.heading("More")` | Nesting |
| `.on_kind(…)`, `.below_path(…)` | `propose.menu(menu, new When().onKind(…).below(…))` | Conditions |

- A plugin's build cannot see that it proposes entries, so it keeps `^0.3.2`, and an older host refuses those proposals, as for additions to feeds. A theme with locations gets `^0.3.11`.
- Native tests of plugins see such proposals like all others. In test files, `expect.proposals`, `refused`, and `decisions` have them. A theme's test site has its menus in its own `site.toml`.
- **Starter theme**, both languages: the locations `primary` and `footer`, the partials of the default theme, and a test with a menu of two levels.
