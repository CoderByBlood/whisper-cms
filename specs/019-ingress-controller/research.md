# Research: Ingress Controller with HTTPS and HTTP/2

Part 1 (R1 to R11) is from the first version, which was built and measured; it was set aside for its scope, not its design. Changes are
marked *HTTP/2*. Part 2 (R12 to R24) is new.

# Part 1: checking requests and limiting visitors

Facts about `hyper` are from the source of 1.13.1, the version in the lock file.

## R1. Where the ingress controller lives

**Decision**: A module `ingress` in `adapter-http`, between the connection and the code that answers. It turns a raw request into
an `Admitted` request or a refusal. The code that answers takes only `Admitted`, whose fields are private to the module and which
nothing else can make, so no route can be reached without the checks (FR-001). The rules it applies, which are pure, are types
of `domain` (`domain::ingress`).

**Rationale**: arc42 places the controller in `adapter-http`. The type makes a way around it a compile error, not a matter of
review. What may be asked is HTTP, but who counts as one visitor, when they may ask again, and which origin may read what
are rules with no I/O, and easiest to test as functions.

**Alternatives**: middleware of a framework (AD-065 has none); a crate of its own (would share every type with
`adapter-http` and have one user); a port for the memory of visitors (one implementation, nothing in the application needs it).

## R2. What `hyper` refuses by itself, and what is left to do

| Fault | `hyper` 1.13.1 | Ours |
|-------|----------------|------|
| Not HTTP; bad method, header, or address syntax; a line continued on the next | 400, closes | record |
| Head over the limit; more than 100 headers (its default) | 431, closes | record |
| Two different lengths; a length that is no number | 400, closes | record |
| `Transfer-Encoding` that does not end in `chunked`, or in HTTP/1.0 | 400, closes | record |
| The same length twice | takes it as one, and hides the second | see below |
| `Transfer-Encoding: chunked` and `Content-Length` | takes `chunked`, hides the length, closes after the answer | see below |
| No host, several, or an invalid one | nothing | 400 |
| Address over 8 KiB | 414 only above 65,534 bytes | 414 |
| Body over 1 MiB | nothing | 413 when the length is stated |
| `GET` with a repeated `Origin`, `Range`, `If-Range`, or `Access-Control-Request-Method` | nothing | 400 |

**Decision**: Keep `hyper`'s two lenient cases. RFC 9112 (6.3) allows both. Nothing can be smuggled through them: this
server never reads a body and closes the connection after every request that has one, so no byte of it is taken for another
request. The spec's wording is changed accordingly (spec, FR-003).

**Alternatives**: a second parser of heads in front of `hyper` would see the hidden headers, but two parsers that
disagree are what smuggling lives on; refusing every request with a body would break clients that send an empty one.

`hyper`'s own refusals have an empty body; they cannot be given another (FR-007).

*HTTP/2*: the table is about HTTP/1.1. The last four rows hold for both; the others, and the host, are in R15.

## R3. The order of checks

**Decision**: (1) `hyper`'s, on the head; (2) the visitor address; (3) the health address skips the allowance, every other request
uses one, 429; (4) host and repeated headers, 400, and over HTTPS a host that is not the site's, 421; (5) address length, 414; (6) stated body, 413; (7) the advance question
of CORS, 204; (8) method, 405; (9) health; (10) an additional name, 301 to the
site's address; (11) the site. On the plain port beside HTTPS: 1 to 6 without 421, the method, the authority's question, then 301.

**Rationale**: the allowance first, so that refused requests count and an exhausted visitor costs the least. The rest goes from
what makes a request unreadable to what is merely not offered.

What `hyper` refuses never becomes a request, so it uses no allowance (FR-008). Each costs the visitor a new connection, of
which they have at most 100.

## R4. The allowance

**Decision**: The generic cell rate algorithm. For each visitor one instant is kept: when their allowance will be full again. With
the interval `T` = one minute / requests and the burst `B`, a request at `now` is admitted if that instant is at most
`now + (B − 1)·T`, and moves it by `T` from the later of itself and `now`. Otherwise the wait is the difference, rounded up to
whole seconds for `Retry-After`. A refused request moves nothing, so the wait that was told is right. Time is the monotonic
clock's, as a duration since the server started.

**Rationale**: steady refill and a burst from 8 bytes a visitor, with no timers. A pure function of the rule, the
instant, and now, so its laws are property tests.

**Alternatives**: a fixed window (twice the limit at its edge); a sliding log (memory grows with requests); the crates `governor`
and `tower_governor` (the first needs its own keyed store and clean-up around it, the second a framework; the rule is about 20 lines).

**Defaults**: 1,200 a minute and a burst of 600. When only the rate is set, the burst is half of it (FR-010): a site that sets 60 a
minute does not mean 600 at once.

## R5. What is remembered

**Decision**: A hash map from visitor address (8 bytes: the first half of an IPv6 address, with IPv4 in a reserved network) to its
instant (8 bytes), behind one mutex held for one look-up, with the standard library's keyed hash. At most 200,000 visitors. A task removes
those with a full allowance every minute and gives the memory back. When there are more, the same is done at once, and if there are still
too many, the quarter nearest to a full allowance goes. Either way the map is emptied into a list that is kept for this, and filled again.

**Rationale**: 2^18 places of 17 bytes are 4.5 MB, and the list is 3.2 MB: under the 16 MB of SC-004. Removing a
quarter at a time spreads the cost of looking at all of them over 50,000 new visitors. Whoever is nearest to a full allowance loses
least by being forgotten. The task meets "forgotten when it no longer matters" also on an idle server; it wakes once a minute.

**Alternatives**, the first three measured with a million visitors: removing from the map in place (25 MB on macOS, as the map doubles also
when only places of removed visitors are left); a B-tree map (20 MB on Linux, whose allocator keeps small pieces for each thread); a new
list for each removal (up to 33 MB on Linux, for the same reason); sharded or lock-free maps (a dependency or complexity for a lock
held far below a microsecond); least recently used (an attacker's fresh addresses would push out those being limited).

## R6. Whose request it is

**Decision**: `server.trusted_proxies` in the instance settings: addresses and networks, by default `127.0.0.0/8` and `::1`. An empty
list trusts nobody. From a trusted machine, the `X-Forwarded-For` lines are joined in order and read from the right; the
first address that is not trusted is the visitor. If all are trusted, the leftmost is (FR-013). An entry may carry a port, as
some balancers write it. If an entry that is needed cannot be read, or the header is missing, the visitor is unknown: no
limit, and one warning in the log per start, without any address. A request for the health address does not cause it.

IPv6 addresses that stand for IPv4 are taken as IPv4. An IPv6 visitor is their /64 network.

**Rationale**: reading from the right means that what a visitor writes themselves is never reached. A loopback default makes the
documented way to run the server work with no setting, since nginx, Caddy, Apache, HAProxy, and Traefik send the header (nginx
and HAProxy when told to; the guide shows how). Only one machine's own programs can abuse the default, and they can do worse.

**Alternatives**: `Forwarded` (RFC 7239; few proxies send it, and a proxy that sends only the other would pass on a visitor's made-up
one); the PROXY protocol (must be agreed on both sides; may come later); limiting an unknown visitor as the proxy itself
(one wrong proxy setting would shut out all visitors at once).

## R7. Connections of one visitor

**Decision**: At most 100 open for each visitor address, counted where connections are accepted, before anything is read. One more is
closed at once and counted. Trusted proxies are exempt. The limit of 1,000 for all stays.

**Rationale**: browsers open 6 to a host; 100 leaves room for an office. An answer would cost more than the connection is worth.

## R8. CORS

**Decision**: Rules in `[[cors]]` with `path` and `origins`. A path covers its address and everything below, like `from` with
`below = true` in a redirect, and is compared the same way, so letter case and a trailing `/` make no difference. The longest path
that covers the request's address applies, alone. Origins are `http` or `https`, a host, and a port, compared after
normalization; `["*"]` is every origin.

- Permitted: `Access-Control-Allow-Origin` with the origin or `*`, and `Access-Control-Expose-Headers: Accept-Ranges, Content-Range,
  ETag, Retry-After`. This also goes on every refusal of ours, so a script can see that it was told to slow down.
- A rule that names origins adds `Vary: Origin` to every answer below its path, permitted or not.
- Advance question (`OPTIONS` with `Origin` and `Access-Control-Request-Method`): 204; when a rule permits the origin, with the methods
  `GET, HEAD`, the headers `If-None-Match, If-Range, Range`, and 10 minutes to remember. The browser itself compares what it wants
  with what is permitted. Any other `OPTIONS` stays 405.
- `Access-Control-Allow-Credentials` is never sent.

**Rationale**: this is what browsers need to read media, fonts, and pages elsewhere, and nothing more. Refusing a request for its origin
would protect nothing, as whoever is not a browser sends any origin.

**Alternatives**: one list for the whole site (opens pages when only fonts are meant); methods and headers in the rules (nothing offers
them yet).

## R9. The settings and fingerprints

**Decision**: `[rate_limit]` and `[[cors]]` in `site.toml`; `server.trusted_proxies` in the instance settings. The settings enter the
configuration's fingerprint only when they are given, as `[html]` does, so existing sites keep theirs and their index.

A change of them rebuilds the index at the next start, as every change of `site.toml` does today. That is wasteful and correct; the
index of 10,000 posts is made in seconds.

## R10. How it is checked

| Target | Check |
|--------|-------|
| SC-001 | A table of requests against a server with a fake site that counts what it is asked |
| SC-002 | Property tests of the rule over generated request times; one test over HTTP |
| SC-003 | A timing test of `whisper serve` through `X-Forwarded-For`, with one visitor at ten times the limit |
| SC-004 | A timing test that sends a million addresses and reads the process's memory; the idle test of feature 18 stays |
| SC-005 | A new benchmark, `serving/request`: requests over one connection to a server in the same process. It is also run once at the commit before this feature, and the numbers are recorded here |
| SC-006 | The tests of feature 18 pass unchanged, apart from how they start a server |

## R11. Telemetry

New outcomes of `whisper.http.requests` and the request's span and event: `rate_limited`, `bad_host`, `repeated_header`,
`address_too_long`, `body_too_large`, `head_too_large` (until now `unreadable`), and `preflight`. A new counter,
`whisper.http.connections.refused`, has no labels.

# Part 2: encryption, certificates, and HTTP/2

Facts about libraries are from the sources of the versions named. Trials ran on macOS on 2026-12-19 in a scratch copy of this repository.

## R12. `hyper` with `rustls`, or Pingora

Pingora is Cloudflare's framework for proxies. An early prototype of this project used it (0.6, with OpenSSL); it was removed with
that prototype, and features 18 and the first version of this one did not compare it. This is that comparison.

| | `hyper` 1.13.1 + `tokio-rustls` 0.26.6 | Pingora 0.9.1, with its `rustls` feature |
|---|---|---|
| What it is | An HTTP library: we give it a connection, it gives us requests | A framework for proxies: it owns listening, threads, signals, and the request's life, and passes requests on to other servers |
| What we need of it | All of it | Its listeners and parsers; not its core, passing on, as our answers are made in the same process |
| New packages | None for TLS and HTTP/2: all are in the lock file, for Git and telemetry | 64 names that the lock file does not have |
| Dependency policy (`cargo deny`) | Passes | Fails: 4 crates without a maintainer (`derivative`, `rustls-pemfile`, `chrono`, `unsafe-libyaml`), a licence that is not allowed (CC0-1.0), and 6 new duplicates |
| HTTP/2 | The `h2` crate | The same `h2` crate |
| Certificates obtained by itself | No | No |
| Refusing a connection by name, changing the certificate while running | Yes (`LazyConfigAcceptor`) | Possible |
| Reported weaknesses in 2026 | `h2`'s "MadeYouReset" was fixed before the version used here | Three for request smuggling (fixed in 0.8.0), three for HTTP/2 header limits, a contradicting host, and `Connection` (fixed in 0.9.0) |
| Windows | Runs in this project's CI today | Not verified |

**Decision**: `hyper` with `tokio-rustls`, in the server that exists. The TLS library is `rustls` with `aws-lc-rs`, already used for Git.

**Rationale**: Pingora solves a problem this server does not have, passing requests to other servers at very large scale, and would
add a second way to manage threads and stopping. It would save neither of the hard parts, certificates and limits for each
visitor. Its failures of the dependency policy could not be accepted without weakening Principle III. Were this product ever to pass requests to
other servers, the question is worth asking again.

**Alternatives**: OpenSSL (C code with a long list of memory errors, hard to build on Windows); the platforms' own TLS libraries (three
behaviours to test; not offered for servers alike); Caddy or nginx shipped beside the server (a second program to install, update, and trust).

## R13. Ways of serving

**Decision**: Exactly one of four, found by a pure function of `domain` from the instance settings and the site's base address. Each carries only
what it needs, so code that serves the site in plain text to anyone cannot be written by mistake:

| Way | When | The site, in plain HTTP | The site, over HTTPS |
|-----|------|---------------|------------|
| `SameMachine` | `listen` is a loopback address, no certificate | the same machine, as the system lets no other in | — |
| `OwnCertificate` | `[server.certificate]` | never | everyone |
| `AutomaticCertificate` | `[server.automatic_certificate]` with `accept_terms = true` | never | everyone |
| `BehindProxy` | `behind_proxy = true` | trusted proxies and the same machine; others are closed | — |

Every other combination is refused before listening, with what to do (contracts/configuration.md). The test of SC-008 makes every combination and
compares with the table, and for each that starts, asks through a network address of this machine, as another machine would. Without a network there is no
such address; the test then says so and checks the rest.

"The same machine" is a loopback peer, whatever `trusted_proxies` says. One that connects through the machine's own network address is
treated as any other machine, which is the safe side, and lets a test stand in for another machine by connecting that way.

**The plain port**: With a certificate, `http_listen` is the port that only redirects. By default it is port 80 of the address in `listen` when that
is port 443, and none otherwise. `"off"` switches it off. A redirect goes to the base address, never to the host that was asked for, so it cannot be
made to lead elsewhere.

**SC-009** takes three settings: `site.base_address`, `server.listen`, and `accept_terms`. A server without the platform's credential store needs a
fourth, `secrets.key_file`.

**Alternatives**: a `mode` setting (one more thing to keep consistent with the others); a switch that permits plain serving (FR-024 forbids it).

## R14. TLS

**Decision**: `rustls` 0.23 with TLS 1.3 and 1.2 and its default suites, all with forward secrecy and authenticated encryption, and its default key
exchange, which includes X25519MLKEM768. There is no setting. Early data is 0, its default, and is set so explicitly. Sessions are resumed from
its memory of 256.

Handshake: the server reads the client's greeting first (`LazyConfigAcceptor`), then decides:

| Greeting | Answer |
|----------|--------|
| `acme-tls/1` is asked for, and a proof for that name is waiting | the proof's certificate, then closed |
| A name that is the site's or an additional one, or no name | the certificate in use |
| Another name | alert `unrecognized_name`, closed |
| Plain HTTP, or not TLS | closed |
| No certificate yet | alert, closed |

Greeting and handshake together have 15 s. A request over HTTPS must name one of these hosts too, otherwise 421, as a client may ask for one name
and send another. The health address is exempt, so a monitor may use the IP address.

**Rationale**: `rustls` has no weak method to switch off. No name is accepted because monitors connect without one; no browser does.

## R15. HTTP/2 and its limits

**Decision**: `hyper`'s `http2` server after ALPN chose `h2`; HTTP/1.1 as before. No HTTP/2 in plain text. What `h2` 0.4.21 limits and what we add:

| Attack | `h2` / `hyper` | Ours |
|--------|----------------|------|
| Too many requests at once | `max_concurrent_streams` | 100 (default 200) |
| Rapid reset | 20 cancelled before they were accepted | a connection with more than 200 cancelled answers, and more cancelled than finished, is closed |
| MadeYouReset | 1,024 resets caused by the client's errors | 100 |
| Endless `CONTINUATION` | closes after the frames a full head needs, and a quarter more | the head is limited to 16 KiB |
| HPACK bomb | the list's size counts after decoding | 100 headers, as for HTTP/1.1 |
| Empty or tiny `DATA` | a budget, then closes | windows of 64 KiB, as no body is read |
| Floods of `PING`, `SETTINGS`, `PRIORITY`, `WINDOW_UPDATE` | none for what is cheap to answer | bytes read without a purpose: 256 KiB, and 32 KiB for each request and 1/64 of what was sent; more closes |
| Unread answers, window 0 | 400 KiB kept for each request | 16 KiB; closed when no answer makes progress for 30 s |
| Answers read in part | the same | pieces of 16 KiB, then of 32 KiB for those who read; at most two for each answer (since feature 25: its research R21) |
| Open and idle | none | closed after 15 s without a request in progress |

The measures in the last column are kept in the connection's stream and in the answers' bodies, so they need nothing private of `hyper`. Their numbers are
fields of `Limits`.

`h2` refuses a malformed `:authority`. One that differs from `Host`, and more than one `Host`, are refused by us with 400, as a comparison without
letter case and with the scheme's own port left out. A request body is not read: the stream is ended, not the connection, which carries other requests.

Stopping: `graceful_shutdown` sends `GOAWAY`, and requests in progress are finished.

## R16. One visitor and the server's workers

**Decision**: Of the 64 answers prepared at once, one visitor address has at most 16 (`Limits::visitor_answers`). The place is taken before the
worker, by waiting in the visitor's own queue, so nobody else waits. A visitor whom a trusted proxy does not name is not limited, as with requests (FR-015). Answers begun and not yet wholly sent are at most 200 for each visitor; more wait.

**Rationale**: with HTTP/2, 100 connections carry 10,000 requests. Without the first limit, one visitor fills all workers. Without the second, unread answers
could hold far more than the 16 MB of SC-013: 200 × 16 KiB is 3 MB, and 12.8 MB if they read a part first. Visitors over HTTP/1.1 cannot reach 200, as they have 100 connections.

## R17. Certificates in use

**Decision**: `adapter-http` has `ServingCertificates`: it checks a certificate and key and puts them in use. It is the adapter of a new port,
`CertificateUse`, and the server reads the current one at each handshake. Checks: readable PEM; the key fits (`rustls` compares public
keys); every host name is covered (`rustls-webpki`); valid now. That the chain leads to a
root that browsers trust is not checked, as private authorities are allowed. Names, issuer, and lifetime are read with `x509-parser`.

Files are read again every 30 s and compared by content, not by time, as renewal tools replace links. A chain and a key that do not fit
together are taken as half-replaced: the old pair stays, and the warning comes only when the next look finds the same.

The key file's permissions are checked by the rule of the secrets store's key file, in `adapter-secrets`, where that rule lives. That rule
exists on macOS and Linux; on Windows the rights of a file cannot be read without `unsafe` (change 4).

**Alternatives**: watching files (a dependency, and links and network folders are missed); signals (Windows has none, and renewal tools must know of them).

## R18. Asking the authority

**Decision**: A new crate `adapter-acme` behind a new port `CertificateAuthority`, with `instant-acme` 0.8.6 for the protocol (RFC 8555, RFC 9773) and `rcgen`
for the request and the proof. It has its own single-threaded runtime, on the thread that keeps certificates, and shares none with visitors. New keys are ECDSA P-256, one
for each certificate.

**How control is proved** (FR-034): `tls-alpn-01` on the HTTPS port, and `http-01` on the plain port when that is open. Attempts alternate between
those that are possible, beginning with `tls-alpn-01`, which needs no second port. `instant-acme` offers both. `http-01` answers only
the one token that is waiting, at `/.well-known/acme-challenge/`.

**Time**: 30 s for each exchange, 5 minutes for one attempt. Only a chain of at most 48 KiB is kept. An authority must be named with `https://`; a private one may come with its root, which then
is the only one trusted for it.

**Rationale**: the protocol is signatures, nonces, and states that are easy to get wrong; the crate is small, maintained, and takes 3 skips for duplicates and no new
licence. `rcgen` and `x509-parser` are in the lock file for tests already.

**Alternatives**: `rustls-acme` (has its own cache, schedule, and acceptor, which are the parts that must follow our rules); `certbot` as a program (not on every platform; a
second thing to install); writing the protocol (Principle III); `dns-01` (needs access to each DNS provider).

## R19. When to ask

**Decision**: A pure function in `domain` gives the next moment from the certificate, the attempts so far, and what the authority advises.

- Renewal begins when a third of the lifetime is left, or earlier when the authority advises it through its renewal information (change 1). That is asked for
  twice a day. A renewal names the certificate it replaces, which Let's Encrypt exempts from all its limits.
- After a failure: 1 minute, 10 minutes, 100 minutes, then once a day while a valid certificate is in use; 1 minute, 10 minutes, then once an hour while there is none. If the authority names a
  later moment, that one.
- The count and the next moment are stored before each attempt, so restarts do not ask sooner. Other names, or another authority, begin anew.

This is also the circuit breaker of Principle XIII.3: while it waits, nothing is asked.

**Evidence** (Let's Encrypt's documentation, read 2026-12-19): renew with a third left, and ask for renewal information twice a day; retries after 1, 10, and 100 minutes and then daily; 5 failed proofs
an hour for each name; 5 certificates a week for the same names; 300 orders in 3 hours. One failure an hour is far within them.

`instant-acme` does not pass the `Retry-After` header on, so the moment is read from the text of the refusal, where Let's Encrypt writes it too ("retry after 2026-12-19 08:00:00 UTC").

**Why an hour without a certificate**: the operator is waiting, perhaps for DNS. A day would be no service.

## R20. Where the server's keys are kept

**Decision**: In the secrets store of feature 06, as one secret `tls.automatic` for the environment served: account, certificate with chain, key, count of failures, next moment, as lines of text (the chain is PEM already, and nothing else reads it). One secret, as they change together and a
half-written pair must not exist. `TrustedReader` gains `CertificateKeeper`. `whisper secret set` refuses the name; `delete` is allowed and starts anew. A certificate of one's own stays in its files, with the rights the operator gave them.

When the store cannot be opened, or there is no protection key even though nothing is stored yet, the server does not start, as it could not keep what it obtains and would ask again at every start.

**Alternatives**: sealed files of their own (a second way to do what the store does); plain files with narrow rights, as most servers do (weaker than the store).

## R21. Starting and renewing

**Decision**: The use cases `KeepOwn` and `KeepAutomatic` in `application` (two, as they share only what they tell) each have one function, `step`, that does what is due and says when to come back. `whisper serve` calls it on a thread of its own, at
least every 30 s. For one's own certificate, a step reads the files; for an automatic one, it asks the authority when due.

Start, after all checks of feature 18: read the certificate; own: refuse when a check fails; automatic: use the stored one if it still fits, otherwise listen, obtain, and tell that the site is not served yet. Both ports are
bound before the authority is asked, as it comes back through them. `serving` is reported when a certificate is in use. A stop does not wait for the authority.

A certificate that runs out while serving stays in use; another is obtained as soon as it can be.

**Rationale**: no new thread pool, no shared state but the one certificate in use, and every rule is testable with a clock that the test sets.

## R22. Telling the operator

| What | Where |
|------|-------|
| Names, issuer, end | start of `whisper serve`, in both formats, and the log at each change |
| `whisper.certificate.remaining` (gauge, seconds) and `whisper.certificate.in_use` (gauge, 1; `issuer`) | every step |
| `whisper.certificate.attempts` (counter; `outcome`) | each attempt |
| `whisper.tls.handshakes` (counter; `outcome`: `ok`, `unknown_name`, `no_certificate`, `proof`, `not_tls`, `timed_out`, `failed`) | each handshake |
| `whisper.http.connections.refused` (counter; `reason`: `too_many`, `not_a_proxy`, `abusive`) | each |
| `whisper.http.requests` gains `protocol` (`1.0`, `1.1`, `2`), and the outcomes `misdirected` (421), `other_host` (301 from an additional host), `to_https` (301 from the plain port), and `proof` (the authority's question) | each request |

The daily warning and the error of the last seven days come from `step`, which remembers the day it last spoke. The reason of an authority's refusal is shown to the operator, without the account.

## R23. How Part 2 is checked

| Target | Check |
|--------|-------|
| SC-008 | R13 |
| SC-009 | An end-to-end test that changes three settings and starts once, against the test authority |
| SC-010 | Timing test: the test authority gives certificates for 30 s; three renewals while 10 visitors ask without pause |
| SC-011 | The timing tests of feature 18, also over HTTPS with both protocols |
| SC-012 | `testssl.sh` and `h2spec` in the Linux container, with results recorded below. They are no CI gate, as they are programs from outside. What they check that could change by our doing is also in our tests: greetings for TLS 1.0, 1.1, and weak suites, written byte by byte |
| SC-013 | A timing test for each row of R15, with a client that writes frames itself |
| Let's Encrypt itself | Pebble, its own test authority, in the container by hand, recorded below. Our test authority in `testkit` follows RFC 8555 as far as we use it |

The conformance suite of `CertificateAuthority` runs against the fake and against `adapter-acme` with the test authority.

## R24. What changes for existing installations

A server that listens for other machines in plain text does not start any more after the update. The message names the ways on, with the settings to write; the changelog says so first. Loopback servers behind a proxy on the same machine notice nothing, apart from the header of FR-028 when their base address is `https://`.
It is sent with the site's answers whenever the base address is `https://`, also through a proxy; browsers ignore it in plain text. It is not sent by the plain port, as RFC 6797 asks.

## Measured values

| What | Feature 18 | Now |
|------|--------|-------|
| `serving/request`, instructions of one request (Linux container, three runs; with the `X-Forwarded-For` of a proxy) | 115,257–116,706 | 120,777–120,894, at most 4.9 % more than in the same session without it (115,257–115,553) (SC-005) |
| 95 % of the answers to 50 visitors at once, plain HTTP (macOS, release, as all below) | 1.7 ms | 1.8 ms; 1.9 ms beside one visitor at ten times the limit (SC-003) |
| The same over HTTPS | | 2.2 ms with HTTP/1.1, 10.9 ms with HTTP/2 (SC-011) |
| Memory that a million visitors add | | 12 MB, also over HTTPS (SC-004) |
| Memory of an idle server with 1,000 posts | 34 MB | 35 MB, and 37 MB with HTTPS (SC-004, SC-011) |
| Three renewals with certificates for 30 s, and 10 visitors who each open a new connection for every request | | 61 s, 903,826 requests, none failed (SC-010) |

The attacks of SC-013, each by four attackers who come back as soon as they are cut off, beside 50 others with HTTP/2. (Since feature 20 the test has one attacker for every four processors, at least one and at most four: on CI's four processors, four attackers took from the server and the others what real ones bring themselves.)

| Attack | 95 % of the others' answers | Memory added |
|--------|-----|-----|
| Rapid cancelling | 10.9 ms | 1.3 MB |
| Made to cancel | 10.9 ms | 0.4 MB |
| Endless headers | 10.8 ms | 0.2 MB |
| Tiny pieces of a body | 11.3 ms | 0.2 MB |
| `PING` | 10.9 ms | 0.1 MB |
| `SETTINGS` | 10.5 ms | 0.1 MB |
| Unread answers | 10.9 ms | 7.2 MB |

On Linux (container, 4 processors) the others get 95 % of their answers within 12 ms without an attack, and within 12 to 39 ms beside one. An earlier test client waited for the server to confirm each packet before it sent
a small one, which browsers do not (`TCP_NODELAY`); that alone took 40 ms.

**Found by them**: `h2` writes a warning to the log for hostile connections, as often as an attacker opens them. That fills the log, and stopped the server when nobody read its output any more. `h2` is now silent unless the log filter names it
(`adapter-telemetry`, docs/contributing/observability.md). Our own code warns at most once for what visitors send.

The checks with outside programs (SC-012), run by hand on 2026-12-19 in the Linux container (arm64) against a release build:

| Program | Result |
|---------|--------|
| `testssl.sh` 3.2.5 | Grade A+: only TLS 1.2 and 1.3, only authenticated encryption with forward secrecy, no known weakness. Its one complaint, that the certificate names neither a CRL nor OCSP, is about the certificate we made for the check. |
| `h2spec` 2.6.0 (`-t -k`), 146 tests | 144 or 145 passed in each of six runs. Three tests fail now and then (8.1/1, a content length that does not fit, and a pseudo-header in trailers), and each passes in other runs. No violation: see below. |
| Pebble 2.10.3 | A certificate for two names obtained within 20 s, though Pebble refuses some nonces and waits before it looks. The next start did not ask again. Without Pebble, the server says why it waits and until when. |

**The three tests of `h2spec`** send a request with a body and then break a rule. Our server answers `POST` with 405 without waiting for the body. When that answer is sent before the mistake is read,
the server ends the request with `RST_STREAM` and `NO_ERROR`, which RFC 9113 allows (section 8.1); frames of a request that was ended are then ignored (section 5.1). `h2spec` accepts only `PROTOCOL_ERROR`, which it gets when the mistake is
read first. The frames of failed runs of 8.1/1 show exactly that order: the whole answer, then `RST_STREAM`. `http2_limits::an_answer_before_the_end_of_a_request_ends_it_without_an_error` holds this behaviour.
