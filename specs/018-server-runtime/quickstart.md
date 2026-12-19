# Quickstart: Server Runtime

Contracts: [whisper-cli.md](contracts/whisper-cli.md), [http.md](contracts/http.md),
[library-api.md](contracts/library-api.md).

**Prerequisites**: a release build, and a site made by `whisper init` with signed commits and
`trusted_commit` set, holding two posts, a draft, a post scheduled two minutes ahead, a redirect, and
`media/a.png`.

## 1. Start (US1)

1. `whisper serve` prints the steps and the address; the second start says that the index is `reused`.
2. Break one thing at a time: a byte of a Git object, a title in `site.toml`, a post's date. Each start is refused
   with its status, and `curl http://127.0.0.1:8080/` cannot connect.
3. Start a second server with another site on the same address: exit 69.

## 2. Addresses (US2)

| `curl -i` | Answer |
|-----------|--------|
| a post | 503, "no theme" page, without the title |
| the same without the last `/`, with `?a=1` | 301 to the address with `?a=1` |
| the draft, and an address that names nothing | 404, the same bytes |
| the scheduled post, before and after its time | 404, then 503 |
| `-X POST` | 405 with `Allow: GET, HEAD` |

## 3. Media (US3)

`curl -i http://127.0.0.1:8080/media/a.png` gives the file and an `ETag`; with that in `If-None-Match`, 304; with
`-r 0-99`, 206 and 100 bytes. Change the file without committing: the answer stays the same.

## 4. Health and stopping (US4, US5)

`curl -i http://127.0.0.1:8080/_whisper/health` gives 200. Start a slow download
(`curl --limit-rate 100k`), press Ctrl+C: the download completes, a new `curl` is refused, and the status is 0.
Press Ctrl+C twice: it ends at once.

## 5. Rendering once (US6)

`cargo nextest run -p application -E 'test(serving)'` and `cargo nextest run -p adapter-cache`.

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, and `cargo make check-diagrams`.
