# Contract: The Test File

A UTF-8 TOML file, usually `tests/<name>.toml` in a plugin project. `whisper extension test` runs it against the project's built
package. The same format serves every language. The keys and values here are as of this feature; later features added some, and
[the guide](../../../docs/guide/extensions.md#test) has all of them.

```toml
format = 1

[[test]]
name = "logs the path"
grants = ["log", "observe-requests"]

[[test.step]]
send = "request.received"
method = "GET"
path = "/hello"
headers = { user-agent = "test" }
expect.outcome = "completed"
expect.lines = [{ level = "info", text = "/hello" }]

[[test]]
name = "is told when it may not log"
grants = ["observe-requests"]

[[test.step]]
send = "request.received"
path = "/hello"
expect.denied = { log = 1 }
```

## Keys

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `format` | integer | required | `1` |
| `[[test]] name` | string | required | unique in the file |
| `grants` | array of capability names | everything the manifest requests | what the site grants. A name the manifest does not request is an error |
| `[test.start]` | table of expectation keys | none | expectations for the start invocation, only when the module exports `whispercms_start` |
| `[[test.step]] send` | event name | required | `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, `system.stopping` |
| `method`, `path`, `query`, `headers` | string, string, string, table of strings | `"GET"`, `"/"`, absent, `{}` | inputs of `request.received`. `headers` may name any header; the host passes only its own list, as a server does |
| `kind`, `address` | string, string | `"post"`, `"/"` | inputs of `content.resolved`; `kind` must be a content kind name |
| `status`, `headers` | integer, table of strings | `200`, `{}` | inputs of `response.answering` |
| `status`, `bytes`, `complete`, `milliseconds` | integer, integer, boolean, integer | `200`, `0`, `true`, `0` | inputs of `response.sent` |
| `commit` | string | 40 zeroes | inputs of system events; a full commit id |
| `expect.outcome` | string | not compared | `completed`, `fault`, `out-of-work`, `out-of-time`, `over-budget`, `busy`, `not-loaded`, `not-subscribed`, `quarantined`. Later features added `bad-answer`, `used-up`, `not-called`, `no-secret`, `too-large`, `unproven`, and, since feature 38 (AD-158), `overdue` |
| `expect.fault` | string | not compared | text that a fault's reason contains |
| `expect.lines` | array of `{ level, text }` | not compared | every line, in order; `level` is `debug`, `info`, `warning`, or `error` |
| `expect.lines-left-out` | integer | not compared | lines over the limit |
| `expect.denied` | table of capability → integer | not compared | denials. Those not named must be 0 |
| `expect.out-of-phase` | table of call → integer | not compared | `log.write`, `events.read`. Those not named must be 0 |

**What is refused before anything runs** (exit status 65):

- a key that the format does not have, or that is not valid for the step's event;
- a value of the wrong type;
- `format` other than 1;
- two tests with the same name.

Each refusal names the file, the line, the column, and the problem.

## Results

### Human output

```text
tests/hello.toml
  ok    logs the path
  FAIL  is told when it may not log
        step 1 (request.received) denied.log: expected 1, found 0
2 tests, 1 failed
```

### JSON output (`--format json`)

`docs/schemas/extension-test.schema.json`:

```json
{
  "format": 1,
  "outcome": "failed",
  "passed": false,
  "files": [{
    "file": "tests/hello.toml",
    "tests": [{
      "name": "is told when it may not log",
      "passed": false,
      "steps": [{
        "step": 1, "send": "request.received",
        "outcome": "completed", "fault": null, "work": 41230,
        "lines": [], "lines_left_out": 0,
        "denied": {}, "out_of_phase": {},
        "differences": [{ "field": "denied.log", "expected": "1", "found": "0" }]
      }]
    }]
  }]
}
```

`start` results use `"step": 0, "send": "start"`.
