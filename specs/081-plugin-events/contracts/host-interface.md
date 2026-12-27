# Contract: Host Interface 0.3.3

Adds to 0.3.2. Nothing of 0.3.2 changes. Plugins only.

| Module | Function | Type | Capability |
|--------|----------|------|------------|
| `whispercms:plugin-events` | `emit` | `(i32, i32) -> (i32)` | `emit-events` |

`emit(address, length)` emits the event whose JSON is there. It may be called while handling an event of a request or of the system, a request to an endpoint, or what came of a call to a service (features 27 and 28, since 2026-12-24). It may not be called in `whispercms_start`, nor while handling an event of a plugin or, since 2026-12-27 (feature 38, AD-155), of the sitemap. If the handler then fails, none of its events is sent.

```json
{"event":"product.viewed","data":{"product":"A-17","price":12.5,"tags":["boats","wood"]}}
```

`event` is a name in the plugin's own `emits`. `data` has every value that must be there, and no other than those declared. An integer is written without a fraction or exponent.

## Results

| Number | Name | Meaning |
|--------|------|---------|
| 0 | — | taken; it does not tell whether anyone subscribes |
| -1 | — | not in this phase |
| -2 | — | the capability is not granted |
| 1 | `malformed` | not the JSON of an event |
| 2 | `too-many` | the handler emitted 16 already |
| 3 | `too-large` | more than 16 KB, or a value of more than 4 KB |
| 4 | `not-declared` | the manifest does not declare this event |
| 5 | `values` | a value is missing, there twice, not declared, or of another type |

A result other than 0 is no failure. Bytes outside the memory and text that is not UTF-8 are a fault, as everywhere. **Work**: 100 units, and 1 for each 32 bytes read.

## The event of a plugin

A module that lists anything in `listens` exports `whispercms_event`, which is called with the number 7. `read` then gives:

```json
{"event":"acme/shop:product.viewed","data":{"price":12.5,"product":"A-17"}}
```

`data` has the values that the subscriber's manifest names, in the order of their names; one that is missing is left out. Nothing is ever cut, and nothing else of the request is told. The calls allowed are those of the phase of the host event during which it was emitted, but not `emit`.

## Order and budget

Events are sent when all handlers of the current host event have ended, before the next one; in the order of the handlers that emitted them, and then of emission; each to its subscribers in the site's order of plugins.

The calls that one handler's events cause share equally what it left of its own work and processor time. If each would get less than 100,000 units or 0.1 ms of processor time, none is made. A subscriber that uses up its part ends without effect, which is no failure.

An event emitted while handling an event of a request reaches only plugins that are granted `observe-requests`.
