# Feature Specification: Ingress Controller with HTTPS and HTTP/2

**Feature Branch**: `019-ingress-controller`

**Created**: 2026-12-19

**Status**: Draft

**Input**: Feature 19 of `docs/features.md`: "Make the server safe to face the internet by itself. Put the ingress
controller in front of the web server: encrypt everything that leaves the machine, with the operator's own certificate or
one obtained and renewed automatically, and never serve other machines unencrypted unless a named proxy encrypts for them;
speak HTTP/2; validate methods and headers; enforce request size limits; apply CORS rules and rate limits from site
configuration; and reject invalid requests before any handler runs. (VII, IX, XIII)"

**Revision**: 2026-12-19. The first version left encryption and HTTP/2 to a proxy. The user rejected that: safety is the
first priority (Principle VII), so a server that is open to others must protect its visitors itself. User Stories 6 to 8,
FR-023 to FR-044, and SC-008 to SC-013 are new. The earlier numbers are kept.

**Terms**: The *ingress controller* is the part of the server that every request passes before anything is looked up
for it. A *visitor address* is the network address a request comes from; a *trusted proxy* is a machine whose word the
server takes for the visitor address of the requests it passes on. An *origin* is the scheme, host, and port of a
website. A *CORS rule* says which other origins' scripts may read which of this site's answers. A visitor's
*allowance* is how many requests they may still make at a moment. A *certificate* proves to browsers that a server may
speak for a host name; a *certificate authority* issues it. An *automatic certificate* is one the server obtains and renews
by itself from such an authority. *Open to others* describes a server that listens on an address other machines can reach.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Bad requests never reach the site (Priority: P1)

Scanners, broken programs, and attackers send requests that are malformed, ambiguous, or too large. The server refuses
each with a plain reason before it looks anything up, and ordinary visitors notice nothing.

**Why this priority**: Every later handler, themes and plugins included, relies on requests having been checked first.

**Independent Test**: Send each kind of invalid request to a running server. Each gets its documented refusal, and the
site is never asked for an answer.

**Acceptance Scenarios**:

1. **Given** a request whose method is not offered at its address, **When** it arrives, **Then** it is refused (405) with
   the methods that are offered.
2. **Given** a request without a host, with two, or with one that is not a host name or address, **When** it arrives,
   **Then** it is refused as malformed (400).
3. **Given** a request whose length is stated wrongly, or twice with different values, **When** it arrives, **Then** it is
   refused as malformed. **Given** any request with a body that is not read to its end, **Then** its connection is closed
   after the answer, so nothing in it can pass for a second request (only endpoints of plugins read one, since 2026-12-24,
   feature 27).
4. **Given** a request whose address, headers, or stated body is larger than allowed, **When** it arrives, **Then** it is
   refused as too large (414, 431, or 413) without its body being read.
5. **Given** any request an ordinary browser, search engine, feed reader, or monitoring tool sends, **When** it arrives,
   **Then** it is answered as before this feature.

---

### User Story 2 - One visitor cannot use the site up (Priority: P1)

A script asks for pages as fast as it can. After a generous number of requests it is told to slow down, and everyone
else is served as usual. The site's administrator can change the limit in the site configuration.

**Why this priority**: It is the server's largest open weakness (TD-35): today one visitor can take every connection.

**Independent Test**: Send requests from one address above the limit and from another below it. The first is told to wait,
the second gets every answer.

**Acceptance Scenarios**:

1. **Given** a visitor whose allowance is used up, **When** they ask again, **Then** they are refused (429) and told after
   how many seconds to try again, and nothing is looked up.
2. **Given** that visitor, **When** they wait as long as they were told, **Then** they are answered again.
3. **Given** one visitor over the limit, **When** others ask, **Then** the others are answered as quickly as before.
4. **Given** a site configuration with another limit, or with the limit switched off, **When** the server starts, **Then**
   that applies.
5. **Given** no rate limit in the site configuration, **When** the server starts, **Then** the default limit applies: 1,200
   requests a minute, 600 of them at once.
6. **Given** a visitor who opens connections without end, **When** they have 100 open, **Then** further ones are closed,
   and others can still connect.

---

### User Story 3 - Limits hold for visitors, not for the proxy (Priority: P1)

Some servers stand behind a reverse proxy, so every connection comes from the proxy. The server
learns the visitor's address from a proxy it trusts, and believes nobody else.

**Why this priority**: Without it, User Story 2 would block all visitors of a proxied site at once, or be evaded by
anyone who makes up an address.

**Independent Test**: Through a trusted proxy, send requests of two visitors: each has an allowance of their own. Then
send made-up addresses directly from a machine that is not trusted: they change nothing.

**Acceptance Scenarios**:

1. **Given** a proxy on the same machine, **When** it passes on requests with their visitors' addresses, **Then** each
   visitor has an allowance of their own, with no setting needed.
2. **Given** a proxy on another machine that the instance settings name as trusted, **When** it does so, **Then** the same
   holds.
3. **Given** a request from a machine that is not trusted, **When** it states a visitor address, **Then** the statement is
   ignored and the request counts for that machine.
4. **Given** a visitor who sends a made-up address through a trusted proxy, **When** the proxy adds the true one, **Then**
   the true one counts.
5. **Given** a trusted proxy that does not say whose request it passes on, **When** such a request arrives, **Then** it is
   answered without a limit, and the operator is warned once that limits cannot work and why.

---

### User Story 4 - Let another website use this one's content (Priority: P2)

A site's administrator lets a named website, such as their web app, read the site's media or pages from its own scripts.
Every other website's scripts stay shut out, as browsers do by default.

**Why this priority**: Sites need it for fonts, media, and separate front ends, but most need none.

**Independent Test**: Permit one origin for `/media/`, then ask from it, from another origin, and for another path, as a
browser would. Only the first is permitted.

**Acceptance Scenarios**:

1. **Given** no CORS rules, **When** another website's script asks, **Then** the answer gives no permission.
2. **Given** a rule for an origin and a path, **When** that origin's script asks for something at or below the path,
   **Then** the answer permits that origin to read it.
3. **Given** the same rule, **When** another origin asks, or the same one asks elsewhere, **Then** the answer gives no
   permission and is otherwise the same.
4. **Given** a browser that asks beforehand whether a request is permitted, **When** a rule covers it, **Then** the server
   says so, with what is permitted and for how long to remember it, and looks nothing up.
5. **Given** answers that differ by origin, **When** a cache stores one, **Then** the answer tells it not to give it to
   another origin.

---

### User Story 5 - See what is refused (Priority: P3)

An operator sees in the metrics and the log how many requests were refused and for which reason, without learning who
the visitors are.

**Why this priority**: Limits that cannot be observed cannot be set well.

**Independent Test**: Cause one refusal of each kind, and find each counted under its own reason with no address recorded.

**Acceptance Scenarios**:

1. **Given** a refused request, **When** the operator looks at the metrics, the log, and the trace, **Then** each shows the
   reason of the refusal.
2. **Given** any request, **When** they search everything recorded, **Then** no visitor address, host, or origin is found.

---

### User Story 6 - Visitors are protected without a proxy (Priority: P1)

An operator opens the site to the internet with Whisper alone. Nobody between a visitor and the server can read or change
what they exchange, and the operator cannot leave it open by mistake.

**Why this priority**: Without encryption, anyone on the way can read what visitors ask for and change the pages they get.
No other check makes up for that.

**Independent Test**: Start a server that is open to others with a certificate: visitors are served over HTTPS, and plain
HTTP only leads there. Start it without one: it does not start, and says what to do.

**Acceptance Scenarios**:

1. **Given** a certificate and its key named in the instance settings, **When** the server starts, **Then** it serves the
   site over HTTPS, and browsers that trust the certificate show no warning.
2. **Given** that server, **When** someone asks over plain HTTP, **Then** they are sent to the same address over HTTPS and
   get nothing else of the site.
3. **Given** settings that open the server to others without a certificate and without a named proxy, **When** it starts,
   **Then** it refuses, and names the ways to go on.
4. **Given** a proxy on another machine that encrypts for visitors and is named as trusted, **When** the operator states
   this in the settings, **Then** that proxy is served over plain HTTP, and every other machine is refused.
5. **Given** a server that only the same machine can reach, **When** it starts, **Then** plain HTTP works with no setting, as
   before.
6. **Given** a certificate that has run out, does not cover the site's host name, or does not belong to its key, **When** the
   server starts, **Then** it refuses and says which.
7. **Given** a running server, **When** the certificate files are replaced by renewed ones, **Then** new connections get the
   new certificate without a restart, and open ones are not cut off. **Given** that the new files are unusable, **Then** the
   old certificate stays in use and the operator is told.

---

### User Story 7 - Certificates take care of themselves (Priority: P1)

An operator states once that they want an automatic certificate and accept the authority's terms. The server obtains it,
and renews it for as long as it runs.

**Why this priority**: Encryption that is laborious gets left out, and certificates renewed by hand run out.

**Independent Test**: Against a test authority, start a server without a certificate: it obtains one and serves over HTTPS.
Let it come close to its end: it is renewed with no one's help and no interruption.

**Acceptance Scenarios**:

1. **Given** a host name that leads to the server, **When** it starts for the first time, **Then** it obtains a certificate
   and serves over HTTPS, and reports both.
2. **Given** a certificate obtained before, **When** the server starts again, **Then** it uses it and does not ask the
   authority.
3. **Given** a certificate with a third of its lifetime left, **When** the server runs, **Then** it is renewed, and no
   connection is interrupted.
4. **Given** an authority that cannot be reached or refuses, **When** the server renews, **Then** it keeps serving with the
   certificate it has, tries again at growing intervals, and tells the operator the reason and when the certificate ends.
5. **Given** that it cannot obtain the first one, **When** the server starts, **Then** nothing is served unencrypted to
   others instead; it says why, and keeps trying.

---

### User Story 8 - Pages load over one connection (Priority: P2)

A visitor's browser speaks HTTP/2 and fetches a page with its many images and files over one connection, at the same time.

**Why this priority**: It makes pages with many files quicker, and every browser in use speaks it, but only over HTTPS.

**Independent Test**: A browser loads a page with 50 files over HTTPS on one connection. A client that speaks only HTTP/1.1
gets the same answers.

**Acceptance Scenarios**:

1. **Given** a browser that speaks HTTP/2, **When** it connects over HTTPS, **Then** HTTP/2 is used; otherwise HTTP/1.1.
2. **Given** the same request over either, **When** it is answered, **Then** the status, the headers with meaning, and the
   body are the same, and so is every refusal.
3. **Given** a visitor who sends many requests over one connection, **When** their allowance is used up, **Then** they are
   refused as over many connections.
4. **Given** a visitor who opens and cancels requests without end, or sends endless headers, **When** they go on, **Then** their
   connection is closed, and others notice nothing.
5. **Given** a server that is asked to stop, **When** a connection has answers in progress, **Then** they are finished and the
   browser is told to ask elsewhere for new ones.

### Edge Cases

- Plain HTTP is spoken on the HTTPS port: the connection is refused, and nothing of the site is sent.
- A visitor connects and never finishes the encrypted handshake: cut off in the time a request's head has, and counted
  among that visitor's connections.
- A browser too old for the versions of encryption that are still safe: it cannot connect. Safety comes first.
- A visitor asks for a host name that the certificate does not cover: the connection is refused before a request.
- A visitor opens a connection for one name and then asks for another host on it: that request is refused (421).
- A visitor asks for an additional name, such as `www.example.com`: they are sent to the site's own address.
- The site's base address starts with `http://` while the server is open to others: a configuration mistake, reported at
  the start, as every link would lead visitors to the unencrypted address.
- The plain HTTP port is taken or not permitted: the start is refused, unless the operator has switched that port off.
- The server's clock is wrong: a certificate can seem not yet valid or run out; the message says what time the server has.
- The certificate runs out while the server runs, as every renewal failed: it keeps serving, browsers warn their visitors,
  and the operator has been told repeatedly since a third of its lifetime was left.
- Two servers of one site each obtain their own automatic certificate.
- The authority limits how often it may be asked: the server never asks in a loop, restarts included.
- A key file that others on the machine may read: refused at the start on macOS and Linux, as for the secrets store's key file.

- Many people behind one address, such as an office: they share one allowance, which is why the default is generous.
- An IPv6 visitor, who usually has a whole network of addresses: the network (/64) counts as one visitor. An IPv4 address
  written as IPv6 is the IPv4 address.
- An attacker with millions of addresses: what the server remembers about visitors stays within a fixed limit. When it is
  full, the visitors nearest to a full allowance are forgotten first.
- The health address is answered whatever a visitor's allowance is, so monitoring never fails because of it.
- A request without an origin, or from the site itself: CORS rules do not matter.
- The origin `null`, which sandboxed pages and local files send: never permitted by name; only a rule for every origin
  covers it.
- A server for the same machine or behind a proxy is asked for the site under another host name than the base address
  has: answered as before, the host is checked for its form only.
- HTTP/1.0 requests may leave out the host.
- A statement of forwarding that cannot be read: treated as missing.
- The clock is changed: allowances do not depend on it.
- The server restarts: every visitor has a full allowance again.
- A rule in the site configuration is invalid: `whisper validate` reports it, and the server does not start.

## Requirements *(mandatory)*

### Functional Requirements

**Checking requests**

- **FR-001**: Every request MUST pass the ingress controller before anything is looked up or any handler runs. There MUST be
  no way around it, also for routes that later features add.
- **FR-002**: Reading requests (`GET` and `HEAD`) MUST be accepted; every other method MUST be refused with the methods
  offered, except the advance question of CORS (FR-017). At an endpoint of a plugin, the methods offered are those that the
  plugin declares there (changed on 2026-12-24 by feature 27, AD-105).
- **FR-003**: A request MUST be refused as malformed when its host is missing (except in HTTP/1.0), repeated, or not valid;
  when its length is wrong or stated with different values; or when a header that may occur once, and that the server uses, is
  repeated. A length stated twice with the same value counts once, and one beside a body sent in chunks is ignored, as the
  standard allows.
- **FR-004**: A request's address MUST be limited to 8 KiB, its head to 16 KiB and 100 headers, and its body to 1 MiB. Each
  excess MUST be refused as too large, under the status the standard gives it.
- **FR-005**: The body of a request that these checks refuse MUST NOT be read, and its connection MUST be closed when it has
  one, as after every request whose body was not read to its end. Over HTTP/2, only that request MUST be ended, as its
  connection carries others. Only an endpoint of a plugin reads a body, within its limits (changed on 2026-12-24 by feature
  27, AD-106).
- **FR-006**: The checks MUST run in one fixed, documented order, so that a request with several faults always gets the same
  answer.
- **FR-007**: Refusals MUST be short pages as the server's others, reveal nothing about the installation, and never be
  stored by caches. A request whose head is too large or cannot be read is refused with an empty answer instead.

**Limiting visitors**

- **FR-008**: Each visitor address MUST have an allowance that refills steadily. Every request but those for the health
  address MUST use one of it, refused ones included. A request whose head is too large or cannot be read uses none.
- **FR-009**: A visitor without allowance MUST be refused (429) with the number of seconds after which a request will be
  answered.
- **FR-010**: The site configuration MUST be able to set the requests a minute and how many may come at once, and to switch
  the limit off. Without a setting, 1,200 a minute and 600 at once apply; when only the requests a minute are
  set, half as many may come at once.
- **FR-011**: One visitor address MUST NOT have more than 100 connections open. This does not apply to trusted proxies.
- **FR-012**: What is remembered about visitors MUST stay within a fixed limit of memory, MUST be forgotten when it no longer
  matters, and MUST NOT be written to disk, Git, the log, or telemetry.

**Knowing the visitor**

- **FR-013**: The visitor address MUST be that of the connection, unless it comes from a trusted proxy. Then it MUST be the
  nearest address in the proxies' statement (`X-Forwarded-For`) that is not itself a trusted proxy's, or the
  farthest when all are.
- **FR-014**: Trusted proxies MUST be a local instance setting: addresses and networks. Without it, only the same machine is
  trusted.
- **FR-015**: A request of a trusted proxy without a usable statement MUST NOT be limited, and the operator MUST be warned of
  it once for each start.

**Other origins**

- **FR-016**: The site configuration MUST be able to hold CORS rules: a path, and the origins that may read what is at or
  below it, or every origin. Where several rules cover an address, the one with the longest path applies alone.
- **FR-017**: The answer to a permitted origin MUST name it, or every origin, as permitted. The advance question of a browser
  MUST be answered by the ingress controller. Permission MUST NOT extend to cookies or other credentials.
- **FR-018**: Where a rule names origins, every answer at its path MUST tell caches that it depends on the origin.
- **FR-019**: An origin that is not permitted MUST get the same answer without permission, and not an error.

**Configuration and observation**

- **FR-020**: `whisper validate` MUST report every problem in these settings, with its place and what is expected, and the
  starter file and the documentation MUST describe them.
- **FR-021**: A site configuration without these settings MUST stay valid and get the defaults.
- **FR-022**: Each refusal MUST be counted, logged, and traced under its own reason, with no visitor address, host, origin, or
  other header value.

**Encrypting**

- **FR-023**: A server open to others MUST serve the site over HTTPS only. The single exception is FR-025.
- **FR-024**: A server MUST refuse to start when its settings would let other machines ask for the site unencrypted, and MUST
  name each way to go on: a certificate of one's own, an automatic one, a proxy, or listening for the same machine only. There
  MUST be no setting that permits serving visitors unencrypted.
- **FR-025**: When the operator states in the settings that a proxy encrypts, the server MUST serve plain HTTP to trusted
  proxies (FR-014) and the same machine, and MUST close connections of every other machine without an answer.
- **FR-026**: Beside HTTPS, the server MUST answer plain HTTP only by sending visitors to the same address over HTTPS, and with
  what the certificate authority asks for (FR-034). These requests pass the same checks and limits. The operator MAY switch
  plain HTTP off.
- **FR-027**: Only versions and methods of encryption without known weakness MUST be offered: TLS 1.3 and 1.2, the latter with
  forward secrecy and authenticated encryption only. Settings MUST NOT be able to weaken this. Data that could be replayed
  (TLS early data) MUST NOT be accepted.
- **FR-028**: Every answer of a site whose base address is `https://` MUST tell browsers to use only HTTPS for its host from
  then on, for one year, without extending this to other host names. Answers on the plain port (FR-026) and the empty
  refusals of unreadable requests (FR-007) do not carry it.
- **FR-029**: The base address of a site served to others MUST be `https://`, and its host name MUST be covered by the
  certificate; otherwise the server MUST NOT start.

**Certificates**

- **FR-030**: The instance settings MUST be able to name a certificate with its chain, and its key, as files. A key file that
  other users of the machine can read MUST be refused on macOS and Linux; for Windows, the documentation MUST say how to
  set its rights.
- **FR-031**: The server MUST check at its start that the certificate can be read, belongs to the key, covers the host name, and
  is valid at that moment, and MUST refuse to start with the reason when not.
- **FR-032**: Replaced certificate files MUST be taken into use within a minute and without a restart, after the same checks.
  When they fail, the certificate in use MUST stay, and the operator MUST be told.
- **FR-033**: The instance settings MUST be able to ask for an automatic certificate. This MUST need the operator's explicit
  acceptance of the authority's terms, and MAY name a contact address and another authority, also one with a private root.
  Without another one, it is Let's Encrypt.
- **FR-034**: The server MUST prove control of the host name to the authority by itself, through the ports it already
  listens on.
- **FR-035**: An automatic certificate MUST be renewed at the latest when a third of its lifetime is left, and earlier when
  the authority advises it. Failures MUST be tried again at
  growing intervals, at most once an hour after the first few, and within the authority's published limits, restarts included.
- **FR-036**: The settings MUST be able to name additional host names. They MUST be covered by the certificate as well, and
  their visitors MUST be sent to the site's own address. Over HTTPS, a request for any other host MUST be refused as
  misdirected (421), except for the health address.
- **FR-037**: Keys, the account with the authority included, MUST NOT appear in Git, the log, telemetry, messages, or any output.
  Keys that the server makes itself MUST be kept in the secrets store or protected as strongly, and MUST never be reachable by
  extensions.
- **FR-038**: The operator MUST be able to see the names, the issuer, and the end of the certificate in use, when the server
  starts and in the metrics. From a third of its lifetime before the end, a certificate that was not renewed MUST be reported
  daily as a warning, and in its last seven days as an error.

**HTTP/2**

- **FR-039**: Over HTTPS, the server MUST offer HTTP/2 and HTTP/1.1, and use the one that the visitor's program prefers among
  them. HTTP/2 MUST NOT be offered without encryption.
- **FR-040**: Every check, limit, refusal, CORS answer, and record of this specification MUST hold for each HTTP/2 request as for
  an HTTP/1.1 request. Where HTTP/2 states the host in its own way, that MUST be checked, and one that contradicts a `Host`
  header MUST be refused. The hosts of FR-036 hold for each request, whatever name its connection was opened for.
- **FR-041**: One HTTP/2 connection MUST carry at most 100 requests at a time. Connections that cancel requests, or send
  headers or control messages, at a rate no browser has MUST be closed.
- **FR-042**: One visitor address MUST NOT have more than a quarter of the answers that the server prepares at the same time,
  over any number of connections. More MUST wait without holding up others. This does not apply to a trusted proxy, but to
  each visitor it names. One visitor address MUST NOT have more than 200 answers begun and not wholly sent; more MUST wait.

**Handshakes**

- **FR-043**: Connections MUST count toward a visitor's limit (FR-011) from the moment they are accepted, and a handshake MUST be
  completed within 15 seconds.
- **FR-044**: Failed handshakes and connections refused under FR-025 MUST be counted, with their reason, and MUST record no
  address, host name, or certificate of a visitor.

### Key Entities

- **Way of serving**: for the same machine, encrypted with the operator's certificate, encrypted with an automatic one, or
  through a proxy that encrypts; local to the instance.
- **Certificate**: its names, issuer, and lifetime, with its key; local to the instance and never in Git.
- **Authority account**: what the server identifies itself with to the certificate authority; a secret of the instance.

- **Rate limit**: requests a minute and requests at once, or none; part of the site configuration.
- **CORS rule**: a path and its permitted origins; part of the site configuration.
- **Trusted proxies**: addresses and networks; local to the instance.
- **Visitor address**: an IPv4 address or an IPv6 network; held in memory only.
- **Allowance**: what a visitor address may still ask for, and how it refills.
- **Refusal**: a reason and the answer that says it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every kind of invalid request in this specification, the documented refusal is given and the site is asked
  for nothing, in every one of its tests.
- **SC-002**: In any minute, a visitor who asks without pause gets at most their limit and burst, and at least their limit,
  within 1 %.
- **SC-003**: While one visitor sends ten times their limit, 95 % of the answers to 50 others take under 50 milliseconds.
- **SC-004**: Over plain HTTP or HTTPS, requests from a million different addresses add at most 16 MB of memory, and an idle server stays under the
  50 MB of feature 18.
- **SC-005**: The checks cost an ordinary request less than 5 % more work than before, measured as the processor
  instructions of one whole request.
- **SC-006**: Every request that the tests of feature 18 send, apart from the invalid ones, gets the same answer as before.
- **SC-007**: A site behind a proxy on the same machine gets limits for each visitor without any setting.
- **SC-008**: In no combination of settings does another machine that is not a named proxy get any part of the site
  unencrypted. A test goes through every combination.
- **SC-009**: An operator whose host name already leads to the server goes from a working local site to one served over HTTPS
  by changing at most five settings and starting the server once, with no other program.
- **SC-010**: A server goes through three renewals in a row, against a test authority with short-lived certificates, with no
  one's help, no failed request, and no restart.
- **SC-011**: 95 % of the answers to 50 visitors at a time over HTTPS, with HTTP/1.1 or HTTP/2, take under 50 milliseconds, and
  an idle server with HTTPS stays under the 50 MB of feature 18.
- **SC-012**: An independent checking tool finds no version, method, or setting of the encryption weak, and no violation
  of the HTTP/2 standard.
- **SC-013**: While one visitor carries out each known way to exhaust HTTP/2 servers (rapid cancelling, endless headers, floods
  of control messages, unread answers), 95 % of the answers to 50 others take under 50 milliseconds, and memory grows by at
  most 16 MB.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: nothing leaves the machine unencrypted, nothing unchecked reaches a handler, and one visitor
  cannot deny the site to others. The cost to Performance is bounded by SC-005 and SC-011. Where they conflict, such as an old
  browser that cannot encrypt safely, safety wins.
- **Platforms**: the server on macOS, Windows, and Linux.
- **Core or extension**: core. The check must come before any extension, so no extension can own it.
- **Offline behavior**: needs no network but the visitors' own, except to obtain and renew an automatic certificate; a server
  with a valid one starts and serves while the authority cannot be reached.
- **Startup (XI)**: a certificate is a credential of the instance and not site configuration, so renewing it while the server
  runs changes no configuration and no answer.
- **Extensions, agents, and models**: none run or are needed. Routes of themes and plugins (25, 27) will pass the same
  checks.
- **Quality targets affected**: request latency, idle footprint, startup, and safety (arc42 scenario S-03).

## Assumptions

- The rate limit is on by default: a new site is protected without its owner knowing of the setting. The numbers allow
  several people behind one address to browse pages with many images.
- One limit covers the whole site. Stricter ones for single routes, such as forms, come with visitor submissions (61).
- The limits on sizes and connections are fixed. The body limit refuses what states a larger body. Endpoints of plugins read
  bodies since 2026-12-24 (feature 27); each has a limit of its own, never a larger one, which holds while the body is read.
- CORS rules cover reading only, as the server offers nothing else. Rules for other methods and headers come with the
  routes that need them.
- Only `X-Forwarded-For` is read, which common proxies and load balancers send. `Forwarded`, and what proxies say about the
  host or scheme, are ignored as before.
- Serving through a proxy stays possible, since many sites use one for caching or for several sites on one machine. It is a
  choice of the operator and no longer what safety depends on.
- The same machine is served over plain HTTP, as nothing leaves it. Browsers treat `localhost` as safe, and it is how a site is
  tried out.
- Whether a proxy that the operator names really encrypts cannot be checked by the server; the documentation says what the
  operator takes on.
- An automatic certificate is not switched on by itself, as it means accepting another party's terms and publishes the host
  name in public logs of certificates. The message of FR-024 and the documentation put it first.
- Certificates for all names below one (wildcards) work as the operator's own, but are not obtained automatically, as that
  needs access to the DNS provider.
- The settings apply from the next start, as all configuration does until feature 40, and each server instance counts for
  itself.
- Out of scope: blocking lists, bot detection, challenges, limits by country, and protection against
  floods that fill the network before the server; HTTP/3, which speeds up unsteady networks but protects nobody better;
  certificates that visitors present; and encryption between several instances of one site (65).
