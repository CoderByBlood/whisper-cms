# Contract: Manifest, Policy, Keys, Reports, and Telemetry

## Manifest

```toml
[capabilities.call-services]
need = "required"

[capabilities.wait-for-services]
need = "optional"

[services."api.mail.example"]
description = "Sends the confirmation of an order."
key = { bearer = "mail" }

[services."pay.example:8443"]
description = "Says whether an order was paid."
key = { header = "X-Api-Key", secret = "payments" }
wait = true
```

`key` is `{ bearer = "<secret>" }`, `{ header = "<name>", secret = "<secret>" }`, or `{ user = "<name>", secret = "<secret>" }`.

Problems, each at its place: `service` for a bad host, description, or key, too many, one that is there twice, or the table in a theme; `capability-not-requested` for `services` without `call-services`, or `wait` without `wait-for-services`; and one for each reverse. The build and `validate` report services without a handler for outcomes, and the reverse.

## Policy

```toml
[grants."acme/shop"]
capabilities = ["call-services", "serve-endpoints", "wait-for-services"]
services = [
  "api.mail.example",
  { host = "pay.example:8443", wait = true },
  { host = "mailer.lan:8025", internal = true, encrypted = false },
]
```

`services` has 1 to 20 hosts; it is needed with `call-services`, and only with it. A granted host that the plugin does not declare is a warning. A required `call-services` is granted if at least one declared host is; the reports name the others.

- `call-services` allows: *send what it knows to the services named in the grant, and get their answers*.
- `wait-for-services` allows: *let callers of its endpoints wait up to 3 seconds for these services*.

## Keys

`whisper secret set plugin.acme.shop.mail --environment production`, with the names of feature 27. A key that is missing, cannot be read, or has fewer than 8 bytes is a warning at the start with this command, and calls end as `no-key`.

## Instance settings

```toml
[outbound]
proxy = "http://proxy.example.lan:3128"
proxy_user = "whisper"
direct = ["example.lan", "10.0.0.0/8"]
```

| Setting | Allowed values |
|---------|----------------|
| `outbound.proxy` | an `http://` or `https://` address with a host and a port, without a path, user, or password; or `"none"`. Not given: `HTTPS_PROXY`, then `ALL_PROXY`, also in lower case |
| `outbound.proxy_user` | 1 to 128 visible characters without `:`; only with `outbound.proxy`. Its password is the secret `outbound.proxy.password`; without that, a warning at the start, calls end as `no-proxy`, and certificates cannot be obtained |
| `outbound.direct` | at most 100 hosts, with those below them, and networks; only with `outbound.proxy`. Not given: `NO_PROXY` if the proxy is from a variable |

It holds for calls to services and for [automatic certificates](../research.md#r5b-automatic-certificates-through-a-proxy), not for Git pulls and telemetry, which use the variables. Services granted as internal are always called directly; an authority of the own network has to be named in `outbound.direct`. `whisper serve` says which proxy is used, by its host and port only, and whether it is from the setting or a variable.

## Reports

`validate`, `install`, and `serve` list for each service: host, description, key with the secret's full name, whether it is granted, internal, not encrypted, and may be waited for, and for one that is not granted the line that would. `install` shows new and changed services of a new version among its changes. A plugin with `call-services` and any of `observe-requests`, `serve-endpoints`, or a subscription to another plugin's event gets: *it can send what it learns of visitors to these services*. In JSON: `services` in `extension-report.schema.json` and `extensions.services` in `serve.schema.json`.

## Projects

| Rust: `Cargo.toml` | AssemblyScript: `package.json` | |
|---|---|---|
| — (from the code) | `whispercms.services` | declarations, with the fields of the manifest |

## Telemetry

Metrics: `whisper.service.calls` by outcome (`answered`, the kinds of failure, `refused`, `dropped`, `lost`), `whisper.service.duration`, `whisper.service.repeats`, `whisper.service.waiting` and `whisper.service.held` in bytes. The span `whisper.service.call` has the plugin, the host, the method, the outcome, the status, and the number of attempts, and a link to the request or event that caused it. The log says once when a service of a plugin is paused and when it works again, a refused call once a minute for each reason, and calls lost at a stop with their number. A proxy that begins or stops to fail is logged with its host and the reason, never with its user or password. A host that is not declared is written as the plugin gave it, cut to 253 visible characters. No path, query, header value, message, answer, or note is ever recorded.
