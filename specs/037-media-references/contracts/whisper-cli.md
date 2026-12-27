# Contract: Command Line

## `whisper library list [--format human|json]`

Also takes the options that name the site, as `validate` does. Reads files only, works without network, and changes nothing.

```text
photos    acme/photocloud, from regatta.photocloud.example; used in 212 items
podcasts  acme/sound cannot be used: the policy does not grant `serve-media`; used in 3 items
```

Without any: `the site has no library`. Status 0 in all these cases; 78 if the configuration is not valid. The JSON follows `docs/schemas/library-list.schema.json`.

## Changed

| Command | What is new |
| ------- | ----------- |
| `validate` | The problems and notices of [configuration](configuration.md) |
| `rebuild-index` | Reads the beginnings of referenced local pictures; says how many items use a source that cannot be used, in JSON `library_not_usable` |
| `extension build`, `validate`, `install`, start report | `provides media`, with the description, the hosts, and the widths; in JSON `media` |
| `extension validate`, `install` | Also the lines for `site.toml`; and `install` those for the policy, with the hosts |
| `extension new` | `--media` |
| `extension test` | `library` ([sdk](sdk.md)) |
| `content render` | Pictures as visitors get them |

## Server

One warning at start for each source that cannot be used, `media of a library cannot be shown`, with its name, the reason, and the number of items. The span `whisper.content.render` gets `pictures`. A server never calls a media service.
