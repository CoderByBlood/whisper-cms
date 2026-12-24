# Contract: Library API

| Item | Crate | Contract |
|------|-------|----------|
| `endpoint::*`, `proof::*` | domain | [data-model.md](../data-model.md). Pure. `EndpointTable::find`; `EndpointAnswer::parse(&[u8], Vec<u8>, &BaseAddress) -> Result<EndpointAnswer, EndpointAnswerProblem>`; `ProofKey::begin(&self, headers, Timestamp) -> Result<Pending, Unproven>`; `Pending::finish(self, message) -> Result<Proven<M>, Unproven>`; `ProofKey::sign(message, id, Timestamp)` gives the headers of a right proof, for tests |
| `Surroundings::message(&self) -> &[u8]` | application, changed port | by default empty. Conformance suite `surroundings` extended |
| `Sandbox::run` | application, changed port | links `whispercms:endpoint` for modules that import it; gives the call and keeps the last answer, of too large a one only one byte more. Conformance suite `sandbox` extended |
| `Call::endpoint(EndpointCall, &InvocationLimits)` | application, new | phase `Endpoint` |
| `RequestPhases::endpoint(proposed, EndpointAsked, make, facts)` | application, changed trait | the only other way from *propose* to *answer*. The handler, its plugin events, then `response.answering`. `EndpointAsked` has only a `Proven` message. `make` turns the `EndpointOutcome` into what `response.answering` tells. `EndpointOutcome` is `Answered`, `Failed`, `Quarantined { retry }`, or `Busy`. `compile_fail` doctests as for the other phases |
| `RequestPhases::endpoints(&self) -> &Registered` | application, changed trait | the `EndpointTable` that ingress looks up, and the keys for proofs; fixed while the server runs |
| `EventBus::with_endpoints(sandbox, Registered)` | application, new | a sandbox apart from that of events, so that neither takes the places of the other |
| `endpoints::take_secrets(table, read) -> (Keys, Vec<SecretWarning>)` | application, new | asks `read` once for each secret; every endpoint without a key is unavailable |
| `TrustedReader::EndpointProofs` | application, changed | the binary reads with it, and gives the keys to the bus |
| `Toolchain::build` | application, changed port | `Built` has `endpoints`. Conformance suite `toolchain` extended |
| `Limits` | adapter-http, changed | `message_time` 30 s, `messages` 64 MiB, `visitor_messages` 4 MiB, `endpoint_wait` 1 s, `endpoint_places` |

No port is new. Each changed port's fake in `testkit` changes with it, and passes the extended suite.
