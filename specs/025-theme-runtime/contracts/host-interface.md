# Contract: Host Interface 0.3.1

Adds to 0.3.0 (`docs/guide/extensions.md`). Nothing of 0.3.0 changes.

## What WhisperCMS calls

| Export | Type | When |
|--------|------|------|
| `whispercms_route` | `(i32, i32) -> ()` | for each request that one of the theme's routes answers: the route's number from 0, and the length of the request's data. A theme must export it, a plugin must not |

## What a theme can call

The functions of `whispercms:theme` only in `whispercms_route`. Those of `whispercms:content` too, as of this feature; since feature 38
(AD-157) also plugins may call them, and also in other phases:
[the guide](../../../docs/guide/extensions.md#phases) says where.

| Module | Function | Type | Capability |
|--------|----------|------|------------|
| `whispercms:theme` | `request` | `(i32, i32) -> (i32)` | — |
| `whispercms:theme` | `found` | `(i32, i32) -> (i32)` | — |
| `whispercms:theme` | `asset` | `(i32, i32, i32, i32) -> (i32)` | — |
| `whispercms:theme` | `answer` | `(i32, i32) -> (i32)` | — |
| `whispercms:content` | `find` | `(i32, i32) -> (i32)` | `read-content` |
| `whispercms:content` | `read` | `(i32, i32) -> (i32)` | `read-content` |

- `request(address, capacity)` and `found(address, capacity)` copy their JSON if `capacity` is enough, and return its length either way.
- `asset(name, length, address, capacity)` does so with the versioned address of the asset `name`, a path below `assets/`; `-3` if there is none.
- `find(address, length)` asks a lookup, and returns the length of its JSON, which `read(address, capacity)` then copies. Its values are `lookup.1` for the first `find`, and so on. `-3` when the call has asked 20 already, or its bodies are more than 8 MiB. Since feature 30, `-4` when the site has no search, and `-5` when no place for a search is free.
- `answer(address, length)` takes the answer, and returns 0. The last one given counts. It is checked after the module has ended.

`-1`: not allowed in this phase. `-2`: the capability is not granted. Bytes outside the memory, text that is not UTF-8, and a lookup that is not written as below are a fault.

Each costs 100 units and 1 more for each 32 bytes that it copies; `find` 10,000 more.

## A lookup

```json
{"item":"/about/","body":true}
{"items":"post","term":"categories:guides/rust","author":"ana","date":"2026-12","fields":[["price","<=",20]],"order":["price","ascending"],"page":2,"per_page":10,"bodies":false}
```

`items` is `post`, `page`, or a declared type; everything else is optional. `term`, `author`, `date`, and `fields` may be combined only as the content index can answer: `term` or `author` or `date` or `fields`, one of them. Later features added lookups and keys, such as `words` (30) and `shown` (38); the guide has them all, under
[Published content](../../../docs/guide/extensions.md#published-content).
The answer is an item or null, or a listing as `found` has it.

## An answer

```json
{"template":"post","context":{"post":{"$value":"found.item"},"related":{"$value":"lookup.1.items"}},"status":200,"headers":[["cache-control","max-age=300"]]}
{"redirect":"/projects/","permanent":false}
```

Without a `status`, it is 404 for *not found* and 200 otherwise. The template gets the context's fields and the field `site`, unless the context has one.
