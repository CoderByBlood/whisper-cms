# Contract: Host Interface 0.3.4

Adds to 0.3.3. Nothing of 0.3.3 changes. Plugins only.

A plugin with endpoints exports `whispercms_endpoint: (i32, i32) -> ()`. It is called with the number of the endpoint, from 0 in the order of the names in the manifest, and the length of the request's JSON.

| Module | Function | Type | Capability |
|--------|----------|------|------------|
| `whispercms:endpoint` | `request` | `(i32, i32) -> (i32)` | `serve-endpoints` |
| `whispercms:endpoint` | `message` | `(i32, i32) -> (i32)` | `serve-endpoints` |
| `whispercms:endpoint` | `answer` | `(i32, i32, i32, i32) -> (i32)` | `serve-endpoints` |

`request` and `message` copy to an address if the capacity there is enough for all, and return the length either way, as `events.read` does.

```json
{"endpoint":"order-paid","headers":{"webhook-id":"m_1"},"message":10240,"method":"POST","moment":"2026-12-23T10:00:00Z","path":"/_whisper/plugins/acme/shop/orders/17/paid","query":{"q":["a b"]},"segments":{"number":"17"}}
```

`method` is `GET` for a `HEAD` too. `query` is decoded as a form is, and bytes that are no text become `�`. `headers` has those that the endpoint declares and the caller sent; several of one name are joined by `, `. `message` is the number of bytes. Nothing is ever cut.

`answer(head, head length, content, content length)` gives the answer. The last one counts.

```json
{"status":200,"type":"application/json","headers":[["Cache-Control","public, max-age=60"]]}
{"status":202}
{"redirect":"/thanks/","status":303}
```

| Result | Meaning |
|--------|---------|
| 0 | taken; it is checked when the handler ends |
| -1 | not in this phase |
| -2 | the capability is not granted |

No answer, or one that [the HTTP contract](http.md) does not permit, is a failure of the plugin. Bytes outside the memory are a fault. **Work**: 100 units, and 1 for each 32 bytes copied.

## Phase

While it answers, a plugin may call `log.write`, these three, and `plugin-events.emit`; since later features also the functions of `whispercms:services` and `whispercms:services-wait` (28), `settings.read` (29), and `content.find` and `content.read` (38). Everything else, proposals included, returns -1. What it emits is sent when it has ended without a failure and with a good answer, before `response.answering`, to subscribers that are granted `observe-requests`. A subscriber then may only read its event and write to the log, and since later features call services without waiting (28), read its settings (29), and look for published content (38).

## Events of a request to an endpoint

`request.received`, `response.answering`, and `response.sent`, as for a file, with `POST` as a possible method and never a query. `content.resolved` is not sent. A request that is refused before the plugin could run ([http.md](http.md)) has no events, except when the plugin is in quarantine, which is known only then. Proposals have the decision *no page*.
