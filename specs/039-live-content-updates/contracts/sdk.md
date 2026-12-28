# Contract: SDK

| Rust | AssemblyScript |
| ---- | -------------- |
| `content_changed: on_changed` in `plugin!`, with `fn on_changed(event: &ContentChanged, host: &impl Host)` | `export function contentChanged(event: ContentChanged): void` |
| `event.changes`, `event.part`, `event.parts` | `event.changes`, `event.part`, `event.parts` |
| `ContentChange` with `change` (`Change::{Published, Changed, Removed}`), `kind`, `address`, `former` | `ContentChange` with `change`, `kind`, `address`, `former` |
| `site` in handlers of `system.started` and `system.stopping` too, as an optional parameter | the same |

The final names follow those of the present events, and are fixed by the tests of both languages.

`sdk-test` and the test files of extensions get the step `send = "content.changed"` with a list of `changes`, and published content for the phase `system`. The guide has one whole plugin in both languages: it sends the address of each published and changed page to a search engine that takes such reports.
