# CLI Contract: Redirects

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

## `whisper validate` (changed)

| Code | Where | Example message |
| ---- | ----- | --------------- |
| `redirect-loop` | `site.toml`, `redirects[0]` | `` `/a/` → `/b/` → `/a/` is a loop `` |
| `redirect-loop` | `site.toml`, `redirects[0]` | `` `/a/` goes through more than 10 redirects `` |
| `duplicate-redirect` | `site.toml`, `redirects[4].from` | `` `/Old-Shop` is also redirected by `redirects[1]` `` |
| `bad-redirect` | `site.toml`, `redirects[2].from` | `` `redirects[2].from` must not be the home address, which cannot be redirected `` |
| `bad-redirect` | `site.toml`, `redirects[2].to` | `` `redirects[2].to` must not lead below the address it redirects, which it covers `` |
| `insecure-address` | `site.toml`, `redirects[3].to` | as for other addresses |
| `credential-in-address` | `site.toml`, `redirects[3].to` | as for other addresses |
| `redirect-hides-content` | `site.toml`, `redirects[5].from` | `` `/about/` is the address of `content/pages/about.md` ``; also for the search page and feeds (features 30, 31) |
| `reserved-address` | `site.toml`, `redirects[6].from` | `` `redirects[6].from` is the address of a file that WhisperCMS writes, `robots.txt` `` (feature 38) |

Each has a help text. Exit statuses are unchanged.

## `whisper rebuild-index` (changed)

Reports the redirects stored: `…, 3 declared and 12 automatic redirects from 3f2a… (schema 7)`.
JSON gains `declared_redirects` and `automatic_redirects`.

## `whisper address resolve` (changed)

```text
$ whisper address resolve /2026/12/17/hello/
redirect  automatic, permanent  post 2026/hello-world  https://example.com/2026/12/17/hello-world/

$ whisper address resolve /sale/
redirect  declared, temporary  https://shop.example.net/winter/
```

JSON: `outcome` stays `found`, `redirect`, or `not_found`. A `redirect` gains `reason`
(`canonical`, `declared`, `automatic`, or, since feature 38, `wordpress`, from an address of
WordPress's sitemap to the sitemap) and `permanent`. `address` is the final address; `target`
and `page` are absent when it names nothing the site knows.

## `whisper redirect list [--at MOMENT] [--format human|json]` (new)

```text
$ whisper redirect list
/2026/12/17/hello/  automatic  permanent  https://example.com/2026/12/17/hello-world/  since 3f2a9c41d07e
/docs/v1/*          declared   permanent  https://example.com/docs/
/old-shop/          declared   permanent  https://example.com/shop/  (leads nowhere)
```

JSON follows `docs/schemas/redirect-list.schema.json`:

```json
{"outcome": "listed", "commit": "…", "moment": "2026-12-18T00:00:00Z", "redirects": [
  {"from": "https://example.com/2026/12/17/hello/", "reason": "automatic", "permanent": true,
   "below": false, "to": "https://example.com/2026/12/17/hello-world/", "leads": true,
   "since": "3f2a9c41…"}]}
```

An address with both kinds (an archive's old address that is also declared) is listed once for each.

`to` is absent for an automatic redirect none of whose holders visitors see at the moment. Exit
statuses and refusals are those of `whisper content list`.
