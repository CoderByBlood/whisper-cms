# Contract: Configuration, Policy, Manifest, and Commands

## `site.toml`

```toml
[site]
plugin_order = ["beta/b", "acme/a"]
```

Optional. Plugins that it does not name come after, by full name. `plugin_order` problems name the entry by its index: `duplicate`, `plugin-not-installed`, `not-a-plugin`, and more than 1,000.

## Grants

```toml
[grants."acme/stats"]
capabilities = ["observe-requests", "propose-responses", "add-scripts"]
scripts = ["https://stats.example/js/"]
```

`scripts` has 1 to 20 addresses, and is required with `add-scripts` and refused without it. One that ends in `/` permits everything below it; any other permits only itself. `add-scripts` without `propose-responses` is a problem, in a manifest `capability-not-requested`.

What the reports say of them: `propose-responses`: *suggest changes to pages: a status, a redirect, headers, how long pages are kept, and HTML*. `add-scripts`: *add scripts to pages. The plugin, and whoever controls the scripts' addresses, can change what visitors see and read what they enter on the page*.

## Manifest

```toml
# a plugin
[capabilities.add-scripts]
need = "optional"
from = ["https://stats.example/js/"]    # optional: what the report suggests to grant

# a theme
[accepts]
body_start = false                       # everything else is accepted
```

Keys of `accepts`: `status`, `redirect`, `headers`, `content_policy`, `scripts`, `head_start`, `head_end`, `body_start`, `body_end`; since feature 34 also `menus`, and since feature 35 `widgets`. Since feature 31 the table `[accepts.feeds]` says the same of feeds, with the keys `status`, `redirect`, `headers`, `content_policy`, `feed`, `entry`, `entry_text_start`, and `entry_text_end`. A plugin with `accepts` is refused (`plugin-accepts`). A script needs `scripts` and its place. A content policy needs `content_policy` alone, and every other header `headers`.

In a project: `package.metadata.whispercms.scripts` and `.accepts` in `Cargo.toml`, `whispercms.scripts` and `.accepts` in `package.json`.

## Commands

- `whisper serve --development` adds the trace headers; `--development --dry-run` applies nothing. `--dry-run` alone is a wrong use. If other machines can reach the server, or it is behind a proxy, it does not start: reason `development_exposed`, exit status of an invalid configuration. The start says that the mode is on, in both formats.
- `whisper serve` lists the plugins that may propose or add scripts, and the order of handlers. In JSON: `extensions.handlers`, and `mode`, which is `serving`, `development`, or `dry-run`.
- `whisper extension validate` and `install` show the capabilities with the lines that grant them, `scripts` included, and what a theme does not accept, in JSON `not_accepted`.
- `whisper validate`: the notice `never-accepted` for a plugin with the right to propose when the active theme accepts nothing, and for one with `add-scripts` when it accepts no scripts.
