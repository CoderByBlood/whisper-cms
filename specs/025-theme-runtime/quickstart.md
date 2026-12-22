# Quickstart: Theme Runtime

Shows that the feature works from end to end. Needs a site as `whisper init` makes it, with some posts, and a publisher's key ([docs/guide/extensions.md](../../docs/guide/extensions.md)).

1. **Make a theme**: `whisper extension new plain --id acme/plain --kind theme --language rust`, then `cd plain`. For AssemblyScript also `npm install`.
2. **Build and test it**: `whisper extension build && whisper extension test`. Every test passes.
3. **Seal, sign, and install it**: as for a plugin. `whisper extension install` lists the routes.
4. **Choose it**: `theme = "acme/plain"` below `[site]` in `site.toml`; grant what `whisper validate` says; commit.
5. **Serve it**: `whisper serve`. The line `theme` names it.

| Ask for | Expected |
|---------|----------|
| `/` | 200, the latest posts |
| a post, a page, `/category/<name>/`, `/author/<name>/`, a year | 200, each with its template |
| `/nothing-here/`, and the address of a draft | 404, the same page but for the address |
| `/assets/site.css` and the address in the page's `<link>` | the file; only the second may be kept for a year |
| `curl -I /` | the headers of `GET /`, with an `ETag`; with `If-None-Match` 304 |
| `curl -X POST /` | 405 |
| the page in a browser, the switch, a reload | the mode stays, without a flash of the other |

**A failing theme**: let the handler of `post` panic, build, seal, install, and serve. A post still answers 200, with its content on a built-in page, and the log says why. After 5 failures within a minute every page is a built-in one;
`/_whisper/health` and `/media/` still answer. After the wait, `/` has the theme's look again. Without `site.theme`, the whole site is on the built-in pages.

**Automated**: `cargo nextest run -p whisper --test it -E 'test(theme)'`; timing: `cargo nextest run -p whisper --release --profile timing --test it -E 'test(theme_timing)'`.
