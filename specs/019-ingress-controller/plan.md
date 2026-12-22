# Implementation Plan: Ingress Controller with HTTPS and HTTP/2

**Branch**: `019-ingress-controller` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/019-ingress-controller/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative. It replaces the plan of the first version, whose design for
checking requests and limiting visitors it keeps.

## Summary

A pure function decides from the settings how a server serves, and there is no result in which visitors on other machines are served unencrypted (research R13). The server that exists, on
`hyper`, gains TLS by `rustls` and HTTP/2 (R12, R14, R15); Pingora was compared and not chosen (R12). Certificates are the operator's files, or obtained and renewed through a new adapter for certificate authorities,
on a thread of their own (R17 to R21). Every request of either protocol then passes the module `ingress`, which alone can make the request type that the answering code takes (R1), and which limits
each visitor's requests, connections, and share of the workers (R4 to R7, R16).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV),
functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `hyper` with its `http2` feature, `tokio-rustls`, `rustls`, `x509-parser`, `instant-acme`, `rcgen`; see the register.

**Storage**: the secrets store of feature 06 for automatic certificates and their keys. What is remembered about visitors is memory of one process.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: every combination of settings against the table of ways; laws of limits, attempts, and addresses as property tests.
- `application`: `KeepOwn` and `KeepAutomatic` with fakes and a clock that the test sets; every problem of the settings with its place.
- `adapter-http`: contracts/http.md row by row over HTTP/1.1, HTTPS, and HTTP/2; greetings and frames written byte by byte for what no library sends.
- `adapter-acme`: conformance suite against an authority in `testkit`, over HTTPS.
- `whisper`: end to end; timing tests for SC-003, 004, 010, 011, 013; benchmark `serving/request`.
- By hand in the Linux container, recorded in research.md: `testssl.sh`, `h2spec`, Pebble.

**Target Platform**: Server: macOS, Windows, Linux. The changed core crates still build for mobile.

**Project Type**: `domain`, `application`, adapters `adapter-http`, `adapter-acme` (new), `adapter-secrets`, `adapter-config`, binary `whisper`.

**Performance Goals**: p95 under 50 ms over HTTPS with either protocol, also beside one visitor who floods (SC-003, 011, 013); under 5 % more work for a request without encryption (SC-005); at most 16 MB for a million
addresses (SC-004); idle under 50 MB (SC-011).

**Constraints**: no visitor address leaves memory; no key leaves the secrets store or its file but into the handshake; no model on the request path; a valid certificate needs no network.

**Scale/Scope**: 1,000 connections, 100 requests on each HTTP/2 connection; 200,000 remembered visitors; 100 CORS rules; 100 host names.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: nothing is served to others unencrypted, and no setting permits it. It costs Performance a handshake for each connection and encryption, bounded by SC-005 and SC-011. Old browsers that cannot encrypt safely are shut out: safety wins. An existing server that listens for others in plain text does not start after the update; that is intended, and the message says what to do (R24). |
| 2 | Evidence that new abstractions are zero-cost | VIII | Static dispatch only. `serving/request` compared with the commit before; timing tests for encryption. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-acme` (adapter; depends on `application`, `domain`). Changed: `domain`; `application`; `adapter-http`, `adapter-secrets`, `adapter-config`; `whisper`. No edge between adapters: what they share is in the ports. |
| 4 | New `dyn` uses | II | None. The certificate is chosen from the greeting, so `rustls`' trait object for it is not needed. |
| 5 | New dependencies | III | See the register. |
| 6 | Data stores | IV | No new one. The secrets store holds one more secret. |
| 7 | Extension write paths | V | N/A. |
| 8 | No model on the request path | VI | Yes. `adapter-acme` is not on it; the module `ingress` is under a root of those rules. |
| 9 | Trust boundaries and capabilities | IX | The outermost boundary, now encrypted. Requests are parsed into a type only the controller makes. Forwarding headers count only from trusted proxies. Keys are read by a new reviewed reader (`CertificateKeeper`) and never given to extensions. New outbound connection: to the authority the operator accepted, only when they did. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: rate limit and CORS are in `site.toml`. How one machine serves, and its certificate, are its own and never in Git. No visitor address is stored (X.6). |
| 11 | Deterministic, no global mutable state | XI | Yes: rules are fixed at the start. A certificate is a credential, not configuration; replacing it changes no answer. The one in use is state of a `Server`. Start waits for the authority only when there is no certificate yet; then it is reported as not yet serving. |
| 12 | Administration local-first | XII | N/A; the server starts and serves without network with a valid certificate. |
| 13 | Tracing, typed errors, containment | XIII | Yes: XIII.4 is fulfilled here. Asking the authority has time limits, and its stored waits are the circuit breaker (R19). Each refusal, handshake, and attempt has its outcome in telemetry (R22). Stopping stays graceful for both protocols. |
| 14 | New `unsafe` | XIV | None. `aws-lc-rs`, the cryptography, contains C and assembly; it is in the tree since feature 07. |
| 15 | Pure logic, no panics, documented | XV | Yes: ways, attempts, and limits are pure functions with time as an argument. Locks in `adapter-http` only: visitors, their connections and answers, the certificate in use, waiting proofs. |
| 16 | Contracts and their tests | XVI | contracts/. New ports `CertificateUse`, `CertificateFiles`, `CertificateAuthority`, each with a fake and a conformance suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: limits are fields of `Limits`; the test authority can be told to fail in each way. |
| 18 | Platforms and how each is built and tested | XVIII | Server crates and acceptance tests on macOS, Windows, and Linux in CI. |
| 19 | Within core scope | Scope | Yes: it must come before any extension. |
| 20 | Quality targets affected | Targets | Request latency, idle footprint, startup (unchanged with a certificate), safety scenario S-03; by timing and contract tests. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none. **Extended:** timing tests, benchmarks, dependency graph (`instant-acme` only in `adapter-acme`, `rustls` not in the core). **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 03 (the certificate authority as a neighbour); 05 (components, `adapter-acme`); 06 (delivery; obtaining a certificate, a new flow); 07 (the four ways); 08 (encryption, ingress safety, privacy); 09 (AD-065 changed; AD-068 only the controller makes a request that can be answered; AD-069 visitors by address, in memory; AD-070 no way to serve others unencrypted; AD-071 `hyper` with `rustls`, not Pingora; AD-072 certificates kept by the server itself); 10 (S-03 made exact, new scenarios); 11 (TD-35 removed; new ones below); 12 (glossary). |

**After Phase 1 design**: unchanged; every row still holds.

New technical debt to record: each server counts visitors for itself; changed ingress settings rebuild the index; handshakes have no rate limit of their own beyond a visitor's 100 connections; the rights of
a key file are not checked on Windows; `testssl.sh`, `h2spec`, and Pebble are run by hand.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `RateLimit`, `VisitorAddress`, `TrustedProxies`, `Visitor`, `Origin`, `CorsRule`, `CorsRules`, `Permission` | domain | types | data-model.md |
| `ServingWay`, `SiteHosts`, `HostName`, `CertificateFacts`, `CertificatePair`, `Attempts` | domain | types | data-model.md |
| `CertificateUse`, `CertificateFiles`, `CertificateAuthority` | application | port traits | contracts/library-api.md |
| `KeepOwn::step`, `KeepAutomatic::{open, step}` | application | fn | contracts/library-api.md |
| `[rate_limit]`, `[[cors]]`, `[server]` | application | configuration | contracts/configuration.md |
| `IngressRules`, `Listening`, `ServingCertificates`, `Server::bind` and `run` (changed), `Limits` (extended) | adapter-http | types, fns | contracts/library-api.md |
| The HTTP interface | whisper | HTTP | contracts/http.md |
| `whisper serve` (output extended) | whisper | CLI | contracts/library-api.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `hyper` feature `http2` (`h2` 0.4.21) | adapter-http | HTTP/2 | The crate in use; `h2` is in the lock file. Known attacks have limits in it (R15) |
| `tokio-rustls` 0.26, `rustls` 0.23 | adapter-http | TLS | In the lock file, used for Git. Memory-safe; no weak method exists in it |
| `x509-parser` 0.18 | adapter-http | Names, issuer, and lifetime of a certificate | In the lock file for tests; no parser of our own for untrusted bytes |
| `instant-acme` 0.8.6 | adapter-acme | The protocol of certificate authorities | Maintained (release of this month), Apache-2.0; the one new package besides an older `base64` |
| `rcgen` 0.14 | adapter-acme | Certificate requests and proofs | In the lock file for tests |
| `rustls` 0.23, `serde_json`, `tokio` | adapter-acme | Trust in a private authority, the account's text, waiting | In use elsewhere |
| `h2` 0.4 | testkit (tests only) | A client that sends and limits frames as a test says | Already below `hyper` |

`cargo deny` was run with these: licences, advisories, and sources pass. Three reviewed `skip` entries are needed for second versions: `base64` 0.22 (`instant-acme`), `synstructure` 0.13 (`x509-parser`, build
only), `untrusted` 0.7 (`aws-lc-rs`). The last two are in the lock file today, for tests.

## Project Structure

### Documentation (this feature)

```text
specs/019-ingress-controller/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── configuration.md
│   ├── http.md
│   └── library-api.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/
│   ├── src/ingress.rs, src/ingress/{rate,visitor,cors}.rs, src/serving_way.rs, src/certificate.rs (new)
│   ├── src/configuration/{site,settings,fingerprint}.rs, src/secrets/name.rs
│   └── tests/it/{rate_limit,visitor_address,cors_rules,serving_way,certificate}.rs (new)
├── application/
│   ├── src/certificates/{ports,error,own,automatic,tell}.rs, src/configuration/{ingress,serving,way}.rs (new)
│   ├── src/configuration/{schema,validate}.rs, src/secrets/use_cases.rs, src/telemetry/catalogue.rs
│   └── tests/it/{ingress_config,server_settings,keep_certificate}.rs
├── adapter-config/src/render.rs (starter files)
├── adapter-secrets/src/pem.rs (new)
├── adapter-acme/ (new)
│   ├── src/{lib,order,proof,said}.rs
│   └── tests/it/
├── adapter-http/
│   ├── src/ingress.rs, src/ingress/{check,visitors,cors}.rs, src/tls.rs, src/tls/{certificate,handshake}.rs, src/{budget,plain}.rs (new)
│   ├── src/{server,connection,respond,pages,stream}.rs
│   └── tests/it/{ingress,rate_limit,proxies,cors,https,http2,plain_port,certificates}.rs (new)
├── testkit/
│   ├── src/acme.rs (new), src/{fakes,conformance}/certificate_{use,files,authority}.rs (new)
└── whisper/
    ├── src/serve.rs, src/certificate.rs (new), src/secret.rs
    └── tests/it/{serve_ingress,serve_https,serve_automatic,serve_timing,https_timing}.rs, tests/benchmarks/serving.rs
docs/
├── https.md (new), configuration.md, usage.md, secrets.md, observability.md, changelog.md, engineering-standards.md, features.md
├── flows/ (delivery changed; certificate new)
└── arc42/03, 05–12
```

**Structure Decision**: One new crate. `adapter-acme` is apart from `adapter-http` because it talks to the outside and brings an HTTP client, neither of which belongs where visitors are answered. TLS for visitors
stays in `adapter-http`, as it is part of one connection's life. What fits is taken from the stash of the first version and reviewed against these contracts.

## Complexity Tracking

No deviation from the constitution.

**Spec wording changed by this plan**, approved with it on 2026-12-19 and applied to spec.md:

1. FR-035: renewal begins *at the latest* when a third of the lifetime is left, and earlier when the authority advises it, for example because it has to withdraw certificates (R19).
2. FR-036, FR-040, and an edge case: over HTTPS, a request whose host is neither the site's nor an additional one is refused (421), as a client can open a connection for one name and then ask for another. The health address is exempt (R14).
3. FR-005: over HTTP/2, a request with a body ends that request and not the connection, which carries others (R15).
4. FR-030: the rights of the key file are checked on macOS and Linux. On Windows this is not possible without `unsafe`, as already for the secrets store's key file; the documentation says how to set them (R17).
5. FR-042: besides a quarter of the workers, one visitor has at most 200 answers begun and not wholly sent; more wait (R16).
6. FR-028: the plain port, and empty refusals of unreadable requests, do not carry the instruction, as the standard forbids it without encryption (R24).
