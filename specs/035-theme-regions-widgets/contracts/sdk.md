# Contract: SDKs and Starters

| Rust | AssemblyScript | What it does |
| ---- | -------------- | ------------ |
| `host.propose(Widget::new("offers", "<ul>…</ul>"))` | `propose.widget(new Widget("offers", "<ul>…</ul>"))` | Gives the content of a widget for this page |
| `.title("Offers of the week")` | `.title("Offers of the week")` | Its title, unless the owner gave one |
| `.on_kind(…)`, `.below(…)` | `propose.widget(widget, new When().onKind(…).below(…))` | Conditions |

- The widgets that a plugin offers are in its project's settings ([configuration](configuration.md)). `extension build` writes them into the manifest and asks for `^0.3.12`.
- Native tests of plugins see such proposals like all others. In test files, `expect.proposals`, `refused`, and `decisions` have them; a test's own `site.toml` places them.
- **Starter theme**, both languages: the region `sidebar`, the partials of the default theme, and a test with a widget of each kind.
