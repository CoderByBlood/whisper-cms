# Contract: HTTP

`POST /_whisper/repository/notice`

| Request | Answer |
| ------- | ------ |
| Right proof | `202`, no body |
| Missing, malformed, repeated, wrong, or outdated proof | `401`, the same for each |
| Larger than 25 MB, stated or sent | `413` |
| Slower than 30 s | `408` |
| Four others are being read | `503` with `Retry-After` |
| Any other method | `405` with `Allow: POST` |
| Notices are not set up | `404`, the same as any address without anything |
| Over the plain port of a server with a certificate | The way to HTTPS, as for every address |

No answer depends on the repository, on whether something was new, or on what a fetch did. All have `Cache-Control: no-store`, but for the `404`, which has the `no-cache` of every address without anything. The checks of the ingress controller come first: hosts, limits for each visitor, repeated headers. The body is not parsed, and the type of its content does not matter.

**Every other address**: a request is answered from the state that was served when it began. After a commit is taken up, `ETag` differs exactly if the bytes differ, and `If-None-Match` with a former tag gets the new answer.

**`GET /_whisper/health`** is unchanged, whatever waits.
