# Contract: Test Files for Themes

Adds to `specs/024-extension-sdk/contracts/test-file.md`; `format` stays 1. A file has the steps of a plugin, `send`, or those of a theme, `get`.

```toml
format = 1
site = "site"                       # a folder beside this file, with site.toml and content/

[[test]]
name = "a post"
moment = 2026-12-21T09:00:00Z       # required for themes: the moment of every request
grants = ["log", "read-content"]    # as for plugins: by default everything that is requested

[[test.step]]
get = "/2026/12/hello/?q=boats"
headers = { accept-language = "en" }
[test.step.expect]
outcome = "completed"               # or an ending, `bad-answer`, `quarantined`, `not-loaded`
route = "post"
status = 200
template = "post"
headers = { cache-control = "no-cache" }
context = { "item.title" = "Hello" }
page = ["<h1>Hello</h1>"]           # each is in the page
page-without = ["Draft"]
redirect = "/other/"                # instead of a page
```

- The site folder is checked and indexed as a server does it. Its problems are reported with their files, and no test runs.
- `site.theme` of the folder is ignored: the package is the active theme.
- An address that the host answers itself, such as a redirect, has the outcome `not-called`.
- Where the theme fails, the step has that outcome and no page: a test never passes on a built-in page.
- Differences are reported as for plugins; a difference of `page` shows at most 200 characters around the nearest place.
- `site` and `moment` are required where there is a `get` step. `get` is refused for a plugin, and `send` for a theme. Since feature 38, a plugin may have a `site` to read from, and a theme may handle the two events of the sitemap, which the step `sitemap = true` tries (changed on 2026-12-27).
- `fault` may also be expected of `bad-answer`. `route` is the target alone, such as `item:recipes`, `/ask/{what}/`, or `fallback`.
- A value of `context` is a text, a number, or a boolean, by its dotted path. Headers of one name are joined with `, `. A redirect has no `headers`.
