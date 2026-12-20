# Data Model: Ingress Controller with HTTPS and HTTP/2

Types are in `domain::ingress` unless another place is given, immutable, and checked when made. Errors are `InvalidValue`.

## RateLimit

| Field | Type | Rule |
|-------|------|------|
| `RateLimit.requests_per_minute` | whole number | 1–1,000,000. Default 1,200 |
| `RateLimit.burst` | whole number | 1–1,000,000. Default half of `requests_per_minute`, rounded up |

A site has one, or none when `rate_limit.enabled` is `false`.

`RateLimit::admit(full_at, now)`: `full_at` is when the visitor's allowance is full again, from 0 on. Gives the new one, or how long to wait.

Laws:
- In any span `d`, at most `burst + d · requests_per_minute / 60 s` requests are admitted.
- A visitor who asks no more often than the rate is always admitted.
- After waiting as long as told, the next request is admitted; a moment earlier it is not.
- A refusal changes nothing.

## VisitorAddress

An IPv4 address, or the first 64 bits of an IPv6 address. An IPv6 address that stands for an IPv4 address is that one. It has no `Display`,
and its `Debug` hides it, so it cannot reach a log by accident.

## TrustedProxies

| Field | Type | Rule |
|-------|------|------|
| `TrustedProxies.networks` | list of networks | At most 100. Each an IP address, or one with `/` and the number of its fixed bits (0–32 or 0–128), where the other bits are 0. Default `127.0.0.0/8`, `::1` |

`TrustedProxies::visitor(peer, forwarded)` gives a `Visitor`:

| `peer` | `forwarded` | Result |
|--------|-------------|--------|
| not trusted | anything | `Known(peer)` |
| trusted | from the right, the first entry that is not trusted is an address | `Known` of it |
| trusted | every entry is a trusted address | `Known` of the leftmost |
| trusted | empty, or an entry that cannot be read comes first | `Unknown` |

An entry is an address, an IPv4 address with a port, or an IPv6 address in brackets with or without a port.

## Origin

`http` or `https`, a host, and a port unless it is the scheme's own: written as browsers send it (`https://app.example.com`). A path other than `/`, a query, a
fragment, a user name, another scheme, and `null` are refused.

## CorsRule and CorsRules

| Field | Type | Rule |
|-------|------|------|
| `CorsRule.path` | `Address` | As `from` of a redirect, but `/` is allowed; not below `/_whisper/` |
| `CorsRule.origins` | every origin, or a set of `Origin` | 1–100 origins, each once; `"*"` stands alone |
| `CorsRules.rules` | list of `CorsRule` | At most 100; no two with the same path |

`CorsRules::of(address)`: the rule with the longest path that covers `address`, by whole segments.
`CorsRule::permits(origin)`: `Everyone`, `This`, or `No`. The text of a request's `Origin` is compared as it is, since browsers send the normal form.

## Serving (`domain::serving_way`)

| Field | Type | Rule |
|-------|------|------|
| `ServerSettings.listen` | address and port | As before. Default `127.0.0.1:8080` |
| `ServerSettings.http_listen` | address and port, `off`, or not given | Only with a certificate; not the same as `listen` |
| `ServerSettings.certificate` | `CertificateSource`, or not given | One's own or automatic, never both |
| `ServerSettings.behind_proxy` | boolean | Default `false`; not with a certificate |
| `ServerSettings.additional_hosts` | list of `HostName` | At most 99, each once, none the base address's; only with a certificate |
| `CertificateSource::Own` | `chain`, `key`: absolute paths | Both required |
| `CertificateSource::Automatic` | `contact`: e-mail address or none; `authority`: `https://` address; `authority_root`: absolute path or none | Exists only when the terms are accepted. `authority` defaults to Let's Encrypt |
| `HostName` | text | A DNS name in lower case, at most 253 characters, labels of at most 63; no IP address, no `*` |

`ServingWay::of(settings, base_address)` gives one of:

| Way | Holds |
|-----|-------|
| `SameMachine` | `listen`, a loopback address |
| `Encrypted` | `listen`, `http_listen` or none, `CertificateSource`, `SiteHosts` |
| `BehindProxy` | `listen`, `TrustedProxies` |

or every `WayProblem` there is: `Unencrypted`, `BaseAddressInsecure`, `ProxyAndCertificate`, `HostNotNameable` (automatic, with an IP address or a name without a dot), `NoEffect { setting }`,
`SamePort`, `HostTwice` (an additional host that is the base address's). No way holds an address that other machines reach, and serves the site there in plain text to more than proxies.

`SiteHosts`: the base address's host and the additional ones. `SiteHosts::role(host)`: `Site`, `Additional`, or `Unknown`, without letter case.

## Certificate (`domain::certificate`)

| Field | Type | Rule |
|-------|------|------|
| `CertificateFacts.names` | list of text | As in the certificate, also wildcards |
| `CertificateFacts.issuer` | text | For people |
| `CertificateFacts.not_before`, `CertificateFacts.not_after` | moments | `not_before` < `not_after` |

`CertificateFacts::renew_from()`: `not_after` less a third of the lifetime. `CertificateFacts::state(now)`: `NotYet`, `Current`, `Due`, `LastDays` (7 days), `Ended`.

`CertificatePair`: the chain (PEM, at most 48 KiB) and the key (`SecretValue`, at most 8 KiB). No `Display`; `Debug` hides the key.

## Attempts (`domain::certificate`)

| Field | Type | Rule |
|-------|------|------|
| `Attempts.failures` | whole number | 0 after a success |
| `Attempts.not_before` | moment | Nothing is asked earlier |

`Attempts::due(facts, advised, now)`: whether to ask now, or when. `Attempts::failed(now, have_certificate, told)`: the next ones (research R19).

Laws:
- Between two attempts there is at least 1 minute, and after the third failure in a row at least an hour.
- With a valid certificate in use, at least a day after the fourth.
- `not_before` never precedes what the authority told.
- Asked at any moments, and started again at any of them, the attempts are the same.

## What is stored (`tls.automatic` in the secrets store)

| Field | Type | Rule |
|-------|------|------|
| `Kept` as text | lines, the first `format 1`, the chain last | Another format: refused, naming a newer release |
| `Kept.authority`, `Kept.names` | text, list | Others than in the settings: attempts and certificate begin anew; the account only with another authority |
| `Kept.account` | text of the adapter | None before the first attempt |
| `Kept.pair` | `CertificatePair` | None before the first success |
| `Kept.attempts` | `Attempts` | |

States: nothing → waiting for the first certificate → current → due → current …; a failure stays in its state with more attempts; `Ended` is in use until replaced.

## In `adapter-http` (private)

- **Arrival**: the peer, the port it came to (`Site`, or `Plain` beside HTTPS), the protocol, and whether it is encrypted.
- **Admitted**: the method (`GET` or `HEAD`), path, query, and the headers the server uses. Only the ingress module makes it.
- **Refusal**: a reason; gives its page and its outcome's name.
- **Visitors**: visitor address → `full_at`; at most `Limits::visitors`.
- **Open connections**: visitor address → count; an entry goes when its last connection closes.
- **Current certificate**: the `rustls` form of the pair in use, replaced as a whole.
- **Proofs**: host name or token → what the authority asks for; only while an attempt runs.
- **Answers in preparation and in progress**: visitor address → counts.
- **Connection budget**: bytes read and written, requests, cancelled and finished answers, last progress.
