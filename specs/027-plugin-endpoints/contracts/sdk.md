# Contract: The SDKs

## Rust (`whispercms`)

```rust
whispercms::endpoint! {
    /// The payment provider says that an order was paid.
    pub OrderPaid = POST "order-paid" at "orders/{number}/paid" {
        headers: ["webhook-id"],
        largest_message: 16_384,
        signature: Stripe("signing"),
    }
}

fn order_paid(request: &EndpointRequest, host: &impl Host) -> Answer {
    let Some(number) = request.segment("number") else { return Answer::status(400) };
    let _ = host.emit(&Paid { order: number.to_owned() });
    Answer::json(&format!("{{\"order\":\"{number}\"}}"))
}

whispercms::plugin! { endpoints: [OrderPaid => order_paid], emits: [Paid] }
```

- `EndpointRequest` has `path`, `moment`, `segment(name)`, `query(name)`, `queries(name)`, `header(name)`, and `message()`, the bytes; `text()` when they are UTF-8.
- `Answer::json`, `text`, `calendar`, `svg`, `content(ContentType, bytes)`, `status(u16)`, `redirect(path)`; `with_status`, `cache_for(seconds)`, `with_header(EndpointHeader, value)`. `ContentType` and `EndpointHeader` are enums of the documented lists.
- `token: ("X-Gitlab-Token", "gitlab")` in the place of `signature`. A `GET` with a signature or a largest message, a bad name or path, and an endpoint without a handler do not compile; each has a `compile_fail` doctest.
- `Recorder` runs a handler in a native test: `EndpointRequest::new().with_segment(…).with_message(…)`, and `Answer` is checked by the rules of the host.

## AssemblyScript (`@whispercms/sdk`)

```json
"whispercms": {
  "endpoints": {
    "order-paid": { "method": "POST", "path": "orders/{number}/paid", "description": "…",
                    "headers": ["webhook-id"], "proof": { "signature": "stripe", "secret": "signing" } }
  }
}
```

```ts
import { Answer, EndpointRequest } from "@whispercms/sdk/endpoint";

export function orderPaid(request: EndpointRequest): Answer {
  const number = request.segment("number");
  return number === null ? Answer.status(400) : Answer.json(`{"order":"${number}"}`);
}
```

`@whispercms/sdk` has another `Answer`, that of themes, so what endpoints use has a path of its own. `message` is a `Uint8Array`. The names and the lists are those of Rust, which `source-rules` compares. An endpoint without a function, and a name that a handler of an event has too, are refused by the build with what to do.

## Build

`serve-endpoints` is requested as `required` when there are endpoints, unless `optional` names it. `host_interface` is then `^0.3.4`.
