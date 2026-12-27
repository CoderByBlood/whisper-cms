# Contract: SDKs, Starters, and Tests

| Project | Where a provider is declared |
| ------- | ---------------------------- |
| Rust | `[package.metadata.whispercms.media]` in `Cargo.toml` |
| AssemblyScript | `whispercms.media` in `package.json` |

The keys are those of the [manifest](configuration.md#a-provider). `extension build` checks them, writes them into the manifest, and requests `serve-media` and `^0.3.14`.

For themes, `Item` has `picture`, `gallery`, `attachments`, and `media`, with a type `Medium`, in both languages.

## Tests

```toml
[[test]]
name = "offers smaller pictures"
library = { account = "regatta" }
component = "![The start](library:test/2026/start.jpg)"
expect = { html = '<p><img src="https://regatta.photocloud.example/2026/start.jpg" alt="The start" srcset="…"></p>' }
```

`library` gives the values of a source named `test`, whose provider is the plugin. Its hosts count as granted. Without `library`, `library:` leads nowhere.

## Starter

`whisper extension new <folder> --id <id> --language <language> --media`: a provider with one value, variants, and two tests. Not for themes.
