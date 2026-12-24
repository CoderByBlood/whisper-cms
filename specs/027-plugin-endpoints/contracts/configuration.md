# Contract: Manifest, Secrets, Policy, and Reports

## Manifest

```toml
[capabilities.serve-endpoints]
need = "required"

[endpoints.order-paid]
method = "POST"
path = "orders/{number}/paid"
description = "The payment provider says that an order was paid."
headers = ["webhook-id"]
largest_message = 16384                 # bytes; 65536 unless given
proof = { signature = "stripe", secret = "signing" }

[endpoints.sync]
method = "POST"
path = "sync"
proof = { token = "X-Gitlab-Token", secret = "gitlab" }

[endpoints.calendar]
method = "GET"
path = "events.ics"
```

`signature` is `github`, `stripe`, `shopify`, `slack`, or `standard-webhooks`. `token` names a header; in `Authorization` the token comes after `Bearer `. Endpoints of one plugin may share a secret.

Problems, each at its place: `endpoint` for a bad name, path, method, header, size, or proof, too many, two that overlap, a secret's name that is too long, or the table in a theme; `capability-not-requested` for `endpoints` without `serve-endpoints`; and one for the reverse. The build and `validate` report an endpoint without a handler, and the reverse, as for events.

## Headers that no plugin sees

`authorization`, `proxy-authorization`, `cookie`, `x-api-key`, `x-csrf-token`, `forwarded`, every `x-forwarded-…`, `x-real-ip`, `x-client-ip`, `x-cluster-client-ip`, `true-client-ip`, `cf-connecting-ip`, `fastly-client-ip`, `via`; the headers of all signatures above but `webhook-id` and `webhook-timestamp`; `x-hub-signature`; `x-gitlab-token`; and the header of the endpoint's own token.

## Secrets

```sh
whisper secret set plugin.acme.shop.signing --environment production
```

The name is `plugin.`, publisher, name, and the endpoint's `secret`. In publisher and name, `.` is written `_.` and `_` is written `__`. Reports always show the full name. A server takes secrets at its start. When one is changed at the service, set it here and start the server again; services that send several signatures meanwhile lose nothing.

A secret that is missing, cannot be read, or does not fit its form is a warning at the start with this command, and the endpoint answers 503.

## Policy

`serve-endpoints` allows: *answer at addresses of its own, to which anybody on the internet can send messages*. Without the grant, nothing is registered.

## Reports

`whisper extension validate`, `install`, and `whisper serve` list for each endpoint: methods, the full address with the site's host when it is known, description, headers, largest message, and the proof with the secret's full name, or *anybody can send messages to it*. `install` shows new and changed endpoints of a new version among its changes, one that no longer needs a proof as a warning. `serve` lists only those that are registered, and whether the secret of each is there. In JSON: `endpoints` in `extension-report.schema.json` and `extensions.endpoints` in `serve.schema.json`.

## Projects

| Rust: `Cargo.toml` | AssemblyScript: `package.json` | |
|---|---|---|
| — (from the code) | `whispercms.endpoints` | declarations, with the fields of the manifest |

## Telemetry

Metrics: `whisper.endpoint.requests` by outcome (`answered`, `not-modified`, `failed`, `quarantined`, `busy`, `no-secret`, `unproven`, `too-large`, `too-slow`, `no-room`, `left`), `whisper.endpoint.duration`, `whisper.endpoint.unproven` by reason, and `whisper.endpoint.messages.held` in bytes. The span `whisper.endpoint.request` has the plugin, the endpoint's name, and its path as declared. A refused proof is a warning with these and the reason, once a minute for each endpoint and reason. It has the address as it is declared; the request's own span has no path, as before. No query, varying segment, header value, message, secret, or proof is ever recorded.
