# Contract: Test Files

Adds to those of features 24, 26, 27, and 81; `format` stays 1.

```toml
[[test]]
name = "a paid order is confirmed"
moment = 2026-12-24T10:00:00Z
secrets = { mail = "made-for-this-test", payments = "made-for-this-test" }

[[test.step]]
call = "/orders/17/paid"
services = [
  { host = "pay.example:8443", method = "GET", path = "/orders/17", status = 200, content = '{"paid":true}' },
  { host = "api.mail.example", method = "POST", path = "/v1/send", message = "{}", fails = "timed-out" },
]
expect = { status = 200, content = "paid", lines = [{ level = "warning", text = "order 17: timed-out" }] }
```

- Each entry answers one call, in order for each host. `host`, and `status` or `fails`, are needed. `method`, `path`, `headers`, `message`, and `note` are compared when they are given; `type`, `answer_headers`, and `content` or `content_file` make the answer.
- A call without an entry fails the test and is shown, and the plugin is told `no-connection`; an entry without a call fails it too. A call that ends as `no-key` uses up its entry.
- Calls are checked as on a server: rules, grant, phase, chain, and key. With `call-services` granted, all services that the plugin declares are, each as far as it needs. A key has at least 8 characters. `expect.refused_calls` has the names of refusals. Without its secret a call ends as `no-key`; an answer that has the secret in it as `gave-key`.
- A background call is made after the step's handlers; the outcome's handler then runs, and its lines and events belong to the step.
- Nothing is repeated, and nothing carries over from one handler to the next: only what one handler does by itself can meet the limits for room and for pauses. Nothing uses the network.
- The report has `calls`, each with host, method, path, whether it was waited for, and its outcome.
