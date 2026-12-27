# Contract: HTTP

Adds to and, where it says so, replaces [that of feature 18](../../018-server-runtime/contracts/http.md). Checks run in this order, and the
first that fails decides. They hold for HTTP/1.1 and HTTP/2 and in every way of serving; rows 2 and "Connection: close" are about HTTP/1.1.

| # | Request | Status | Headers besides `Content-Type`, `Content-Length`, `Date` | Body |
|---|---------|--------|------------------------------|------|
| 1 | A connection above 100 of one visitor address | closed | — | — |
| 2 | A head that is not HTTP, states two different lengths, or has an encoding other than `chunked` | 400 | `Connection: close` | empty |
| 2 | A head over 16 KiB or with more than 100 headers | 431 | `Connection: close` | empty |
| 3 | A visitor without allowance, except at `/_whisper/health` | 429 | `Retry-After: SECONDS`, `Cache-Control: no-store` | short page |
| 4 | No `Host` (HTTP/1.1), several, or an invalid one; `Origin`, `Range`, `If-Range`, or `Access-Control-Request-Method` more than once | 400 | `Cache-Control: no-store` | short page |
| 4 | Over HTTPS: a host that is neither the site's nor an additional one, except at `/_whisper/health` | 421 | `Cache-Control: no-store` | short page |
| 5 | An address over 8 KiB, query included | 414 | `Cache-Control: no-store` | short page |
| 6 | A stated body over 1 MiB | 413 | `Cache-Control: no-store`, `Connection: close` | short page |
| 7 | `OPTIONS` with `Origin` and `Access-Control-Request-Method` | 204 | `Cache-Control: no-store`, and when permitted the headers below | none |
| 8 | Below `/_whisper/`, but not the health address: no endpoint of a plugin has this address | 404 | as in feature 18 | short page |
| 8 | …an endpoint has it, but not with this method | 405 | `Allow`: the methods of the endpoints there, `Cache-Control: no-store` | short page |
| 8 | Elsewhere: another method than `GET` and `HEAD` | 405 | `Allow: GET, HEAD`, `Cache-Control: no-store` | short page |
| 9 | `/_whisper/health` | as in feature 18 | | |
| 10 | Over HTTPS: an additional host | 301, or 308 for another method than `GET` and `HEAD`, which only endpoints have | `Location`: the same path and query at the base address's origin | short page |
| 11 | An endpoint of a plugin | as in [feature 27](../../027-plugin-endpoints/contracts/http.md) | | |
| 11 | Anything else | as in feature 18 | | |

The rows about endpoints, and 308, are of 2026-12-24 (feature 27, AD-105).

- `Retry-After` is 1 or more, and a request after that time is answered.
- A request with a body, of any size, closes its connection; the body is not read. Only an endpoint of a plugin reads one, and
  then the connection stays open (changed on 2026-12-24 by feature 27, AD-106).
- A length stated twice with the same value counts once. A length beside `chunked` is ignored.
- A request that `hyper` could not read (2) uses no allowance.
- Without a certificate, the host is checked for its form only and changes no answer.
- When the base address is `https://`, every answer of rows 3 to 11 has `Strict-Transport-Security: max-age=31536000`. The plain port never sends it.

## Connections

| Connection | Result |
|------------|--------|
| Behind a proxy: neither from a trusted proxy nor this machine | closed, nothing sent |
| HTTPS port: plain HTTP, TLS 1.1 or older, or no common method | closed, at most a TLS alert sent |
| HTTPS port: a name that is not one of the site's | alert `unrecognized_name` |
| HTTPS port: no certificate yet | a TLS alert |
| Greeting and handshake not finished in 15 s | closed |
| Finished | HTTP/2 when the client offers it, otherwise HTTP/1.1 |

## The plain port beside HTTPS

Rows 1 to 6 (without 421) and 8 first; then:

| Request | Status | Headers |
|---------|--------|---------|
| `/.well-known/acme-challenge/TOKEN` while that token is waited for | 200, the proof | `Cache-Control: no-store` |
| Anything else, the health address included | 301 | `Location`: the same path and query at the base address's origin |

## HTTP/2

- `:authority` and `Host`: one must be there; when both are, they must mean the same host and port; otherwise 400.
- A head over 16 KiB is 431. A malformed request ends its stream with an error, and uses no allowance.
- Where HTTP/1.1 closes the connection because of a body, only the stream ends.
- At most 100 requests at a time are announced. A connection is closed as in research R15.
- When the server stops, `GOAWAY` is sent, and requests in progress are answered.

## CORS

| Request | Added headers |
|---------|---------------|
| No rule covers the address | none |
| A rule for every origin | `Access-Control-Allow-Origin: *`, `Access-Control-Expose-Headers` |
| A rule that names origins, from one of them | `Access-Control-Allow-Origin: ORIGIN`, `Access-Control-Expose-Headers`, `Vary: Origin` |
| A rule that names origins, from another or without `Origin` | `Vary: Origin` |
| Advance question that a rule permits | `Access-Control-Allow-Origin`, `Access-Control-Allow-Methods: GET, HEAD`, `Access-Control-Allow-Headers: If-None-Match, If-Range, Range`, `Access-Control-Max-Age: 600`, and `Vary: Origin` when the rule names origins |

- `Access-Control-Expose-Headers` is `Accept-Ranges, Content-Range, ETag, Retry-After`.
- They are added to every answer of rows 3 to 9, refusals and the health address included. A request with several `Origin` headers
  counts as one without. An address that cannot be read is covered by a rule for the whole site only.
- `Access-Control-Allow-Credentials` is never sent.
