# Contract: HTTP

HTTP/1.1 and 1.0, without encryption. `GET` and `HEAD`; a `HEAD` answer has the headers of `GET` and no body.

| Request | Status | Headers besides `Content-Type`, `Content-Length`, `Date` | Body |
|---------|--------|------------------------------|------|
| `/_whisper/health`, serving | 200 | `Cache-Control: no-store` | `healthy` |
| `/_whisper/health`, finishing, on an open connection | 503 | `Cache-Control: no-store`, `Connection: close` | `unhealthy` |
| Another method | 405 | `Allow: GET, HEAD` | short page |
| A malformed path | 400 | `Cache-Control: no-cache` | short page |
| Outside the base address; nothing there; a hidden item | 404 | `Cache-Control: no-cache` | short page, always the same |
| Something visitors see, no theme | 503 | `Cache-Control: no-store` | "This site has no theme installed yet." |
| A redirect for good | 301 | `Location`, `Cache-Control: max-age=3600` | empty |
| A redirect for now | 302 | `Location`, `Cache-Control: no-cache` | empty |
| A media file | 200 | `ETag`, `Accept-Ranges: bytes`, `Cache-Control: no-cache` | the file |
| …with a matching `If-None-Match` | 304 | `ETag`, `Cache-Control: no-cache` | none |
| …with one satisfiable `Range` (and a matching `If-Range`, if given) | 206 | as 200, `Content-Range` | the part |
| …with a range outside the file | 416 | `Content-Range: bytes */SIZE` | short page |
| …with several ranges, or a range that is malformed | 200 | as 200 | the file |
| An internal error | 500 | `Cache-Control: no-store` | short page with a reference, `7f3a9c21-42` |
| A head over 16 KiB | 431 | `Connection: close` | empty |
| A head that is not HTTP | 400 | `Connection: close` | empty |

- Every answer but the last two has `X-Content-Type-Options: nosniff`.
- Short pages are HTML without script, style, or address, and have
  `Content-Security-Policy: default-src 'none'`.
- Media that could run script (HTML, XHTML, SVG, XML) has
  `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox`.
- No answer names the program or its version.
- A request's body is not read; the connection closes after the answer.
- `Range` applies to `GET` only, as RFC 9110 says: a `HEAD` answer is that of the whole file.
- A file is found by its composed name, however its own name writes its accents.
- `Host` and every `Forwarded` header are ignored.
