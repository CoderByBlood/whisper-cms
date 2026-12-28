# Contract: HTTP

| Address | Answer |
| ------- | ------ |
| `<base>sitemap.xml` | 200, `application/xml; charset=utf-8`: all addresses, or an index |
| `<base>sitemap-items-<type>-<n>.xml`, `sitemap-terms-<taxonomy>-<n>.xml`, `sitemap-authors-<n>.xml`, `sitemap-site-<n>.xml` | 200, the same type; only when there is an index. Without such a file, the site's page for "not found" |
| `/robots.txt` | 200, `text/plain; charset=utf-8`; only without a path in the base address |
| `/favicon.ico` | 302 to the icon, if there is one; only without a path in the base address |
| `<base>wp-sitemap.xml`, `<base>wp-sitemap-….xml` | 301 to `<base>sitemap.xml`, if there is a sitemap and no redirect of the owner's |

All three kinds of files have `ETag`, `Cache-Control: no-cache`, and a `Content-Length`; `If-None-Match` gives 304. Only `GET` and `HEAD`. A query changes nothing. Plugins receive the events of these requests, and their proposals change nothing.

While the first sitemap after a change is written: 503 with `Retry-After: 10` and `Cache-Control: no-store`, for every address of a sitemap file. If another sitemap takes the place of the one that is asked for before its text was opened, the new one is given (since 2026-12-28, feature 39); only if that one is replaced as well, the answer is this 503. Never for robots.txt.

## robots.txt

```text
User-agent: *
Disallow: /_whisper/

User-agent: GPTBot
Disallow: /
Disallow: /_whisper/

Sitemap: https://example.com/sitemap.xml
```

Groups by name, in each `Allow` before `Disallow`, both sorted. Every group has the rules for all.

## Kept out

`X-Robots-Tag: noindex, nofollow` on every answer, whatever its status and whoever made it, beside what a theme or plugin says. robots.txt has no `Sitemap`, and the addresses of the sitemap have nothing.

## Telemetry

New outcomes: `sitemap`, `robots`, `sitemap_writing`; for the icon and the old addresses `redirect`. A span `whisper.sitemap.write` for each writing, with the reason (`none`: there is none to serve, `moment`, `retry`), the number of entries and files, how many each extension left out and added, and the outcome, `stored` or `failed`; never an address. The counter `whisper.sitemap.written` by outcome, by which SC-010 is measured. Lookups count in `whisper.extension.lookups`, by `outcome` and by who asks: `theme`, `plugin`, or `sitemap`; it takes the place of the present counter of themes.

At start, a line says whether the environment is public, and which one is. A line follows when a sitemap is stored, and one for each extension that was left out, with the reason.
