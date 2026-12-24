# Contract: Test Files

Adds to those of features 24 to 28 and 81; `format` stays 1.

```toml
[settings]                         # for every test
currency = "EUR"

[[test]]
name = "a short time to pay"
settings = { days = 1 }            # for this test, setting by setting before those above

[[test.step]]
event = "system.started"
expect = { lines = [{ level = "info", text = "1 days to pay" }] }

[[test]]
name = "a year is too long"
settings = { days = 365, rates = [{ country = "AUT" }] }
refused_settings = ["days", "rates[1].country"]
```

- Values are checked as on a server, against the manifest of the package. What is not given has its default. Dates are in UTC, as in settings files.
- `moment` and `signed_at` are in UTC too, such as `2026-12-21T09:00:00Z`. Another offset, which was accepted before, is refused, and the message says to write UTC.
- A setting that is refused, or needs a value and has none, fails the test with the problem that `whisper validate` would show, unless `refused_settings` has it. One in that list that is not refused fails it too.
- A test with `refused_settings` has no steps, because a server would not load the extension.
- With `read-settings` not granted in the test, reading is denied, as on a server.
- Tests of themes give handlers and templates the settings in the same way. `whisper theme render` takes `settings` from its context file, as every other value.
- The report has `refused_settings` with their messages, and never the values.
