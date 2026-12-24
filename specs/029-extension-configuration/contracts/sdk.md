# Contract: The SDKs

## Rust (`whispercms`)

```rust
whispercms::setting! {
    /// The currency of all prices.
    pub Currency = "currency": choice { values: ["EUR", "USD"], required: true }
}
whispercms::setting! {
    /// How many days a customer has to pay.
    pub Days = "days": integer { min: 1, max: 90, default: 14 }
}
whispercms::setting! {
    /// What sending costs.
    pub struct Rate = "rates": group { max_count: 50 } {
        /// Two letters, such as `AT`.
        pub country: text { max_length: 2, required: true },
        pub price: decimal { min: 0, default: 4.5 },
    }
}

fn on_start(host: &impl Host) {
    if let Ok(days) = host.setting(&Days) {
        let _ = host.info(&format!("{days} days to pay"));
    }
}

whispercms::plugin! { start: on_start, settings: [Currency, Days, Rate] }
```

- The options are those of the manifest. The comment is the description; `label` is an option.
- `host.setting(&S)` gives `Result<S::Value, SettingError>`, which is `Denied` or `Unreadable`. `S::Value` is `String`, `i64`, `f64`, `bool`, `Vec` of these, or `Vec` of the struct of a group. It is an `Option` unless the setting is `required` or has a `default`; so are the fields of a group.
- A setting that `plugin!` or `theme!` does not list, a type that does not exist, a group in a group, and `required: true` with `default` do not compile; each has a `compile_fail` doctest. The build refuses every other mistake.
- Handlers of themes read them in the same way, from `Site`. `Host` and `Site` get the method that reads with a default that denies, so implementations made before still compile.
- `Recorder` takes values in a native test: `with_setting(&Days, 30)`. Those that are not given have their default, and it can be told to deny.

## AssemblyScript (`@whispercms/sdk`)

```json
"whispercms": {
  "settings": {
    "currency": { "type": "choice", "values": ["EUR", "USD"], "required": true, "description": "The currency of all prices." },
    "days": { "type": "integer", "min": 1, "max": 90, "default": 14 },
    "rates": { "type": "group", "as": "Rate", "fields": { "country": { "type": "text", "required": true } } }
  }
}
```

```ts
import { Settings } from "./settings";

export function start(): void {
  const settings = Settings.read();          // `null` when `read-settings` is not granted
  if (settings) log.info(settings.days.toString());
}
```

The build writes `assembly/settings.ts`, whose first line says that it is generated; it refuses one that it did not write. Names become `camelCase`, and two that become the same are refused. Each value is read when it is used. One that may be missing is `null` for text and lists, and has `has…` beside it otherwise.

## Build

The declarations are written into the manifest in their order, with `read-settings` as `required`, unless `optional` names it. `host_interface` is then `^0.3.6`. A date is declared as text in UTC, such as `"2026-12-24T08:00:00Z"`. The same declarations in both languages give the same manifest.

The names and lists of both are compared by `source-rules`.
