# Contract: Manifest, Policy, and Reports

## Manifest

```toml
# the emitter, acme/shop
[capabilities.emit-events]
need = "required"

[emits."product.viewed"]
description = "A visitor looks at a product."
values = { product = "text", price = "number", tags = "text[]", note = "text?" }

# the subscriber, beta/stats
[listens."acme/shop:product.viewed"]
need = "optional"                       # `required` unless given
values = { product = "text", note = "text?" }
```

`values` may be left out when there are none. Problems, each at its place: `plugin-event` for a bad name, an unknown type, too many, an own event in `listens`, or either table in a theme; `capability-not-requested` for `emits` without `emit-events`; and one for `emit-events` without `emits`. A handler without a subscription, and the reverse, are the problems that exist, now for `events` and `listens` together.

## Policy

`emit-events` allows: *send events to other plugins, which can tell them about visitors' requests*. `observe-requests` now says: *receive the method, path, query, and some headers of each visitor request, and what other plugins tell about requests*. Existing grants stay as they are.

## Site checks

`whisper validate`, `whisper extension install`, and the start of a server decide alike:

| Code | When | `validate` | `install` | Server start |
|------|------|-----------|-----------|--------------|
| `events-not-matched` | a required subscription does not fit | problem | notice, so that plugins can be installed in any order | the subscriber is not loaded |
| `events-left-out` | an optional one does not fit | notice | notice | loaded without it |
| `never-emitted` | the emitter is not granted `emit-events` | notice | notice | — |
| `requests-not-observed` | a subscriber lacks `observe-requests` | notice | notice | told with the subscriptions |

`whisper extension validate` of a package alone gives `requests-not-observed` when the plugin listens and does not request `observe-requests`. Each names both plugins, the event, and each value with what is wrong, and a close name for an unknown event. `install` of a new version of an emitter also tells which installed subscribers would no longer fit.

## Reports

`whisper extension validate` and `install` list `emits` with values and descriptions, and `listens` with values and need. `whisper serve` lists for each plugin the plugin events that it receives. In JSON: `emits` and `listens` in `extension-report.schema.json`, `extensions.plugin_events` in `serve.schema.json`. A new version that emits or listens to more than before is shown in the changes of `install`, as new capabilities are.

## Projects

| Rust: `Cargo.toml` | AssemblyScript: `package.json` | |
|---|---|---|
| — (from the code) | `whispercms.emits`, `whispercms.listens` | declarations |
| `package.metadata.whispercms.optional` | `whispercms.optional` | may name `acme/shop:product.viewed` |

## Telemetry

Metrics: `whisper.events.emitted` by outcome (`sent`; `unheard`, when nobody may receive it; `discarded`, when its handler failed or left too little for the calls that it would cause), `whisper.events.refused` by reason. `whisper.extension.handled` and `whisper.extension.dispatch.duration` have the event label `plugin` for all plugin events, so that a plugin cannot make metrics grow; `handled` gets the outcomes `used-up` and `too-little`. The span of a dispatch has the event's full name. Never a value. Warnings for refusals and for `too-little` come once a minute for each plugin. `X-Whisper-Handlers` in development mode shows a subscriber with the event's full name.
