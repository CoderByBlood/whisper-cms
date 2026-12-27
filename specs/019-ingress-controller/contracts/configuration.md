# Contract: Configuration

## `site.toml`

```toml
[rate_limit]
requests_per_minute = 1200
burst = 600

[[cors]]
path = "/media/"
origins = ["https://app.example.com"]
```

| Setting | Type | Required | Default | Allowed values |
|---------|------|----------|---------|----------------|
| `rate_limit.enabled` | boolean | no | `true` | `false` switches the limit off |
| `rate_limit.requests_per_minute` | integer | no | `1200` | 1–1,000,000 |
| `rate_limit.burst` | integer | no | half of `requests_per_minute` | 1–1,000,000 |
| `cors` | array of tables | no | — | At most 100 |
| `cors.path` | string | yes | — | A path on the site, with the path of `site.base_address` if it has one; `/` there for the whole site |
| `cors.origins` | array of strings | yes | — | 1–100 origins, or `["*"]` |

## Instance settings

```toml
[server]
listen = "0.0.0.0:443"
additional_hosts = ["www.example.com"]

[server.automatic_certificate]
accept_terms = true              # https://letsencrypt.org/repository/
contact = "admin@example.com"
```

| Setting | Type | Required | Default | Allowed values |
|---------|------|----------|---------|----------------|
| `server.listen` | string | no | `127.0.0.1:8080` | As before |
| `server.http_listen` | string | no | port 80 of the same address when `listen` has port 443, otherwise `"off"` | An IP address and a port, or `"off"` |
| `server.additional_hosts` | array of strings | no | `[]` | At most 99 host names |
| `server.behind_proxy` | boolean | no | `false` | `true`: a proxy encrypts for visitors |
| `server.trusted_proxies` | array of strings | no | `["127.0.0.0/8", "::1"]` | At most 100 IP addresses and networks such as `10.0.0.0/8`; `[]` for none |
| `server.certificate.chain` | string | yes, in its table | — | A PEM file: the certificate, then its chain. Relative to the settings file |
| `server.certificate.key` | string | yes, in its table | — | A PEM file, readable by its owner only |
| `server.automatic_certificate.accept_terms` | boolean | yes, in its table | — | `true`; `false` is refused, with the address of the terms |
| `server.automatic_certificate.contact` | string | no | — | An e-mail address |
| `server.automatic_certificate.authority` | string | no | `https://acme-v02.api.letsencrypt.org/directory` | An `https://` address of an ACME directory |
| `server.automatic_certificate.authority_root` | string | no | — | A PEM file with the only root trusted for the authority |

### Combinations

| `listen` | Certificate | `behind_proxy` | Base address | Result |
|----------|-------------|----------------|--------------|--------|
| loopback | none | `false` or `true` | any | plain HTTP for this machine |
| others can reach it | none | `false` | any | refused: `unencrypted` |
| others can reach it | none | `true` | `https://` | plain HTTP for trusted proxies and this machine |
| others can reach it | none | `true` | `http://` | refused: `base_address_insecure` |
| any | one | `false` | `https://` | HTTPS |
| any | one | `false` | `http://` | refused: `base_address_insecure` |
| any | one | `true` | any | refused: `proxy_and_certificate` |
| any | both | any | any | refused: `two_certificates` |

`http_listen` with an address and `additional_hosts` without a certificate are refused as having no effect (`no_effect`); the same address for both ports as `same_port`; and an automatic certificate for a base address that
is an IP address or has no dot as `host_not_nameable`, as no authority gives one. An additional host that is the host of the base address is refused as `host_twice`.

## Problems

All are reported at once, each with its place, as `whisper validate` does, under existing codes: `wrong-type`, `invalid-value`,
`missing-setting`, `unknown-setting`, and `reserved-address` for a path below `/_whisper/`. A path or origin given twice is an
`invalid-value` that names the first. `rate_limit` and `cors` in the instance settings are reported as belonging in `site.toml`.

## Fingerprint

A file without these settings keeps its fingerprint. A setting written with its default value has the fingerprint of a file without it.

The problems of `server` are found when settings are read; those that need the base address, when the server starts. `whisper validate` reports both. Keys and their files' content never appear in a message.
