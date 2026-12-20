# Quickstart: Ingress Controller with HTTPS and HTTP/2

Prerequisites: a site as in [feature 18's quickstart](../018-server-runtime/quickstart.md), and `curl`. Expected answers are those of
[contracts/http.md](contracts/http.md).

1. **Ordinary requests**: start `whisper serve`; `curl -i http://127.0.0.1:8080/` answers as before. The log warns once that a request came
   without `X-Forwarded-For`.
2. **Bad requests**: `curl -i -X POST …/` is 405; `curl -i -H 'Host:' …/` is 400; `curl -i -H 'Host: a b' …/` is 400; an address of 9,000 characters
   is 414; `curl -i -H 'Content-Length: 2000000' …/` is 413.
3. **Rate limit**: commit `[rate_limit]` with `requests_per_minute = 60` and `burst = 5`, and restart. Six requests with
   `-H 'X-Forwarded-For: 203.0.113.7'`: the sixth is 429 with `Retry-After: 1`. With `203.0.113.8` it is answered. After a second the first
   is answered again. `/_whisper/health` always answers.
4. **Made-up addresses**: with `trusted_proxies = []` in the instance settings, the header makes no difference: the sixth request is 429 whatever it says.
5. **CORS**: commit a rule for `/media/` and `https://app.example.com`. A file asked for with `-H 'Origin: https://app.example.com'` has
   `Access-Control-Allow-Origin`; with another origin only `Vary: Origin`; a page has neither.
6. **Advance question**: `curl -i -X OPTIONS` with that origin and `-H 'Access-Control-Request-Method: GET'` is 204 with what is permitted.
7. **Mistakes**: set `burst = 0` and an origin with a path; `whisper validate` reports both with their places, and the server does not start.
8. **Not unencrypted**: `whisper serve --listen 0.0.0.0:8080` does not start, and names the four ways on.
9. **One's own certificate**: make one for `localhost` with `openssl`, name it in `[server.certificate]`, set `listen = "127.0.0.1:8443"`, `http_listen = "127.0.0.1:8081"`, and the base address
   `https://localhost:8443`. `curl --cacert … -i https://localhost:8443/` answers with `HTTP/2` and `strict-transport-security` (503 for a page while there are no themes, 200 for a file under `/media/`); with `--http1.1` the same. `curl -i http://localhost:8081/a` is 301 to `https://localhost:8443/a`.
   `curl -k --resolve other.test:8443:127.0.0.1 https://other.test:8443/` fails in the handshake. `chmod 644` on the key: the server does not start.
10. **Replace it**: write a new certificate and key over the files. Within a minute `openssl s_client` shows the new one. Write rubbish: the old one stays, with a warning.
11. **Automatic**: in the Linux container, run Pebble, and name it as `authority` with its `authority_root`. The server starts, obtains, and serves. Start it again: it does not ask. Stop Pebble and start the server with another additional name: it says why it waits, and until when.
12. **Behind a proxy**: `listen = "0.0.0.0:8080"`, `behind_proxy = true`. From another machine or container, the connection is closed; after naming its address in `trusted_proxies`, it is answered.
13. **Independent check**: in the Linux container, `testssl.sh` rates no version, method, or setting weak, and `h2spec -t -k` passes, apart from up to three tests that send a mistake after a request was already answered (see research.md, Measured values).
14. **Gates**: `cargo xtask check` passes.
