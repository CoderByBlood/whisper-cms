# Data Model: Extension Sandbox Host

Types are in `domain::extension` unless it says otherwise. All are pure values.

## `Capability`

| Variant | Name | Import module | Allows |
|---------|------|---------------|--------|
| `Log` | `log` | `whispercms:log` | Write lines to the site's log |

## `Manifest` (changed)

| Field | Setting | Required | Rule |
|-------|---------|----------|------|
| `capabilities: Requests` | `capabilities.<name>.need` | no; `need` yes | `<name>` is a `Capability`; `need` is `required` or `optional` |

Still reserved: `events`, `routes`, `configuration`, `agents`.

## `Grants` (`domain::policy`)

| Field | Rule |
|-------|------|
| extension: `ExtensionId` | Unique in all files of the policy; not `"*"` |
| capabilities | At least one; each known, none twice |

## `Access`: what an extension gets

`Access::decide(&Requests, granted) -> Result<Access, Missing>`

| Field | Meaning |
|-------|---------|
| `granted` | Requested and granted |
| `denied` | Optional and not granted |

`Missing` names every *required* capability that is not granted. Grants that are not requested are in neither.

## `ModuleShape` and `HostInterface`

`ModuleShape` is what `ModuleReader` finds: `imports` (module, name, kind, type), `exports` whose names begin with `whispercms_` or are `memory` (name, kind, type). At most 1,000 imports.

`HostInterface::CURRENT` is `0.2.0`. `HostInterface::misuses(&ModuleShape, &Requests) -> BTreeSet<Misuse>`:

| `Misuse` | When |
|----------|------|
| `UnknownImport` | The host has no such function; the report suggests a close name |
| `WrongType` | It has, with other types |
| `NotRequested` | It belongs to a capability that the manifest does not request |
| `UnknownEntryPoint` | An export begins with `whispercms_` and is none that the host calls; the report suggests a close name |
| `NoMemory` | It imports a function that reads its memory, and does not export one as `memory` |

## `InvocationLimits` (research R3 to R5, R9)

The values of `InvocationLimits::STANDARD`, which every server has; tests of the adapter give others.

| Limit | Value |
|-------|-------|
| `WORK` | 20,000,000 units |
| `TIME` | 100 ms of processor time |
| `CLOCK` | 1 s by the clock (since AD-158) |
| `PORTION` | 1,000,000 units |
| `MEMORY` | 16 MiB |
| `TABLE_ENTRIES` | 50,000, in at most 10 tables |
| `DEPTH` | 1,000 calls |
| `STACK` | 1 MiB |
| `AT_ONCE` | 16 invocations |
| `LINE` | 1,000 bytes |
| `LINES` | 20 for an invocation |
| `LINES_A_MINUTE` | 100 for an extension |

## `Ending`: how an invocation ended

| Variant | A failure? |
|---------|-----------|
| `Completed` | no |
| `Fault(reason)`: trap, bad address, bad text, too deep | yes |
| `OutOfWork` | yes |
| `OutOfTime` | yes |
| `Busy` | no |

## `Health`: quarantine

| State | Holds |
|-------|-------|
| `Working` | The moments of the failures in the last minute, at most 4 |
| `Resting` | Until when, and how long the wait is |
| `OnTrial` | Since when, and how long the wait was |

| From | What happens | To |
|------|--------------|----|
| `Working` | `admit` | the same; admitted |
| `Working` | a failure, fewer than 4 in the minute before | `Working`, with it |
| `Working` | a failure, 4 in the minute before | `Resting`, 1 minute; *quarantine began* |
| `Resting`, not over | `admit` | the same; refused |
| `Resting`, over | `admit` | `OnTrial`; admitted as the trial |
| `OnTrial` for less than 1 s | `admit` | the same; refused |
| `OnTrial` for 1 s or more | `admit` | `OnTrial` from now; admitted as the trial |
| `OnTrial` | the trial completes | `Working`, no failures; *quarantine ended* |
| `OnTrial` | the trial fails | `Resting`, twice the wait, at most 1 hour |
| `OnTrial` | the trial is `Busy` | `Resting`, over at once, the same wait |
| `Resting`, `OnTrial` | one that is not the present trial ends | the same |

Laws, as property tests: never admitted while resting; at most one trial at a time; the wait is 1 minute times a power of two, at most 1 hour; 10 invocations at most in an hour after the first failure if all fail one after another.

## `Voice`: lines in a minute

The lines written since the present minute began, at most 100 (`Voice::LINES`); whether the log says already that lines are left out; and when it last said that the extension is slow. `allow(now, wanted, left_out) -> (Voice, Allowance { lines, say_left_out })`, `slow(now) -> (Voice, bool)`.

## Reasons (`ProblemCode`, new)

| Code | Where |
|------|-------|
| `unknown-capability`, `wrong-type`, `missing-setting`, `invalid-value` (the last three exist) | Manifest, policy |
| `unknown-import`, `wrong-import-type`, `capability-not-requested`, `unknown-entry-point`, `no-memory` | Module |
| `start-section`, `memory-too-large` | Module |
| `capability-not-granted` | On load, and in `whisper validate` |
| `failed-start` | On load: the trial failed, with its ending |

Notices of `whisper validate`, which do not change its exit status: `needless-grant`, `grant-without-extension`, `optional-not-granted`.
