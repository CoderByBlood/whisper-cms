# Data Model: Plugin Events

Everything is read once at the start, or is of one dispatch. Nothing is stored.

## `domain::plugin_event` (new)

| Type | Fields | Rules |
|------|--------|-------|
| `LocalEventName` | text | 1 to 100 bytes; parts joined by `.`, each of lower-case letters, digits, and `-`, beginning with a letter and not ending with `-` |
| `PluginEventName` | `ExtensionId`, `LocalEventName` | written `publisher/plugin:name` |
| `ValueName` | text | 1 to 50 bytes; lower-case letters, digits, and `_`, beginning with a letter |
| `ValueType` | `ValueKind` (`Text`, `Integer`, `Number`, `Boolean`), list or not | written as in research R3 |
| `ValueUse` | `ValueType`, may be missing | `?` at the end |
| `EventShape` | `BTreeMap<ValueName, ValueUse>` | at most 50 values; may be empty |
| `Declaration` | `EventShape`, description | description as that of a manifest, at most 500 characters |
| `PluginSubscription` | `EventShape`, `Need` | `Required` unless it says `optional` |
| `Mismatch` | `NoEmitter`, `NoEvent`, `NoValue`, `OtherType`, `MayBeMissing` | why a subscription does not fit; the last three name the value |
| `Emission` | `LocalEventName`, checked values | made only by `Emission::parse(json, declared)`; no unknown, missing, or repeated value; an integer has 64 bits; a number is finite; 16 KB in all, 4 KB each value |
| `PluginEvent` | `PluginEventName`, data | made only by `Emission::for_subscriber(emitter, shape)`; canonical JSON |
| `EmitRefusal` | see [the contract](contracts/host-interface.md#results) | each has a number and a name |
| `EmitLimits` | constants | 16 events for each handler, 50 declared, 50 subscribed, 16 KB, 4 KB; least part 100,000 units and 0.1 ms |

`EventShape::fits(&self, declared: &EventShape) -> Result<(), Vec<Mismatch>>` is the rule of research R4.

## Changed types of `domain`

| Type | Change |
|------|--------|
| `Capability` | `EmitEvents`, `emit-events`; plugins only |
| `HostCall`, `Phase` | `EventsEmit`; allowed in *propose*, *finalize*, and *system*, but not while handling a plugin event |
| `Manifest` | `emits: BTreeMap<LocalEventName, Declaration>`, `listens: BTreeMap<PluginEventName, PluginSubscription>`; plugins only; `emits` needs the request of `emit-events`, and `emit-events` needs `emits`; no own event in `listens` |
| `Subscriptions` | for each plugin event its subscribers in the site's order, with the shape of each and whether it is granted `observe-requests`; in `text()`, so in the fingerprint, only when there are any |
| `RequestBudget` | `parts(left, calls) -> Option<(work, time)>`: nothing below the least part |
| `Health` | an ending may be told as *not counted* |
| `project::Settings`, `compose` | the declarations of the module or the project; `optional` may name plugin events |
| `trial::{Sent, Expectation, StepResult}` | [test files](contracts/test-file.md) |

## `application::extensions`

| Type | Purpose |
|------|---------|
| `matching::settle` | which loaded plugins stay, and the `Mismatch` of each required or optional subscription (R4); the same for a server, `validate`, and `install` |
| `Call` | `event` is a host event or a plugin event with the host event during which it was emitted; `allows(HostCall)` |
| `Surroundings::emit` | checks and keeps an emission; refuses by default |
| `emitting` | parts, order, and who receives, with no I/O; the bus runs what it gives |

## From emission to handler

1. **Emitted**: checked at once. Refused: the handler learns why, and it is counted. Taken: kept.
2. **Handler ends**: with a failure, all it emitted is gone.
3. **All handlers of the host event have ended**: for each emitting handler in order, its events and their subscribers give the number of calls and the part of each. Too small a part: `too-little`, and none is called.
4. **Each event, each subscriber in order**: called with its part. Its outcome is `completed`, `failed`, `used-up`, `quarantined`, or `busy`; its proposals count only when completed.
5. **The next host event**.
