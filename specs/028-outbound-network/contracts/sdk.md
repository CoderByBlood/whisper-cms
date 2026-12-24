# Contract: The SDKs

## Rust (`whispercms`)

```rust
whispercms::service! {
    /// Sends the confirmation of an order.
    pub Mail = "api.mail.example" { bearer: "mail" }
}
whispercms::service! {
    /// Says whether an order was paid.
    pub Payments = "pay.example:8443" { header: ("X-Api-Key", "payments"), wait: true }
}

fn order_paid(request: &EndpointRequest, host: &impl Host) -> Answer {
    match host.wait(&Payments, ServiceRequest::get("/orders/17")) {
        Ok(answer) if answer.status() == 200 => {
            let _ = host.call(&Mail, ServiceRequest::post("/v1/send").json("{}").note("17"));
            Answer::text("paid")
        }
        _ => Answer::status(502),
    }
}

fn answered(outcome: &Outcome, host: &impl Host) {
    if let Err(failure) = outcome.result() {
        host.warning(&format!("order {}: {failure}", outcome.note()));
    }
}

whispercms::plugin! { endpoints: [OrderPaid => order_paid], services: [Mail, Payments] => answered }
```

- `ServiceRequest::{get, head, post, put, patch, delete}(path)`, then `header`, `json`, `text`, `form`, `bytes`, `note`, `repeat`, `seconds`.
- `call` gives `Result<(), CallRefusal>`; `wait` gives `Result<ServiceAnswer, WaitError>`, which is a `CallRefusal` or a `CallFailure`. All are enums of the documented lists.
- `Outcome` has `is_from(&Mail)`, `note()`, and `result() -> Result<&ServiceAnswer, CallFailure>`; `ServiceAnswer` has `status()`, `header(name)`, `content()`, `text()`.
- `wait` with a service without `wait: true`, a bad host or key, and services without a handler do not compile; each has a `compile_fail` doctest.
- `Recorder` answers calls in a native test: `with_answer(&Mail, …)`, `calls()`.

## AssemblyScript (`@whispercms/sdk`)

```json
"whispercms": { "services": { "api.mail.example": { "description": "…", "key": { "bearer": "mail" } } } }
```

```ts
import { Outcome, ServiceRequest, call, wait } from "@whispercms/sdk/service";

export function onOutcome(outcome: Outcome): void { /* … */ }
```

The names and lists are those of Rust, which `source-rules` compares.

## Build

`call-services` is requested as `required` when there are services, and `wait-for-services` when one has `wait`, unless `optional` names them. `host_interface` is then `^0.3.5`.
