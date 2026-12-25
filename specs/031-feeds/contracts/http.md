# Contract: Feeds over HTTP

| Request | Answer |
| ------- | ------ |
| `GET /feed/` | 200, the site's posts as RSS 2.0 |
| `GET /feed/atom/` | 200, the same as Atom 1.0 |
| `GET /category/sailing/feed/`, `/tag/…/feed/`, `/author/ana/feed/`, `/recipes/feed/`, each also with `atom/` | 200 if the archive or listing exists, else 404 |
| `GET /feed/rss2/`, `/feed/rss/`, `/feed/rdf/`, also below archives | 301 to the RSS feed |
| `GET /?feed=rss2`, `rss`, `rdf`, `atom` | 301 to the site's feed, without this parameter |
| `GET /feed` | The redirect to the form with `/` that listings have |
| A feed below a page, an item, a date, a search, or a numbered page | 404 |
| The feed of an archive whose address leads elsewhere on the site | The same redirect, to the feed there |
| With `If-None-Match` and the present version | 304 without a body, under 1 KB |
| `HEAD` | The headers of `GET` |
| Other methods | Refused as on every page |
| No place within a second | 503 with `Retry-After: 1` |
| A theme's own feed address, and the theme fails | 500 with the short HTML error page, not a feed |
| A plugin's accepted status | That status with a short text, not a feed |

**Headers**: `Content-Type: application/rss+xml; charset=utf-8` or `application/atom+xml; charset=utf-8`; `ETag`; `Cache-Control: no-cache`; `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'; sandbox`; `X-Content-Type-Options: nosniff`. Extensions can add headers as on pages, but never change the type or loosen the policy.

**Built-in pages** and the starter theme have in their head

```html
<link rel="alternate" type="application/rss+xml" title="Example" href="/feed/">
<link rel="alternate" type="application/atom+xml" title="Example" href="/feed/atom/">
```

and on a listing or an archive that has feeds also its own.

**Telemetry**: the spans and metrics of pages, with the route `feed`, and the outcome `feed_busy` for the 503; a built-in feed counts as `built_in`, and a status of a plugin as `not_found`; why a theme's feed was not used is logged with the rule that it broke and its line and column.
