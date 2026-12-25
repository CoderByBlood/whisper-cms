# Research: Theme Runtime

Decisions for [plan.md](plan.md). Sources: the code on `main` at `4deddeb`, the specifications of features 14, 18, and 21 to 24, `wasmi` 2.0.6's
source, and a small program that was run for R4.

## R1. Who finds what an address is, and who shows it

**Decision**: The host resolves the address as today (`Visitors::resolve`). What it finds becomes a *page kind*, which chooses the route. The
theme's module is asked only for page kinds and for addresses of its own. The order at serving is fixed: the health address, malformed paths,
`media/`, `/assets/`, what the content index has (redirects included), the theme's own addresses, *not found*.

**Rationale**: AD-056 decided that themes build on resolution. Content winning (FR-007) then needs no rule of its own: it is asked first.

**Alternatives**: Themes declaring patterns for content, as WordPress's rewrite rules do: two owners of one address, and an answer that depends on
the theme.

## R2. Routes in the manifest

**Decision**: `routes` is a list of texts, `"<METHOD> <target>"`, in the order that gives each its number:

| Target | Matches |
|--------|---------|
| `home` | the listing of posts, any page of it |
| `post`, `page` | an item |
| `item:<type>`, `listing:<type>` | an item, or the listing, of a declared type |
| `archive:<taxonomy>` | a term's archive; `categories` and `tags` are taxonomies |
| `author-archive`, `date-archive` | those archives |
| `not-found` | nothing visitors see |
| `fallback` | every page kind without a route of its own; required |
| `/projects/{name}/` | the theme's own address |

An address begins and ends with `/`, has at most 8 segments, and each `{name}` is a whole segment. At most 200 routes. `GET` is the only method.

**Rationale**: One line for a route is easy to review, and has the form of `events`. The module gets the route's number, so that dispatch is a table.

**Alternatives**: Tables `[[routes]]`: 4 lines for each, and nothing more to say yet. Asking the module for its routes: it would run before it is
trusted, and `install` could not show them.

## R3. The theme's own addresses

**Decision**: Literal segments are compared as content addresses are (`AddressKey`). A named segment matches any one segment, and is given decoded. An
address written otherwise, or without its last `/`, is redirected for good, as for content. Two routes overlap when they have as many
segments and in each place the same literal or a name; that is a problem of the package (`route-overlap`).

A clash with the site is found by `whisper validate`, over the addresses that the content check computes, the declared redirects, and the reserved
shapes and bases (`route-taken`). At a start it is a warning, as content wins, and only for routes with one fixed address: comparing a pattern
with every address of the content is the work of `whisper validate`.

## R4. The call: host functions, and lookups that borrow the request

**Decision**: A new entry point `whispercms_route(route, length)`, a new phase `answer`, and these functions
([contracts/host-interface.md](contracts/host-interface.md)):

- `whispercms:theme`: `request` and `found` read data, `asset` gives an address, `answer` gives the answer;
- `whispercms:content`: `find` asks, and `read` gives what was found. Both take `read-content`.

`Sandbox::run` gets the call's *surroundings*, a generic `&mut impl Surroundings`, which answers `find` and `asset`. The start and events pass `NoSurroundings`.

**Verified**: `wasmi`'s `Store<T>` and `Linker<T>` do not ask that `T: 'static`. A program with a host that borrows a `Vec` and calls a generic `FnMut` from a host
function compiled and ran. So lookups borrow the index and the request, with static dispatch.

**Alternatives**: Every possible datum in advance: work for nothing. Pausing the module for each lookup: possible, and more states to be wrong in.

## R5. Values stay with the host: `$value`

**Decision**: What the host gives has names: `found`, and `lookup.1`, `lookup.2`, … In an answer's context, `{"$value": "found.item"}` stands for the host's own value at that
path. HTML is never copied into the module: in its place the data has `{"$value": "found.item.body"}`. A context's other values are text, numbers, booleans, null, lists,
and fields; any other field whose name begins with `$` is refused.

**Rationale**:

- *Safety (FR-014)*: a theme can only point at HTML that the host cleaned. There is no way to write some.
- *Speed*: a handler that passes on what was found reads the short request only. Reading and writing 16 KiB of JSON is about 2 million units (feature 24, SC-006), about 1 ms.

**Alternatives**: Marking HTML with a signature: keys and copies, for the same effect.

## R6. What found data holds

**Decision**: [data-model.md](data-model.md) lists it. An item has its body as HTML (kept by `MemoryItems`, feature 18). Items of a listing have everything but the body, and
an excerpt: that of the front matter, or else the first 55 words of the content's text, as in WordPress. `find` can ask for the bodies of a listing's items.

A listing's number of pages needs the number of visible items. The index counts them in one range scan; a site of 10,000 posts must stay within SC-001, so the count is
kept with the validity that `MemoryItems` uses, for each target.

**Alternatives**: Bodies in every listing: up to 100 renderings for a page of titles.

## R7. Limits

| What | At most | Why |
|------|---------|-----|
| An invocation | as feature 21: 20 million units, 100 ms, 16 MiB | the measured 5 to 15 ms |
| Lookups in a call | 20 | each is a bounded read of the index |
| Items of a lookup | 100; with bodies, 20 | as `per_page` |
| HTML bodies of a call | 8 MiB together | the limit of a page |
| An answer | 1 MiB, 32 levels | the context, not the page |
| Headers of an answer | 20, 8 KiB together | |
| Work of a lookup | 10,000 units and 1 for each 32 bytes | so that work bounds them too |
| Pages being sent | 64 MiB together; others wait | slow readers cannot fill the memory |

The deadline is looked at after each lookup as after each portion.

## R8. Places

**Decision**: Route handlers run in a `WasmSandbox` of their own, with 16 places of its own. A busy theme takes none from plugins, and the reverse (FR-021). No place in time is
`Ending::Busy`, which is no failure.

## R9. Failure, quarantine, and what the visitor gets

**Decision**: What counts is the whole answer. `invoke_judged` takes a function that sees the invocation before the extension's health is updated, and may turn
`Completed` into the new ending `BadAnswer { reason }`: an answer that is missing or refused, or a template that failed. So one wrong answer is one failure.

| What happened | Answer |
|---------------|--------|
| No answer for a page kind, whatever the reason | the built-in page, 200 or 404 (R19) |
| Its own address: it failed | 500, short page with a reference |
| Its own address: quarantine | 503, short page, `Retry-After` for a quarantine |
| Its own address: no place | 503, short page, `Retry-After: 1` |

**Quarantine is the theme's, not a route's.** IX.8 says that the extension is quarantined, and IX admits no deviation. So one address that always fails, asked for 5 times
within a minute, takes the theme's look away for a minute, and longer when it repeats. The content stays, on the built-in pages (R19). What is left is risk R-30, lessened by three things: the log names the
route, the harness finds such failures first, and each trial after a wait lets a healthy page end the quarantine.

## R10. The order of a request

**Decision**: `RequestPhases` gets a phase `answer` between `propose` and `apply`:

1. *observe*: the request, and the item that was found;
2. *propose*: handlers of `request.received` and `content.resolved`;
3. *answer*: the theme's handler and the rendering, or the host's own answer; then handlers of `response.answering`;
4. *apply*, and after sending *finalize*, as before.

Today all three events are sent after the answer was worked out. That could not hold FR-023's order. For events the budget, the calls allowed, and the data stay the same.

`Answers` is split accordingly: `find` gives what is at an address, and `answer` turns it into an answer.

**Alternatives**: The theme's handler in *observe*: `request.received` would come after the page was made, and plugins (26) could never enrich what is rendered.

## R11. Headers and status

**Decision**: [contracts/http.md](contracts/http.md). A handler's status may be 200 to 203 or 400 to 599, since every other has no page of its own or belongs to the host.

Default headers: `X-Content-Type-Options: nosniff`, `Cache-Control: no-cache`, and `Content-Security-Policy: base-uri 'none'; object-src 'none'; frame-ancestors 'self'`. A theme's own
policy is sent as a second header. Browsers enforce every policy that they get, so a second one can only take away (CSP Level 3, *multiple policies*): "never weaker" needs no comparison.

The default has no `script-src` or `style-src`, so a theme's own scripts and styles work, inline ones too, and a light and dark switch works. Values cannot reach a script or a style, as the
template guard refuses those places (AD-085).

Pages have an `ETag`, the SHA-256 of their bytes, and `If-None-Match` is answered with 304.

## R12. Assets

**Decision**: Assets are read from the served commit, as media is: `CommitMedia` becomes `CommitFiles`, for any file of the commit. The server has checked at its start that the package's bytes in that
commit are those that were signed, and a commit's bytes cannot change. Nothing is held in memory but the list of the package.

`/assets/site.css?v=3f9a1c2b7d5e8f01` is the versioned address: 16 digits of the file's SHA-256, from the signed list. With the right `v` the answer may be kept for a year (`public, max-age=31536000, immutable`);
otherwise it is `no-cache` with an `ETag`. The types are those of `media/`, and `css`, `js`, `mjs`, `map`, `wasm`, and `webmanifest`. HTML is not among them. An asset's name can have only the letters that a package allows.

**Alternatives**: The version in the path: a style sheet's relative addresses would then carry the version of another file.

## R13. `asset()` in templates

**Decision**: The template language gets one call, `asset("site.css")`, with one piece of quoted text. `TemplateEngine::compile` gets the package's assets, and a name that is not among them is the problem
`template-asset-missing` at its place. `render` gets the addresses with the time zone.

## R14. The active theme

**Decision**: `site.theme = "acme/plain"` in `site.toml`. At a start, `load_installed` is told the name. Other themes are checked as before, for `whisper validate`, and reported as *installed*; they are not
prepared, tried, or kept. Without a named theme, no theme is (SC-010).

## R15. The SDKs

**Decision**: Rust gets the macro `theme!`, and AssemblyScript the setting `routes` for what a function's name cannot say. [contracts/sdk-rust.md](contracts/sdk-rust.md) and
[contracts/sdk-assemblyscript.md](contracts/sdk-assemblyscript.md).

- In Rust the page kinds are fields of a table, so an unknown one, a repeated one, and a missing `fallback` are compile errors. Overlapping addresses are found by `whisper extension build`.
- The custom section `whispercms-sdk` gets one line for each route, and `kind=theme`.
- The build copies `templates/` and `assets/` into the package folder, checks the templates, and writes `template_language`.

## R16. Testing a theme

**Decision**: A test file for a theme names a *site folder*, with a `site.toml` and a `content/`, as a site repository has. The harness checks and indexes it with the code of the server, and answers each step's
request through the server's own use case, with the rendering. So it decides as a server does (FR-028), and the test needs no made-up data.

`index_commit` needs a repository only for the redirects of earlier commits. Its core is split off as `index_files`, for a folder without a history. The index is written to a temporary folder.

**Alternatives**: Found data written by hand in the test file: long, and wrong as soon as the host changes.

## R17. The host interface's version

**Decision**: 0.3.1. Everything is an addition, so `^0.3` keeps accepting plugins made for 0.3.0. A theme asks for `^0.3.1`.

## R18. No kept pages

**Decision**: Pages are not kept from one request to the next. What was found is already in the index or in `MemoryItems`, and a handler with a rendering is estimated at 1 to 2 ms of one core. On 4 cores, 50 visitors at a time allow
4 ms. The timing test decides (SC-001). If it fails, keeping pages is a change to this plan, and not a silent addition.

## R19. The built-in pages

**Decision**: Four templates (layout, item, listing, not found) and their style are part of the `whisper` program. At the start they are compiled by the same template engine as a theme's, and rendered with the same data (R6).
No module and no sandbox is involved. They are shown whenever `themes::answer` has no page for a page kind. The response has `Cache-Control: no-store`, the default policy, and no script.

**Rationale**:

- What breaks a theme cannot break them: no untrusted code, no budget, no quarantine, no files of the site.
- One rule covers a failing handler, a quarantine, no free place, a theme that is not loaded, and none named. The page *This site has no theme installed yet* is then no longer needed.
- Escaping, limits, and cleaned HTML are those of every template.

The templates are constants, so a test shows that they compile. If they did not, or a rendering stopped at its limit, the server's short page would be the answer; no code panics.

**Alternatives**:

- *The default theme (32) as a second theme behind the active one*: it is a module as well, so it can fail and be in quarantine; it would have to be signed, installed, and granted; and it would cost memory in every server. Feature 32 can use the
  look of these pages, and does not replace them.
- *Keeping the theme's last good pages*: only pages that were seen before would be there, and they could be old.
- *A quarantine for each route*: the rest of the pages would keep their look, but IX.8 quarantines the extension.

## R20. Memory of an idle server

**The part about the index no longer holds**: since 2026-12-24 its files are mapped, with no limit of their own (AD-118).
The 4 MiB of rendered content and the 50 MB stay. An item with over 512 KiB of HTML is read from the index for
each request, and not rendered (AD-123).

Feature 18 left it to this feature to measure again once themes ask for rendered content (its research,
*Measured*). After 1,000 visits CI then read 59 MB and over HTTPS 56 MB, over the 50 MB of feature 18's
SC-005: about 10 MB of kept bodies took about 15 MB.

**Decision**: at most 4 MiB of rendered content instead of 32, and at most 4 MiB of the index in memory
instead of 8. The 50 MB stay. Measured on Linux with four processors, where CI reads about 5 MB more:

| Rendered and index, MiB | Idle after 1,000 visits | Idle over HTTPS | 95 % of answers within, five runs |
|-------------------------|-------------------------|-----------------|-----------------------------------|
| 32 and 8 | 53.8 MB | 50.6 MB | 3 to 10 ms |
| 4 and 8 | 47.2 MB | 49.8 MB | not measured |
| 4 and 4 | 38 MB | 41 MB | 5 to 12 ms |
| 2 and 4 | 35.7 MB | 38.3 MB | 7 to 12 ms |

The benchmarks of rebuilding the index and of resolving addresses take as many instructions as before.
**Cost**: a site whose popular items have more than 4 MiB of HTML renders some again, and an item with over
512 KiB of HTML (an eighth of the limit) is rendered for each request.

**Rejected**: a higher bound for an idle server (a small machine is the point of it); keeping nothing (each
page would render its Markdown); only the first change (over HTTPS too close to the bound on CI).

## R21. Files over HTTP/2

With a page for each address, feature 19's test of 50 visitors over HTTP/2 took 51 to 65 ms for 95 % of
answers on slow machines of CI, over the 50 ms of its SC-004. Most of the slowest answers are pictures: one of
300 KB was read in 19 pieces of 16 KiB, each a task of its own for the blocking threads.

**Decision**: the first piece stays 16 KiB, so an answer that nobody reads holds no more than before. Later pieces are
32 KiB. Measured on Linux with four processors, 95 % of answers within:

| | HTTP/1.1 | HTTP/2 |
|-|----------|--------|
| Before feature 25 | 2.1 ms | 8.9 ms |
| Feature 25, pieces of 16 KiB | 5.3 ms | 11.1 ms |
| Feature 25, up to 32 KiB | 5.4 ms | 8.9 ms |
| Feature 25, up to 64 KiB | 5.4 ms | 8.1 ms |

**Rejected**: up to 64 KiB. A visitor may have 200 answers that are not wholly sent, and two pieces of each in
memory: 25.6 MB, over the 16 MB of feature 19's SC-013. With 32 KiB it is 12.8 MB, as over 100 connections of
HTTP/1.1. A new attack in `https_timing`, which reads a part of each answer, adds 3.4 MB.

## R22. The rest of the time over HTTP/2

With R21, a slow machine of CI still took 50.2 ms for 95 % of answers during one attack, and 47.0 ms before any.
Measured on Linux with four processors, 95 % of answers over HTTP/2 within, each the median of nine rounds:

| | HTTP/2 |
|-|--------|
| R21 | 9.4 ms |
| Finalizing without a thread that may block, if nobody hears `response.sent` | 9.0 ms |
| The test's client takes as much at once as a browser | 7.5 ms |

**Decisions**:

- `RequestPhases::finalizes` says whether handlers run in *finalize*. If none do, the server finalizes a request where it
  is, instead of giving it to a blocking thread.
- The visitors of `https_timing` take as much at once as browsers do. They said nothing about it, so the server had to wait
  after each 64 KB until they read some. Chromium takes 6 MB of an answer and 15 MB of a connection
  (`net/http/http_network_session.cc`), and Firefox 12 MB (`network.http.http2.pull-allowance`). The limit of 50 ms and the
  attacks are the same as before. Visitors with small windows wait longer, which the test no longer shows. The tests of
  `adapter-http` still use the small windows.
