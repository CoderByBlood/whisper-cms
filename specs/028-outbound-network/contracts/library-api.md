# Contract: Library API

| Item | Crate | Contract |
|------|-------|----------|
| `service::*` | domain | [data-model.md](../data-model.md). Pure. `ServiceCall::parse(&[u8], Vec<u8>) -> Result<ServiceCall, CallRefusal>`; `is_public(IpAddr) -> bool`; `Breaker::{may_try, ended}` take the moment |
| `ServiceCaller` | application, new port | `call(&self, ready: Ready, done: impl FnOnce(Result<ServiceAnswer, CallFailure>) + Send + 'static)`. Returns at once; calls `done` exactly once, at the latest when the time of `ready` is over. Sends a call only to an address that `ready` permits, or, through a proxy, to a server that proved the name of `ready`; once. Conformance suite `service_caller` |
| `HandlerPlace` | application, new port | `without<R>(&mut self, until: Instant, wait: impl FnOnce() -> R) -> Option<R>`. Gives the place back, does `wait`, and takes one again; `None` when none is free until then. Conformance suite `handler_place` |
| `outbound::Outbound` | application, new | `new(services, keys)`, `reserve`, `commit`, `due(now) -> Due`, `ended(attempt, result, now)`, `stop() -> lost`. `compile_fail` doctest: an attempt cannot be made without `Outbound` |
| `outbound::take_keys` | application, new | as `endpoints::take_secrets` |
| `Surroundings::{call_service, wait_for_service, outcome, content}` | application, changed port | by default refused and empty. Conformance suite `surroundings` extended |
| `Sandbox::run` | application, changed port | links the two modules for modules that import them. During a `wait` it holds no place, and the call's time stands still. Conformance suite `sandbox` extended |
| `Call::outcome(OutcomeCall, &InvocationLimits)` | application, new | phase `Outcome` |
| `RequestPhases::endpoint(…, place: impl HandlerPlace)` | application, changed trait | passes the place to the handler's waits |
| `EventBus::with_services(sandbox, services, Outbound)`, `EventBus::work(now) -> Option<Instant>` | application, new | a sandbox for outcomes. `work` does what is due and says when to come again; the binary's thread calls it |
| `TrustedReader::ServiceKeys` | application, changed | the binary reads with it |
| `Toolchain::build` | application, changed port | `Built` has `services`. Conformance suite `toolchain` extended |
| `TrustedReader::OutboundProxy` | application, changed | the binary reads the password of the proxy with it |
| `configuration::OutboundSettings` | domain, new | [the instance settings](configuration.md#instance-settings) |
| `AcmeAuthority::new(settings, proxy, patience)` | adapter-acme, changed | asks the authority through `proxy` if there is one and the host is not direct. The suite of `CertificateAuthority` is run both ways |
| `AuthorityError::Proxy { reason }` | application, new | the proxy is not reached, asks for a password, or refuses. Has the proxy's host, never its user or password |
| `OutboundServices::new(proxy, roots)` | adapter-outbound, new | implements `ServiceCaller`, through `proxy` if there is one and the host is neither internal nor direct; `roots` are trusted besides the system's, and are for tests |

Each new port gets a fake and a suite in `testkit`; the fakes of changed ones change with them.
