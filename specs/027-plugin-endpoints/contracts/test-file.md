# Contract: Test Files

Adds to those of features 24, 26, and 81; `format` stays 1.

```toml
[[test]]
name = "an order is paid"
moment = 2026-12-23T10:00:00Z
secrets = { signing = "whsec_made_for_this_test" }

[[test.step]]
call = "/orders/17/paid?source=shop"     # below the plugin's own address
method = "POST"                          # `GET` unless given
headers = { Content-Type = "application/json" }
message = '{"paid":true}'                # or `message_file`, below the folder of the file
sign = "signing"                         # adds a right proof, by the form of the endpoint
expect = { status = 200, type = "application/json", content = '{"order":"17"}', emitted = [{ event = "order.paid", values = { order = "17" } }] }
```

- A step is judged as a server does: address, method, size, proof, grant, and answer. What a server refuses gives its status, and `expect.outcome` is the outcome of telemetry, such as `unproven` or `too-large`; without the grant it is 404. 404 and 405 are the outcome `not-called`. Why a proof, a secret, or an answer was refused, which no caller learns, is in the report as `fault`.
- `HEAD` gets no content. A header in `headers` takes the place of the same one of a right proof.
- The report has `call`, the address, and `reply` with `status`, `type`, `headers`, `redirect`, `content` when it is text, and `bytes`.
- `expect` also takes `headers`, `redirect`, `content_file`, `lines`, and `not_emitted`. What is left out is not compared.
- A wrong proof is written by hand in `headers`; `signed_at` gives `sign` another moment than the test's.
- `secrets` names those that the plugin declares; another name is a mistake of the file. Values are never shown in a report. Without one that an endpoint needs, the answer is 503.
- `moment` is needed in every test that calls. No place, no waiting, and no limit of time for messages: they are the server's.
