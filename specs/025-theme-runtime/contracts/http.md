# Contract: HTTP

Changes to `specs/018-server-runtime/contracts/http.md` for a site with an active theme.

| Request | Status | Headers | Body |
|---------|--------|---------|------|
| What visitors see, or an address of the theme's own | the theme's | `Cache-Control: no-cache` unless the theme says otherwise, `ETag`, the default policy, the theme's headers | the page |
| …with a matching `If-None-Match`, for a 200 | 304 | `ETag`, `Cache-Control`, `Content-Security-Policy`, `Vary` | none |
| A redirect of the theme | 301 or 302 | `Location`, `Cache-Control` as for the site's redirects | empty |
| Nothing there | the theme's, 404 unless it says otherwise | as a page | the page |
| Content, a listing, or an archive, and the theme gives no answer or there is none | 200 | `Cache-Control: no-store`, the default policy | the built-in page |
| Nothing there, and the theme gives no answer or there is none | 404 | the same | the built-in page |
| The theme's own address: its handler fails | 500 | `Cache-Control: no-store` | short page with a reference |
| …the theme is in quarantine | 503 | `Cache-Control: no-store`, `Retry-After` in seconds | short page |
| …no place in time | 503 | `Cache-Control: no-store`, `Retry-After: 1` | short page |
| A built-in page that cannot be made | 500 | `Cache-Control: no-store` | short page with a reference |
| `/assets/<path>` | as media | as media | the file |
| `/assets/<path>?v=<version>`, the right version | as media | `Cache-Control: public, max-age=31536000, immutable` | the file |

The row *Something visitors see, no theme*, 503, is gone. An address outside the base address, and a malformed one, are answered as today. A missing file of `media/` is *nothing there*.

**Headers a theme may set**: `Cache-Control`, `Content-Language`, `Content-Security-Policy`, `Cross-Origin-Opener-Policy`, `Link`, `Permissions-Policy`, `Referrer-Policy`, `Retry-After`, `Vary`, `X-Robots-Tag`.

- `Content-Security-Policy` is sent beside the default, `base-uri 'none'; object-src 'none'; frame-ancestors 'self'`, so it can only be stricter. A feed has `default-src 'none'; frame-ancestors 'none'; sandbox` instead (feature 31).
- `Vary` is added to that of CORS.
- Each may be given once, but for `Link` and `Vary`.
- `Content-Type` of a page is always `text/html; charset=utf-8`. That of a feed is `application/rss+xml; charset=utf-8` or
  `application/atom+xml; charset=utf-8` (changed on 2026-12-25 by feature 31). A theme cannot set it.
