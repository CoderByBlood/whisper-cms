# Data Model: Plugin Endpoints

Declarations and secrets are read once at the start. Everything else is of one request. Nothing is stored.

## `domain::endpoint` (new)

| Type | Fields | Rules |
|------|--------|-------|
| `EndpointName` | text | 1 to 32 lower-case letters, digits, and `-`, beginning with a letter and not ending with `-` |
| `EndpointMethod` | `Get`, `Post` | `Get` also answers `HEAD` |
| `EndpointPath` | pattern | 1 to 8 segments, literal or named, without a slash at either end |
| `SeenHeader` | text | lower case, at most 20 for each endpoint; none of the list in [the contract](contracts/configuration.md#headers-that-no-plugin-sees), nor the one of its own token |
| `MessageLimit` | bytes | 1 to 1,048,576; 65,536 unless given; `POST` only |
| `Endpoint` | method, path, description, headers, limit, `Option<ProofNeed>` | description as that of a plugin event, at most 500 characters |
| `Endpoints` | `BTreeMap<EndpointName, Endpoint>` | at most 50; no two with the same method and overlapping paths |
| `EndpointTable` | the endpoints of all plugins with the grant, by `ExtensionId` | `find(path, method) -> Found \| OtherMethods(list) \| Nothing`; `text()` is part of the fingerprint, only when there are any |
| `EndpointRequest` | method, path, segments, query, headers, moment, length of the message | canonical JSON; never cut, as an address has at most 8 KiB and a head 16 KiB |
| `EndpointAnswer` | `Content`, `Empty`, or `Redirect`, and headers | made only by `EndpointAnswer::parse(head, content)`; lists and limits in [the HTTP contract](contracts/http.md) |
| `EndpointAnswerProblem` | why it is refused | never has anything of the answer |

## `domain::proof` (new)

| Type | Fields | Rules |
|------|--------|-------|
| `SecretLabel` | text | as `EndpointName` |
| `ProofNeed` | `Signature(Form)` or `Token(header)`, and `SecretLabel` | a signature only for `POST` |
| `Form` | `Github`, `Stripe`, `Shopify`, `Slack`, `StandardWebhooks` | research R8 |
| `ProofKey` | form and secret | made from a `SecretValue`; wiped when dropped; `Debug` shows nothing |
| `Pending` | what is left to compare | made only by `ProofKey::begin(headers, moment)` |
| `Proven<M>` | the message | made only by `Pending::finish(message)`, or for an endpoint that needs no proof |
| `Unproven` | `Missing`, `Malformed`, `Repeated`, `Time`, `Wrong` | for the log and metrics; never for the caller |

`SecretName::of_plugin(&ExtensionId, &SecretLabel)` gives the name (research R10); different pairs never give the same one.

## Changed types of `domain`

| Type | Change |
|------|--------|
| `address::Pattern` | moved from `theme::RoutePattern`, which keeps its own rules around it |
| `address` | `servers_own(path)`: health, below a plugin's place, or neither |
| `Capability` | `ServeEndpoints`, `serve-endpoints`; plugins only |
| `EntryPoint`, `HostCall`, `Phase` | `Endpoint`; `EndpointRequest`, `EndpointMessage`, `EndpointAnswer`; `Endpoint` |
| `Manifest`, `project::Settings`, `compose` | `endpoints` |
| `trial::{Sent, Expectation, StepResult}` | [test files](contracts/test-file.md) |

## `application::extensions`

| Type | Purpose |
|------|---------|
| `endpoints` (new) | registers what is granted, takes the secrets, and makes the call of a proven request, with no I/O of its own |
| `Call`, `Invocation` | `Call::endpoint`; `during` is a host event or an endpoint; the answer has a head and content |
| `EventBus` | a second sandbox; `RequestPhases::endpoint` |

## From request to answer

1. **Ingress**: every check of feature 19; then the table: found, 405, or 404.
2. **Ready**: the secret is missing: 503.
3. **Proof, first step**: refused: 401, and the message stays unread.
4. **Message**: arrives within its limits, or 413, 408, or 503.
5. **Proof, second step**: refused: 401.
6. **Place**: free within a second, or 503.
7. **Bus**: `request.received`, the handler, its plugin events, `response.answering`.
8. **Answer**: checked before (7) goes on after the handler. Bad, failed, or out of budget: 500. Quarantined: 503. Known to the caller: 304.
9. **After it was sent**: `response.sent`.
