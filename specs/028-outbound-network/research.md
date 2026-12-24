# Research: Outbound Network Capability

Read on 2026-12-24: the sources of `wasmi` 2.0.6, `hyper` 1.13.1, `rustls-platform-verifier` 0.7.1, and `reqwest` 0.13.5 as they are in the lock file.

## R1. Names

**Decision**: What a plugin calls is a *service*, named by its host. Manifest: `[services."api.mail.example"]`. Grant: `services`. Capabilities: `call-services`, and `wait-for-services`, which needs the first. Plugins only.

**Rationale**: `Host` is the SDK's name for WhisperCMS itself. Two capabilities show the administrator the additional right as a line of its own; the grant then says for which hosts it holds.

## R2. How a handler calls, and gets the answer

**Decision**: A module `whispercms:services` with `call`, `outcome`, and `content`, and a module `whispercms:services-wait` with `wait`. A call is a head as JSON and the message's bytes. A new export, `whispercms_outcome(service, length)`, is the handler for answers. `outcome` and `content` give the last outcome, in that handler and after a `wait`.

**Rationale**: As for endpoints (feature 27, R1): content is bytes, and a module brings its capability with it. One handler with the note serves all calls, as a call that was handed over has no place in the code to go back to.

## R3. When a call is made

**Decision**: `call` checks the call and reserves room at once, so that the handler learns whether it was taken. The call is committed when the handler came to its end, as proposals and events are, and released when it failed.

**Decision**: It is permitted in *propose*, *finalize*, *system*, *endpoint*, and the new phase *outcome*, and to handlers of plugin events in all of these. `response.answering` permits none.

**Rationale**: A mail plugin that hears `order.paid` of a shop plugin is the most common use, and the spec's words leave it open (Spec Changes 1). Emitting stays refused there; calls cannot go round between plugins, as an outcome goes only to the plugin that called.

**Decision**: What an outcome's handler emits is *of a request* if the first call of its chain was. It then goes only to subscribers with `observe-requests`.

**Rationale**: The note may have something of a visitor in it, and feature 81 promises that such events do not reach others.

## R4. Who decides, and who calls

**Decision**: `application::extensions::outbound` decides, without I/O: the queue, room, shares, pauses, repeats, chains, and what is due at a given moment. A port, `ServiceCaller`, makes one attempt: `call(ready, time, done)`, which returns at once and calls `done` when it ended. A new crate, `adapter-outbound`, implements it. The binary has one thread that asks what is due, starts it, and runs the handlers for answers one after the other, as it has one for certificates.

**Rationale**: `done` is a generic closure, so there is no `dyn` and no async runtime in `application`. A waiting handler blocks on a channel, a background call on nothing. One thread for handlers is their only place (FR-014): they take at most one processor and no place of pages, events, or endpoints. They have a sandbox of their own.

**Decision**: Without a granted service there is no thread, no runtime, and no queue (SC-001).

**Alternatives**: A thread for each call: 16 and more stacks that sleep. Calls on the runtime of `adapter-http`: adapters must not depend on each other, and its handlers would share threads with pages.

## R5. The client

**Decision**: `hyper`'s own HTTP/1.1 client on one connection for each call, `tokio-rustls` for encryption, and `rustls-platform-verifier` for certificates, on a runtime with one thread. The steps are our own: look up the name, drop the addresses that are not permitted, connect to one that is left, encrypt for the name, send, and read within the limits.

**Rationale**: The address that is checked must be the one that is called (FR-004). Here the check has the address in its hand, and nothing between it and the connection can look up again, follow a redirect, keep a cookie, or repeat. All crates are in the lock file.

**Alternatives**:

- `reqwest` with a resolver of ours: the resolver's trait demands two `Box<dyn …>`, a host that is an IP address never reaches it, and redirects, proxies, and repeating must each be switched off and stay so.
- Keeping connections: saves a handshake for plugins that call often. It adds state shared between calls, and a connection that was closed meanwhile looks like a failure. Can be added behind the port.
- HTTP/2: most web interfaces also answer HTTP/1.1. Those that do not, such as Apple's push notifications and gRPC, are left out (Spec Changes 7); it can be added behind the port.

**Decision**: At most 4 of the permitted addresses are tried, one after the other, each with an equal part of what is left of the 5 seconds.

**Certificates**: those that the operating system trusts. The authority of an internal network is added there, as for every other program. Tests give the adapter a further root.

## R5a. Servers that reach the internet through a proxy

**Found**: Git pulls and telemetry use `HTTPS_PROXY`, `ALL_PROXY`, and `NO_PROXY` already, because `reqwest` does. Automatic certificates (`instant-acme`) use no proxy.

**Decision**: Calls go through the proxy of the new instance setting `outbound.proxy`; without it, that of these variables; `"none"` ignores them. `outbound.direct`, or `NO_PROXY`, names hosts that are called directly. The variables are read once at the start, by the matcher of `hyper-util` that `reqwest` uses, so that all of WhisperCMS understands them alike. The setting holds for calls to services and for automatic certificates (R5b). Git pulls and telemetry go on using the variables only, which the documentation says.

**Decision**: The proxy is asked with `CONNECT`, by the client of `hyper` that makes the call itself, for the service's name and port, and the call is encrypted from WhisperCMS to the service, inside that tunnel. The proxy learns the host and nothing of the call. It is reached by `http://` or `https://`, and may ask for a user and password (`Basic`). The password is the secret `outbound.proxy.password`; in the settings file an address with a password is refused, as elsewhere. SOCKS, and proxies that ask for a Windows login, are left out.

**Decision**: Hosts granted as internal are never called through the proxy, so a call that is not encrypted never is either.

**Rule about internal addresses**: behind such a proxy the server often cannot look up public names, and many proxies refuse addresses, so the proxy looks the name up. WhisperCMS then cannot check the address (R6). What protects instead is the certificate: nothing of a call, and no key, is sent before the other side has proved the granted name. An internal server cannot do that, so the most that a false name achieves is a connection, opened by the operator's own proxy, on which nothing but the beginning of encryption is sent. The operator's proxy can forbid that too, which the documentation recommends.

**Alternatives**: Looking the name up here and asking the proxy for the address: keeps the check, and fails in most networks that need a proxy. Doing both, when the lookup works: the proxy may look up something else, so it proves nothing.

**Proxies that open the encryption**: their own authority has to be trusted by the operating system. That is the operator's decision, and such a proxy sees everything, keys included; the documentation says so.

**Failures**: a proxy that is not reached, or that refuses, is the failure `no-proxy`. The log has the proxy's host and why: not reached, asks for a password, or refuses. A setting that is not valid stops the start; variables that cannot be used, such as a SOCKS address, are a warning, and calls end as `no-proxy` instead of going around it.

## R5b. Automatic certificates through a proxy

**Found**: `instant-acme` takes a client of one's own (`Account::builder_with_http`) and implements its trait for every client of `hyper-util`. Tried on 2026-12-24 in a program outside the repository, with the versions of the lock file: with the matcher, `Tunnel`, and `hyper-rustls`, it asks the proxy with `CONNECT` and the password, leaves hosts of `NO_PROXY` out, and a refusal can be told from other failures. It needs no `dyn` in our code.

**Decision**: `adapter-acme` uses such a client when there is a proxy and the authority's host is not direct. Otherwise it uses that of the library, as before. `authority_root` holds in both cases. A failure of the proxy is a new `AuthorityError::Proxy`, which is tried again as an authority that cannot be reached.

**What it does not solve**: the authority must still reach this server on port 443 or 80, to see that the host name leads to it. A proxy for the way out does not help with the way in. A server that cannot be reached from the internet needs its own certificate or a proxy in front, as before, and the documentation says so.

**What changes for servers that run now**: where `HTTPS_PROXY` is set, certificates are obtained through that proxy from this version on. An authority in the own network has to be in `outbound.direct` or `NO_PROXY`. The changelog says so.

**Alternatives**: One client for both adapters: they must not depend on each other, and need different things of it. What they share is the settings type in `domain`, the choice of the proxy in `application`, and the matcher of `hyper-util`. The calls of plugins do not use its `Tunnel`: its errors do not tell a refusal from another status, and with it the parts of `hyper-util` for whole clients would be needed there, too.

## R6. Internal addresses

**Decision**: `domain::service::is_public(IpAddr)`, by IANA's registries of special addresses. IPv4: all but the listed ranges (this network, private, shared, loopback, link-local, protocol assignments, documentation, benchmarking, 6to4 relays, multicast, reserved, broadcast). IPv6: only `2000::/3`, without protocol assignments, documentation, and 6to4. An IPv4 address inside an IPv6 one (mapped, or NAT64 in `64:ff9b::/96`) is judged as that IPv4 address.

**Rationale**: The standard library's `is_global` is not stable. For IPv6 a list of what is permitted is safer than one of what is not. NAT64 is how servers with only IPv6 reach IPv4.

**Decision**: `internal = true` in the grant permits every address for that host, and `encrypted = false` is permitted only with it. Such a grant is a line of its own in the reports.

## R7. What a plugin may say in a call

**Decision**: It names the service as declared, never an address. The path begins with `/`, has at most 8 KiB of visible ASCII, and no `#` or `\`. At most 40 headers with 16 KiB, with names that are tokens and values of visible ASCII, spaces, and tabs. Refused are the headers of [the contract](contracts/services.md#headers), and the one that carries the service's key.

**Decision**: Every call has `User-Agent: WhisperCMS (acme/shop)`, `Accept-Encoding: identity`, `Host`, `Connection: close`, and `Content-Length` when there is a message.

**Rationale**: The path and headers are given to `hyper` as types that cannot hold a line break; the check in `domain` is what tests can prove (SC-004). An answer that is compressed nevertheless is a failure: the key could not be found in it (R9), and unpacking has no natural limit.

## R8. Waiting

**Decision**: `wait` stops the instance: the function ends with an error of the host that `wasmi` hands to the engine's loop as `HostTrap`, and the loop later resumes the instance with the result. In between, the loop gives back the sandbox's place, and through the new port `HandlerPlace` the one that `adapter-http` holds. Then the call is made, and both places are taken again. The time in between is added to the handler's deadline.

**Rationale**: Endpoints have as few as one place (feature 27, R6). A handler that kept it for 3 seconds would stop all other endpoints (FR-016). An instance that is stopped does nothing, so it needs no place.

**Budget**: 3 seconds for each request, of which services get at most 2.5: the rest is for getting the places back. If they are not free in time, the request ends as *busy*, with 503. A handler holds a place for at most 100 ms, so this needs a server that is overloaded (Spec Changes 3).

**At one time**: 8 handlers for the server and 2 for each plugin. With the 8 that run at most, 16 of the 64 threads that answer are taken, and up to 128 MiB for the instances that wait. One more is refused.

**Alternatives**: Letting the host's function block: simple, and it keeps the place. Asynchronous functions: `wasmi` has none.

## R9. Keys

**Decision**: `key = { bearer = "mail" }`, `{ header = "X-Api-Key", secret = "mail" }`, or `{ user = "api", secret = "mail" }`. Names of secrets are those of feature 27 (R10 there); both features may share one. The trusted reader is `ServiceKeys`. The key is added in the adapter, after everything that a plugin gave was checked.

**Decision**: An answer in whose headers or content the secret is found as it is, as it was sent, or in base64 or percent-encoding is the failure `gave-key`. Secrets below 8 bytes are not usable, as they would be found by chance. A service that changes it in another way is not recognized, which the documentation says (Spec Changes 4).

**Rationale**: Services that echo requests, for tests or in error pages, are common; a service that hides the echo is against the site, and has the key anyway.

## R10. Failures, pauses, and repeats

**Kinds**: `not-permitted` (only internal addresses), `not-found`, `no-proxy`, `no-connection`, `bad-certificate`, `timed-out`, `broken-off`, `too-large`, `bad-answer`, `gave-key`, `no-key`, `paused`.

**Decision**: Each attempt has the 30 seconds, or less if the plugin says so (Spec Changes 2). Repeats come 2 and 10 seconds after a failure. An attempt that did not reach the service (`not-found`, `no-proxy`, `no-connection`, `bad-certificate`, `timed-out` before anything was sent) is always repeated; one that may have is repeated if the method is `GET`, `HEAD`, `PUT`, or `DELETE`, or the plugin says `repeat`. Never repeated: `not-permitted`, `too-large`, `bad-answer`, `gave-key`, `no-key`, `paused`. A `wait` is never repeated.

**Pauses**: as in FR-022, for each plugin and service, of attempts. `no-key` and `paused` do not count. While paused, one call tries when the pause is over, and others fail until it ended.

**Decision**: A repeat waits its time also while the service is paused. If the pause is not over then, no further attempt is made, and the call ends with the result of its last attempt, not as `paused`. If it is over, the repeat may be the one call that tries. `paused` is only for calls that were never attempted.

**Rationale**: Fixed pauses, as the spec demands them. The times are given to the decision as arguments, so tests need no waiting.

## R11. Room

| What | For one plugin | For the server |
|------|----------------|----------------|
| Calls that wait to be made | 64 | 64 for each plugin |
| Calls under way, until their handler ran | 4, or fewer with more than 4 plugins | 16, or 1 for each plugin |
| Messages and notes that wait | 4 MiB, or a smaller share, at least 1.25 MiB | 32 MiB, or 1.25 MiB for each plugin |
| Calls in a minute, waiting ones included | 120 | — |
| Calls that one handler hands over | 16 | — |

**Decision**: What a plugin may use is its share, worked out at the start from the number of plugins that may call. Plugins take turns.

**Rationale**: With shares, nobody can use what others have (FR-024), whatever they do. Answers take 1 MiB each, so 16 for calls under way and 8 for waiting handlers. Altogether at most 56 MiB with up to 16 such plugins, and nothing when no call is made.

## R12. Stopping

**Decision**: The thread goes on while the server finishes its requests. When the server has stopped, no further call is started, and what is left is dropped and logged for each plugin.

## R13. Tests of plugins

**Decision**: A step of a test file says what services answer. Calls are checked as on a server, and made after the step, with the handler for answers and its chain. Pauses, repeats, room, and calls in a minute are not simulated: they depend on time and on other plugins (Spec Changes 6).

## R14. Versions

**Decision**: Host interface 0.3.5. The build asks for `^0.3.5` only for a plugin with services.

## R15. The rule about models

**Decision**: Constitution 5.0.0, as approved. `HostCall::ServiceWait` is permitted only in `Phase::Endpoint`, which a test of all phases and calls proves. `adapter-outbound` is added to the crates of `request-path.toml`, so it cannot reach the model gateway or a client library for models.
