# Contract: Host Interface 0.3.5

Adds to 0.3.4. Nothing of 0.3.4 changes. Plugins only.

A plugin with services exports `whispercms_outcome: (i32, i32) -> ()`. It is called once for each background call that ended, with the number of the service, from 0 in the order of the names in the manifest, and the length of the outcome's JSON.

| Module | Function | Type | Capability |
|--------|----------|------|------------|
| `whispercms:services` | `call` | `(i32, i32, i32, i32) -> (i32)` | `call-services` |
| `whispercms:services` | `outcome` | `(i32, i32) -> (i32)` | `call-services` |
| `whispercms:services` | `content` | `(i32, i32) -> (i32)` | `call-services` |
| `whispercms:services-wait` | `wait` | `(i32, i32, i32, i32) -> (i32)` | `wait-for-services` |

`call` and `wait` take a head and a message: `(head, head length, message, message length)`.

```json
{"service":"api.mail.example","method":"POST","path":"/v1/send?draft=0","headers":[["Content-Type","application/json"]],"note":"order 17","repeat":true,"seconds":10}
```

`service`, `method`, and `path` are needed. `outcome` and `content` copy as `endpoint.request` does. They have the outcome that is handled, or that of the last `wait` that returned 0; before one, their length is 0.

```json
{"service":"api.mail.example","note":"order 17","status":202,"headers":[["content-type","application/json"]],"content":27}
{"service":"api.mail.example","note":"order 17","failure":"timed-out"}
```

## Results

| Result | Meaning |
|--------|---------|
| 0 | `call`: taken. `wait`: ended, and `outcome` tells how |
| -1 | not in this phase |
| -2 | the capability is not granted |
| -3 | it is no call by [the rules](services.md#a-call) |
| -4 | the service is not declared, not granted, or not granted for waiting |
| -5 | there is no room: too many wait, are under way, or were handed over by this handler |
| -6 | too many calls in this minute |
| -7 | the chain would be longer than 5 |
| -8 | the time for waiting is used up |

Bytes outside the memory are a fault. **Work**: 100 units, and 1 for each 32 bytes copied. Waiting is no work and does not count as the handler's time.

## Phases

| Phase | `call` | `wait` |
|-------|--------|--------|
| *propose*, *finalize*, *system* | yes, but -1 while `response.answering` is handled | -1 |
| *endpoint*, its handler | yes | yes |
| *outcome* | yes | -1 |
| handlers of plugin events, in each of these | yes | -1 |
| *start*, *observe*, *answer*, *apply* | -1 | -1 |

In *outcome* a plugin may also write to the log and emit events. If the first call of the chain was made during a request, only subscribers with `observe-requests` are told.
