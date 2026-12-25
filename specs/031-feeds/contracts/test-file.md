# Contract: Test Files

Adds to those of features 24 to 26; `format` stays 1.

**A theme**: `get` with the address of a feed gives the feed that a server gives, the built-in one included.

```toml
[[test.step]]
get = "/episodes/feed/"
[test.step.expect]
status = 200
built_in = false                      # whether it is the built-in feed
page = ["<itunes:duration>1830</itunes:duration>"]
entries = ["/episodes/boats/"]        # the pages of the entries, in order
```

- A theme that fails gives no feed, as it gives no page: the outcome is `bad-answer`, and `expect.fault` can have the rule, the line, and the column. The built-in feed is there only when the theme has no route for it, with `built_in = true` and the outcome `not-called`.
- `proposals` and `decisions` work as for pages, with the insertions of [the host interface](host-interface.md#plugins).

**A plugin**: `feed = "rss"` in a step makes the event one of a feed. `expect.proposals` and `expect.refused` have the insertions for feeds too.

`docs/schemas/extension-test.schema.json` gets `feed`, `built_in`, `entries`, and the insertions.
