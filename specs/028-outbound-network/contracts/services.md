# Contract: Calls to Services

## A call

| Part | Rule |
|------|------|
| Service | one that is declared and granted, as it is written in the manifest |
| Method | `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`; no message with `GET` and `HEAD` |
| Path | with the query; begins with `/`, at most 8,192 visible ASCII characters without `#` and `\`. Those that no address may have (`"`, `<`, `>`, `^`, `` ` ``, `{`, `|`, `}`) are sent as `%3C` and the like |
| Headers | at most 40 with 16 KiB; names are tokens, values visible ASCII, spaces, and tabs |
| Message | at most 1,048,576 bytes |
| Note | at most 4,096 bytes of UTF-8; never sent |
| Time | 1 to 30 s, 30 unless given; for a `wait` at most what is left of 2.5 s |

## Headers

Refused: `host`, `connection`, `keep-alive`, `content-length`, `transfer-encoding`, `te`, `trailer`, `upgrade`, `expect`, `http2-settings`, `accept-encoding`, `user-agent`, `via`, `forwarded`, every `x-forwarded-…` and `proxy-…`, `x-real-ip`, and the header that carries the service's key.

Added: `Host`, `Connection: close`, `User-Agent: WhisperCMS (<publisher>/<name>)`, `Accept-Encoding: identity`, `Content-Length`, and the key.

## An answer

Every status from 200 to 599 is an answer, a redirect too. At most 100 headers with 64 KiB, and 1,048,576 bytes of content. Header values that are no UTF-8 are left out. `Set-Cookie` is given to the plugin and not kept.

## Failures

| Kind | When | Repeated |
|------|------|----------|
| `not-permitted` | the name leads only to addresses that the grant does not permit; not known behind a proxy | no |
| `not-found` | the name leads nowhere | yes |
| `no-proxy` | the proxy of the server is not reached, or refuses the call | yes |
| `no-connection` | nobody answers at the addresses, within 5 s | yes |
| `bad-certificate` | the service cannot prove its name, or cannot encrypt | yes |
| `timed-out` | the time is over | if nothing was sent, or the call can be repeated |
| `broken-off` | the connection ended before the answer did | if the call can be repeated |
| `too-large` | the answer exceeds a limit | no |
| `bad-answer` | no HTTP, or compressed | no |
| `gave-key` | the key is in the answer | no |
| `no-key` | the server does not have the key | no |
| `paused` | the service failed 5 times in a row, and the pause is not over | no |

A call that is due again while its service is paused is not made again, and ends with its last result. The statuses 502, 503, and 504 are repeated too, if the call can be, and the last one is the answer. A call can be repeated with `GET`, `HEAD`, `PUT`, and `DELETE`, or when it says `repeat`. Repeats come after 2 and 10 seconds. A service can therefore get a call up to three times.

## Limits

Those of [research R11](../research.md#r11-room), waiting of [R8](../research.md#r8-waiting), and pauses of 30 s, doubling up to 10 min.
