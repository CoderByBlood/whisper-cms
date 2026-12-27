# Contract: Test Files

Adds to those of features 24 and 26; `format` stays 1.

**A subscriber** gets another plugin's event, without that plugin:

```toml
[[test.step]]
send = "acme/shop:product.viewed"
values = { product = "A-17" }
during = "content.resolved"            # the default when requests are observed, else `system.started`
expect = { lines = ["info: A-17"] }
```

`values` must fit the subscriber's own declaration, and one that is not in it is a mistake of the file, reported at its place. `during` names a host event of a request or of the system, not of the sitemap, and decides the calls allowed. When it is one of a request and `observe-requests` is not granted, the outcome is `not-subscribed`, as for a host event. The part of the budget is what an emitter that did nothing would leave to one subscriber.

**An emitter**: `expect.emitted` lists all that were taken, in order; `expect.not_emitted` counts refusals by name.

```toml
expect = { emitted = [{ event = "product.viewed", values = { product = "A-17", price = 12.5 } }], not_emitted = { values = 1 } }
```

What is emitted in a test is not sent to anyone. The same expectations are in `whispercms-test`, where a value that does not fit is `Error::NoEvent`.
