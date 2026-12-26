# Contract: SDKs, Starters, and Tests

No new function in either SDK: components are data.

| Project | Where components are |
| ------- | -------------------- |
| Rust | `[package.metadata.whispercms.components.<name>]` in `Cargo.toml` |
| AssemblyScript | `whispercms.components.<name>` in `package.json`; `form` may be a list of lines |

The keys are those of the [manifest](configuration.md). `extension build` checks them, writes them into the manifest, and asks for `^0.3.13`.

## Tests

```toml
[[test]]
name = "shows a warning"
component = '''
<acme-hello-notice kind="warning">

Do not **shake** the tin.

</acme-hello-notice>
'''
expect = { html = "<div>…</div>" }
```

| Key | Meaning |
| --- | ------- |
| `component` | Markdown as in a body. Such a test has no steps, and no code of the plugin runs |
| `expect.html` | What visitors get, without the white space between blocks. Without `expect.problems`, there may be none |
| `expect.problems` | The codes of [problems](configuration.md#problems-of-uses) that the use must give, in order |

Only a plugin can have such a test. Relative addresses lead to made-up places: `../pages/about.md` to `/about/`, `../../media/a.png` to `/media/a.png`. Patterns are unknown. The time zone is UTC.

## Starters

Both plugin starters have the component `notice` with a value and an inside, and a test of it.
