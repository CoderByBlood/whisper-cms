# Contract: The SDKs

## Rust (`whispercms`)

```rust
whispercms::event! {
    /// A visitor looks at a product.
    pub struct ProductViewed = "product.viewed" {
        pub product: String,
        pub price: f64,
        pub tags: Vec<String>,
        pub note: Option<String>,
    }
}

fn on_content(content: &ContentResolved, host: &impl Host) {
    let _ = host.emit(&ProductViewed { product: content.address.clone(), price: 12.5, tags: vec![], note: None });
}

whispercms::plugin! { content_resolved: on_content, emits: [ProductViewed] }
```

A subscriber gives the full name, and only the fields that it uses:

```rust
whispercms::event! {
    pub struct ProductViewed = "acme/shop:product.viewed" { pub product: String }
}

fn on_viewed(viewed: &ProductViewed, host: &impl Host) { let _ = host.info(&viewed.product); }

whispercms::plugin! { events: [ProductViewed => on_viewed] }
```

- Fields are `String`, `i64`, `f64`, `bool`, `Vec` of these, and `Option` of any of them. Another type does not compile, nor does a bad name, emitting an event of another plugin, or a handler for another type; each has a `compile_fail` doctest.
- `emit` gives `Result<(), EmitError>`: `Refused(EmitRefusal)`, `Denied`, or `OutOfPhase`; `EmitRefusal` has one variant for numbers that a later version adds. `Host` gets `write_event` with a default that denies, so implementations made before still compile.
- `Recorder` keeps what was emitted (`emitted::<ProductViewed>()`), refuses as the host does, and can be told to deny.
- `ProductViewed::NAME`; and as for host events, a value can be read from JSON in tests.

## AssemblyScript (`@whispercms/sdk`)

```json
"whispercms": {
  "emits": { "product.viewed": { "description": "…", "values": { "product": "text", "price": "number" } } },
  "listens": { "acme/shop:product.viewed": { "values": { "product": "text" }, "as": "ShopProductViewed" } }
}
```

The build writes the classes into `assembly/events.ts`, whose first line says that it is generated:

```ts
import { ProductViewed, ShopProductViewed } from "./events";

export function contentResolved(content: ContentResolved): void {
  const viewed = new ProductViewed(content.address, 12.5);
  viewed.emit();                       // an `Emitted`: Taken, Denied, OutOfPhase, TooMany, …
}
export function shopProductViewed(event: ShopProductViewed): void { log.info(event.product); }
```

`text` is `string`, `integer` is `i64`, `number` is `f64`, `boolean` is `bool`, and a list is an `Array`. Values that may be missing are fields after the constructor's: `null` for text and lists, and `has…` beside the others. A class without a handler, a handler without a class, two classes of one name, and a file `assembly/events.ts` that the build did not write are refused by the build with what to do.

## Build

`emit-events` is requested when anything is emitted; `observe-requests` as before, and also when the plugin listens, as `optional` when it handles no event of a request itself. `host_interface` is `^0.3.3` for a plugin that emits or listens. `optional` may name a subscription; one that does not exist is refused.
