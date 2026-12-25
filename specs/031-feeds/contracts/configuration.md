# Contract: Configuration

```toml
[feeds]                 # optional, as is each line
enabled = true
base = "feed"           # /feed/, /category/sailing/feed/
entries = 10            # 1 to 100
text = "full"           # or "summary"
```

| Case | Result |
| ---- | ------ |
| `base` is no segment of an address | Problem at `feeds.base` |
| `base` equals another base | Problem that names both settings |
| `entries` outside 1 to 100 | Problem at `feeds.entries` |
| `text` is another word | Problem at `feeds.text`, with both words |
| Content, a listing, an archive, a redirect, or a theme's own address where a feed would be | Problem that names what is there and `feeds.base` |
| `enabled = false` | No feeds: 404 at their addresses, `/?feed=…` is left alone, and `site.feeds` and `found.feeds` are missing |

A changed `base` or `enabled` has its effect with the next index, which every new commit builds. Old feed addresses are not redirected after a change of `base`: `[[redirects]]` can do that.

## A theme's manifest

```toml
[accepts]
scripts = false

[accepts.feeds]         # optional; what is not named is as in [accepts], or accepted
status = true
redirect = true
headers = true
content_policy = false
feed = true             # elements about the feed
entry = true            # elements about entries
entry_text_start = true
entry_text_end = false
```

In `Cargo.toml` and `package.json` it stands where `accepts` stands today. A theme that uses it, a route for feeds, or an XML template needs host interface 0.3.8.
