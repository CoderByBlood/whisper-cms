# Contract: Host Interface 0.3.0

For modules of extensions. `docs/guide/extensions.md` gets this as its reference. Everything of 0.2.0 stays.

## What the host calls

| Export | Type | When |
|--------|------|------|
| `whispercms_start` | `() -> ()` | As in 0.2.0 |
| `whispercms_event` | `(event: i32, length: i32) -> ()` | For each event the manifest subscribes to. Required when `events` or `listens` is not empty; refused when both are empty (`listens` since 2026-12-23, feature 81) |

`event`: 1 `request.received`, 2 `content.resolved`, 3 `response.answering`, 4 `response.sent`, 5 `system.started`,
6 `system.stopping`; 7 an event of another plugin (since 2026-12-23, feature 81), 8 `sitemap.entries`, 9 `sitemap.additions` (since
2026-12-27, feature 38). `length`: the bytes of its data.

## What the module may call

| Import | Type | Capability | Phases |
|--------|------|------------|--------|
| `whispercms:log` `write` | as in 0.2.0 | `log` | all in which extension code runs |
| `whispercms:events` `read` | `(address: i32, capacity: i32) -> i32` | none | propose, finalize, system |

`read` copies the event's data to `address` in the exported memory when `capacity >= length`, and returns `length` either way;
`-1` out of phase. An address or capacity outside the memory is a fault.

## The data

Canonical JSON as research R5 lists, at most 16 KB, each value at most 4 KB, `cut` naming what was cut.

## The manifest

```toml
host_interface = "^0.3"
events = ["request.received", "system.started"]

[capabilities.log]
need = "required"

[capabilities.observe-requests]
need = "required"
```

(Corrected during implementation: capabilities are tables with `need`, as feature 21 defined them.)

## Budgets

Handlers of `request.received`, `content.resolved`, and `response.answering` share 40 million units and 50 ms of processor time per request, in equal
shares, each at most the limits of one invocation. By the clock, the plugins of a request together take at most 1 second, the time in which
they wait for a service aside; what is not done by then is stopped as `overdue`, which is no failure (changed on 2026-12-27 by feature 38,
AD-158). The handlers of `response.sent` have a budget of the same size; system events get the
limits of one invocation.

## The example

```wat
(module
  (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
  (import "whispercms:events" "read" (func $read (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "whispercms_event") (param $event i32) (param $length i32)
    (drop (call $read (i32.const 0) (i32.const 16384)))
    (drop (call $write (i32.const 1) (i32.const 0) (local.get $length)))))
```

It writes each event's data to the log, as JSON.
