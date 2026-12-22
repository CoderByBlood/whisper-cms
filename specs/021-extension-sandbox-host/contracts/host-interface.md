# Contract: Host Interface 0.2.0

For modules of extensions. `docs/guide/extensions.md` gets this as its reference.

## What the host calls

| Export | Type | When |
|--------|------|------|
| `whispercms_start` | `() -> ()` | Once for a server's start, before it listens. Optional. If it fails, the extension is not loaded |

Every call is in a new instance: memory, globals, and tables are as the module defines them. Any other export that begins with `whispercms_` is refused.

## What the module may call

| Import | Type | Capability |
|--------|------|------------|
| `whispercms:log` `write` | `(level: i32, address: i32, length: i32) -> i32` | `log` |

`level`: 0 debug, 1 info, 2 warning, 3 error; any other is a fault. `address` and `length` give UTF-8 text in the exported memory `memory`. Returns 0 written, 1 denied, 2 over a limit and left out. A text over 1,000 bytes is cut at a character and is 0.

## The limits

The values of data-model.md, `InvocationLimits`, with the cost in units (research R3).

## The manifest and the policy

As in research R7.

## The example

```wat
(module
  (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "Hello from an extension")
  (func (export "whispercms_start")
    (drop (call $write (i32.const 1) (i32.const 0) (i32.const 23)))))
```
