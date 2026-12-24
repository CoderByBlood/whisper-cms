# Contract: HTTP

Addresses are from the top of the host: `https://example.com/_whisper/plugins/acme/shop/orders/17`. A slash at the end makes no difference.

## Refused before the plugin runs

In this order, after all checks of ingress:

| Status | When |
|--------|------|
| 404 | below `/_whisper/`, and neither the server's nor a registered endpoint's; every method |
| 405 with `Allow` | endpoints are there, but none with this method |
| 503 | the endpoint's secret is not there |
| 413 | the stated length is over the endpoint's limit |
| 401 | a proof that is wrong without looking at the message |
| 413 | more arrived than the limit |
| 408 | the message took more than 30 seconds |
| 503 with `Retry-After` | no room: 4 MiB of messages for one caller, 64 MiB for all |
| 401 | a proof that does not fit the message |
| 503 with `Retry-After` | no place within a second, or the plugin is in quarantine |

Each is a short page of the server's own that names neither plugin nor reason. All 401 are equal to the byte and have `WWW-Authenticate: Proof`. A failed handler gives 500 with a reference that the log has too. After a message that was not read, and after every 401, the connection is closed; over HTTP/2, only the request ends.

## What a plugin can answer

| | |
|---|---|
| Statuses with or without content | 200, 201, 202, 400, 403, 404, 409, 410, 422, 429, 503 |
| Status without content | 204 |
| Redirects | 301, 302, 303 (unless given), to a path on the site below its base address, with or without a query |
| Text types, which must be UTF-8 and get `; charset=utf-8` | `text/plain`, `text/csv`, `text/calendar`, `application/json`, `application/problem+json`, `application/feed+json`, `application/rss+xml`, `application/atom+xml`, `image/svg+xml` |
| Types of bytes | `image/png`, `image/jpeg`, `image/gif`, `image/webp`, `image/avif` |
| Headers, each once | `Cache-Control` (as for themes), `Content-Language`, `Retry-After`, `Vary`, `X-Robots-Tag` |
| Size | content 1 MiB, head 16 KiB |

Every answer also has, and no plugin can change:

```text
X-Content-Type-Options: nosniff
Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox
Referrer-Policy: no-referrer
```

`Cache-Control` is `no-store` unless the plugin sets it, and always when the endpoint needs a proof. A 200 to `GET` has an `ETag`, and `If-None-Match` with it gives 304. `HEAD` runs the handler and sends no content. The site's CORS rules apply to `GET` as everywhere. A request at an additional host is sent to the site, with 308 for a `POST`, so that its message is sent again. In development mode, `X-Whisper-Handlers` names the handlers that ran.
