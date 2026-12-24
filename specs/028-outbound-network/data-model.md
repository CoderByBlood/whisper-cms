# Data Model: Outbound Network Capability

Declarations, grants, and keys are read once at the start. Calls and the state of services are in memory only. Nothing is stored.

## `domain::service` (new)

| Type | Fields | Rules |
|------|--------|-------|
| `ServiceHost` | name or IP address, port | lower case, a DNS name with a dot, or `localhost`, or an address; port 443 unless given; no wildcard, user, or path. A name with one label or an address is valid only with an internal grant |
| `Service` | description, `Option<KeyNeed>`, `waits` | description at most 500 characters |
| `Services` | `BTreeMap<ServiceHost, Service>` | at most 20 |
| `KeyNeed` | `Bearer`, `Header(name)`, or `User(name)`, and `SecretLabel` | the header is none of the refused ones; the user has 1 to 128 visible ASCII characters without `:` |
| `ServiceKey` | the header's name and value, and what to look for in answers | made from a `SecretValue` of 8 bytes or more; wiped when dropped; `Debug` shows nothing |
| `ServiceGrant` | host, `internal`, `encrypted`, `wait` | `encrypted = false` only with `internal` |
| `ServiceGrants` | by `ServiceHost` | 1 to 20 with `call-services`, none without; one with `wait` needs `wait-for-services`, and the reverse |
| `ServiceCall` | service, method, path, headers, message, note, time, `repeat` | made only by `ServiceCall::parse(head, message)`; [limits](contracts/services.md#a-call) |
| `ServiceAnswer` | status, headers, content | 100 headers with 64 KiB, content 1 MiB |
| `CallFailure` | the kinds of research R10 | the names never change |
| `CallRefusal` | why a call was not taken | [the codes](contracts/host-interface.md#results) |
| `Outcome` | the service, the note, and an answer or a failure | canonical JSON, without the content |
| `Breaker` | failures in a row, `Closed`, `Paused { until, pause }`, `Trying` | research R10; pure, moments are arguments |
| `is_public` | — | research R6 |
| `configuration::OutboundSettings` | proxy, user, direct hosts | [instance settings](contracts/configuration.md#instance-settings); `Debug` and problems never show a value |

`ServiceCall::parse` never looks at a grant, so refusals tell a plugin nothing that its manifest and its grant do not.

### States of a service, for one plugin

| From | When | To |
|------|------|----|
| `Closed` | the 5th failure in a row | `Paused`, 30 s |
| `Paused` | its time is over and a call is due | `Trying`, with that call |
| `Trying` | the call succeeds | `Closed`, 0 failures |
| `Trying` | the call fails | `Paused`, twice as long, at most 10 min |

## Changed types of `domain`

| Type | Change |
|------|--------|
| `Capability` | `CallServices`, `call-services`; `WaitForServices`, `wait-for-services`; plugins only |
| `EntryPoint`, `Phase`, `HostCall` | `Outcome`; `Outcome`; `ServiceCall`, `ServiceOutcome`, `ServiceContent`, `ServiceWait` |
| `Manifest`, `project::Settings`, `compose` | `services` |
| `policy::Grants` | `services` |
| `trial::{Sent, Expectation, StepResult}` | [test files](contracts/test-file.md) |

## `application::extensions::outbound` (new)

| Type | Purpose |
|------|---------|
| `Outbound` | the granted services with their keys, shares, queue, and breakers. Changed under one lock, never during a call or a handler |
| `Reserved` | room for one call; gives it back when dropped, unless it is committed |
| `Origin` | what caused a call: the span, whether it was of a request, and how long its chain is, 1 to 5 |
| `Ready` | an attempt with its key, address rule, and time: what the port `ServiceCaller` gets |
| `Due` | what is to be done now: an attempt, a handler for an outcome, or nothing until a moment |

## A background call

1. **Checked** by `parse`, phase, capability, grant, chain, minute, and room. Refused: the handler gets the code.
2. **Reserved** until the handler ends. It failed: released.
3. **Waiting**, in the order of its plugin; plugins take turns.
4. **Under way**: no key, or paused: fails without an attempt. Otherwise up to 3 attempts.
5. **Ended**: `whispercms_outcome` runs once. In quarantine: dropped and counted.
6. **Gone**: its room is free.
