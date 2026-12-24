# Research: Plugin Endpoints

The formats of signatures were read on 2026-12-23 in the documentation of GitHub, Shopify, Slack, GitLab, and Standard Webhooks, and in the source of Stripe's own libraries.

## R1. How a handler is entered, gets a call, and answers

**Decision**: A new export, `whispercms_endpoint(number, length)`, and a new host module, `whispercms:endpoint`, with three functions: `request` copies the request as JSON, `message` copies the message's bytes, and `answer` takes a head as JSON and the content's bytes together. The number is that of the endpoint in the order of the names in the manifest.

**Rationale**: The same shape as a theme's route (feature 25), so host, build, and SDKs grow in known places. A message and a picture are bytes, and JSON has no place for them. One call for head and content means that there is never half an answer. A module brings its capability with it (feature 24).

**Alternatives**: A host event with a number, such as 8: events have no answer, and every subscriber could ask for it. Base64 in JSON: a third more bytes, decoded within the plugin's budget.

## R2. The capability

**Decision**: `serve-endpoints`, plugins only. Its text: *answer at addresses of its own, to which anybody on the internet can send messages*. `endpoints` without it, and it without `endpoints`, are problems.

## R3. Addresses

**Decision**: `/_whisper/plugins/<publisher>/<name>/` and 1 to 8 segments, from the top of the host whatever the site's base address is, as `/_whisper/health`. The pattern of a theme's routes moves to `domain::address`, and both use it. Literals are compared as all addresses are. A slash at the end makes no difference. There is never a redirect to another way of writing an address.

**Rationale**: Content, routes, redirects, and media are refused below `/_whisper/` already, and a plugin's full name is unique, so no address can have two owners (SC-006). A service that is redirected loses its message or gives up.

**Decision**: Everything else below `/_whisper/` is a plain 404 of the server's own, for every method, without any handler or theme. Today the theme's page for *not found* answers there, and `request.received` is sent.

**Rationale**: FR-007 and SC-007 need one answer that does not depend on what is installed, and US1 says that no code runs for it. A 405 would tell someone who mistyped a webhook's address the wrong thing.

## R4. Where ingress decides

**Decision**: `adapter-http` gets the table of registered endpoints at the start. Ingress makes all checks as before, in the same order, and only replaces the last one, of the method: an address below `/_whisper/` is looked up in the table. The result is a registered endpoint, 405 with its methods, or 404. The port that only redirects to HTTPS goes on refusing every method but `GET` and `HEAD`.

**Rationale**: One comparison of a prefix for all other requests (SC-001). No request can skip a check by naming an endpoint.

## R5. How a message is read

**Decision**: On the asynchronous side, before any place or thread is taken:

1. A stated length over the endpoint's limit is refused with 413, unread.
2. A proof that can be judged without the message is judged (R8).
3. The message is read in pieces. Each is counted against the endpoint's limit (413), 4 MiB for one caller, and 64 MiB for all. Without room the answer is at once 503 with `Retry-After`.
4. After 30 seconds the answer is 408. One that ends too early is dropped with its connection.

`hyper` sends `100 Continue` when reading begins, so only after 1 and 2.

**Rationale**: What is counted is what has arrived, not what was announced: slow callers hold almost nothing. Refusing instead of waiting means that callers who hold memory cannot block each other. 30 seconds permits 1 MiB at 35 KB/s.

**HTTP/2**: a connection may send 32 KiB for each request (feature 19), which a message exceeds. When reading begins, the connection's budget grows by the endpoint's limit and a quarter of it for frames. Messages that nobody reads stay within the window of 64 KiB and the budget as it is.

**Alternatives**: Reserving the whole limit first: 64 idle callers would lock out all others. Giving the message to the plugin in pieces: it would run while it waits.

## R6. Places

**Decision**: At most half of the processors, 1 at least and 8 at most, run endpoint requests at the same moment. A request waits for its place without a thread, at most 1 second, then gets 503 with `Retry-After: 1`. The bus gets a second sandbox for endpoints, so that endpoints and events never queue with each other. The limits for one caller stay.

**Rationale**: A handler is stopped after about 10 ms of work, so half of the processors is the most that callers can take from pages, and no more than 8 of the 64 threads that answer (FR-019, SC-003). Waiting in the sandbox, as today, would hold such a thread.

**Alternatives**: A process or a runtime of its own: nothing is gained, as the operating system shares the same processors. Priorities for threads: differ on each platform.

## R7. The request through the bus

**Decision**: `RequestPhases` gets one more way from *propose* to *answer*: `endpoint`. The order is `request.received` without the query, the handler, the plugin events that it emitted, `response.answering`, *apply* with *no page*, `response.sent`. `content.resolved` is not sent. A new phase, `Endpoint`, allows the log, the three functions of R1, and `emit`; a subscriber in it may read its event and write to the log.

**Rationale**: Types keep the order, as for pages. Proposals of `request.received` are judged as for a file: there is no page, so nothing is applied. Emitting reuses `emitting` as it is, with the endpoint in the place of the host event: receivers need `observe-requests`, and the parts are of what the handler left.

**Budget**: 20,000,000 units and 100 ms, the limits of one invocation. Handlers of events keep theirs of feature 22, 50 ms for all of them before the answer, so a request to an endpoint takes at most 150 ms of handlers besides the arrival of its message and its wait.

## R8. Proofs

**Decision**: Pure functions in `domain::proof`, in two steps. The first takes the headers and the moment, and refuses what it can. The second takes the message. Only its result, `Proven`, makes a call, so no path can forget the check.

| Form | Header | Signed | Written as | Key |
|------|--------|--------|------------|-----|
| `github` | `X-Hub-Signature-256` | the message | `sha256=` and hex | the secret's text |
| `stripe` | `Stripe-Signature`: `t=…,v1=…` | time `.` message | hex; several `v1` | the secret's text, with `whsec_` |
| `shopify` | `X-Shopify-Hmac-Sha256`, or `Shopify-Hmac-Sha256` | the message | base64 | the secret's text |
| `slack` | `X-Slack-Signature`, `X-Slack-Request-Timestamp` | `v0:` time `:` message | `v0=` and hex | the secret's text |
| `standard-webhooks` | `webhook-id`, `webhook-timestamp`, `webhook-signature` | id `.` time `.` message | `v1,` and base64; several, with spaces between | base64 after `whsec_`, 24 to 64 bytes |
| a token | the one the endpoint names; in `Authorization` after `Bearer ` | — | the secret itself | — |

All signatures are HMAC-SHA256. GitLab's signing tokens are `standard-webhooks`; its older token is `X-Gitlab-Token`. A header that must be there once and is there twice is no right proof. A time may be 5 minutes off in either direction.

**Constant time**: the signature is computed once and compared by `hmac`'s own comparison, with each given one. For a token, HMACs of both are compared, so not even its length matters.

**Alternatives**: Checking in `adapter-http`: then test files would need a second implementation. A form that a plugin describes itself, with header, prefix, and encoding: more ways to describe a weak one; it can be added when a service needs it.

## R9. HMAC

**Decision**: The crate `hmac` 0.13 as a direct dependency of `domain`. It is in the lock file already, through `ssh-key`, is made by the same people as `sha2`, and works with the version of `sha2` that `domain` uses.

**Alternatives**: `aws-lc-rs`: C code, which `domain` must not need. Writing it on top of `sha2`: 20 lines, but comparing in constant time is what should not be written again.

## R10. Names of secrets

**Decision**: `plugin.<publisher>.<name>.<secret>`, such as `plugin.acme.shop.signing`. In publisher and name, a dot is written `_.` and an underscore `__`. The endpoint's part has 1 to 32 lower-case letters, digits, and `-`. A name over the 128 characters of the store is a problem when validated.

**Rationale**: Publishers and names may have dots, so without this `a.b/c` and `a/b.c` would share their secrets (FR-032). Most names have neither character and stay as one expects.

**Decision**: `whisper serve` reads them at its start through `read_secret`, as the new trusted reader `EndpointProofs`, and only when a registered endpoint needs one. Missing, unreadable, and not usable for its form are all a warning with the reason and the command, and 503 at the endpoint.

## R11. Answers

**Decision**: The lists of [the HTTP contract](contracts/http.md). The whole answer is checked in `domain` before anything is sent; a bad one is `Ending::BadAnswer`, as for themes.

- **SVG and feeds** are permitted, because the pictures that a plugin can draw are mostly SVG. Opened by themselves they could run scripts, so every answer has `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox`, which stops scripts, forms, and loading anything.
- **`Referrer-Policy: no-referrer`**, because the query of a payment callback must not travel on.
- **401, 405, 408, and 413** cannot be answered by a plugin: they are the server's, and always mean the same.
- **An endpoint with a proof** always gets `no-store`, whatever the plugin says. A cache would give its answer to anybody.
- **The tag** is the SHA-256 of type and content, made by the server for every 200 to `GET`.

**401** has `WWW-Authenticate: Proof`, which HTTP requires. It is the same for every form, and no browser asks for a password because of it.

## R12. The SDK

**Decision**: In Rust a macro `endpoint!`, and `plugin!` gets `endpoints: [Type => handler]`. In AssemblyScript the declarations are in `package.json`, and the project exports a handler with the endpoint's name in lowerCamelCase. As with plugin events (feature 81, R10 and R11), and for the same reasons. A handler returns its answer; one that returns nothing does not compile.

## R13. Versions

**Decision**: Host interface 0.3.4. The build asks for `^0.3.4` only for a plugin with endpoints (FR-028).
