# Contract: SDKs and Test Files

## Functions

```rust
use whispercms::sitemap::Entry;
use whispercms::{ContentResolved, Host};

fn on_content(_: &ContentResolved, host: &impl Host) {
    if let Ok(Some(item)) = host.site().shown() {
        // propose a description, a preview, and `noindex`, as plugins do today
    }
}

fn keep(entry: &Entry, host: &impl Host) -> bool {
    host.site().entry_item(entry).is_ok_and(|item| item.is_none_or(|item| !unlisted(&item)))
}

whispercms::plugin! {
    content_resolved: on_content,
    sitemap: keep,
}
```

A sketch of the form: `unlisted` is the plugin's own function, and the guide will have the whole plugin.

| Function | Rust | AssemblyScript |
| -------- | ---- | -------------- |
| The item of the page | `site.shown()`; `site.shown_text()`, the same item with its `text` | `site.shown()`, `site.shownText()` |
| An item at an address, with its text | `site.item_text(address)` | `site.itemText(address)` |
| Text with other lookups | `.with_text()` | `.withText()` |
| All lookups of [themes](../../../docs/guide/themes.md#lookups), but for bodies and menus | the same names | the same names |
| Decide about an entry | `sitemap: fn(&Entry, &impl Host) -> bool` in `plugin!`; `entry.kind`, `address`, `changed`, `items`; `site.entry_item(entry)`, `site.entry_text(entry)` | `export function sitemap(entry: Entry): bool`; `site.entryItem(entry)`, `site.entryText(entry)` |
| Add addresses | `sitemap_additions: fn(&impl Host) -> Vec<Addition>` | `export function sitemapAdditions(): Addition[]` |

`Entry` and `Addition` are in `whispercms::sitemap` and `@whispercms/sdk/sitemap`, as feeds have an `Entry` as well. The SDK does the groups of 20 and of 1,000. `true` keeps the entry. The build writes the events and the capabilities `guide-crawlers` and `read-content` into the manifest when the code uses them. Themes get `sitemap`, `sitemap_additions`, `shown`, and texts as well. A lookup that is not granted gives the `LookupError` that themes get.

## Test files

| Key | Meaning |
| --- | ------- |
| `site` of a plugin's test | A folder with a site, as for themes. `moment` is then required |
| `shows` of a step | The address of the item that the page shows, for `content.resolved` and `response.answering`. A step fails if visitors find no item there |
| `sitemap = true` as a step | In the place of `send`: writes the sitemap of the test's site with this extension |
| `expect.adds`, `expect.leaves_out` | Addresses that are in it, or not in it, because of the extension, exactly. In a test, an extension can add archives of dates, and routes and endpoints of its own |
| `expect.not_added` | A table of reasons to numbers |
| `robots = true` as a step, `expect.robots` | The lines that robots.txt has because of the extension, exactly |

`discovery` is there in the templates of tests of themes. A test can say `kept_out = true`. The icon is that of the `site.toml` of the test's `site`. The crate `whispercms-test` has the same.
