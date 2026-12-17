# Contract: `whisper` Command Line

Tested by process tests in `crates/whisper/tests/`, which run the built binary.

## Global options

Accepted before or after the subcommand. Each option overrides its environment variable.

| Option | Variable | Values | Default |
| ------ | -------- | ------ | ------- |
| `--log <FILTER>` | `WHISPER_LOG` | research R6 grammar | `warn` |
| `--log-format <FORMAT>` | `WHISPER_LOG_FORMAT` | `human`, `json` | `human` |
| `--otlp-endpoint <URL>` | `WHISPER_OTLP_ENDPOINT` | `http://…` (data-model.md) | none: no export |
| `--otlp-spans` | `WHISPER_OTLP_SPANS` | flag; variable `true`/`false` | off |
| `--otlp-allow-insecure-remote` | `WHISPER_OTLP_ALLOW_INSECURE_REMOTE` | flag; variable `true`/`false` | off |

An invalid value for any of them is a usage error: exit 2, standard error names the option or
variable, the value, and the accepted values.

## Hidden command `self-test`

`whisper self-test [--fail <KIND>]`, not listed in `--help`, for testing diagnostics and export.

- Opens span `whisper.self_test` with field `check = "telemetry"`, and inside it span
  `whisper.self_test.step` with field `step = 1`.
- Emits one event at each level `trace` to `error`, with message `self-test <level>` and field
  `secret = Sensitive("self-test-secret")`.
- Records `whisper.command.duration` with labels `command = "self-test"` and `outcome`.
- Prints `self-test passed` to standard output and exits 0, unless `--fail` is given.
- `--fail <KIND>` returns an error with a three-level cause chain, whose outermost message is
  `self-test failed (<kind>)`, and exits with the status for `KIND`:

  | `KIND` | Exit status |
  | ------ | ----------- |
  | `input` | 65 |
  | `configuration` | 78 |
  | `unavailable` | 69 |
  | `internal` | 1 |

## Output rules

- Standard output carries command results only; diagnostics and error reports go to standard
  error (US1 scenario 6).
- Error report format: data-model.md *Error report*.
- `whisper` with no subcommand prints help to standard error and exits 2 (unchanged from
  feature 01); `--help` and `--version` exit 0 on standard output.
- Diagnostics are set up after the arguments parse and before the command runs. Argument errors
  are reported by the parser, without diagnostics.
- At exit, export is flushed with a 1.5 s deadline; a failure or timeout is one `warn` event and
  never changes the exit status.
- Closing standard error early (a broken pipe) does not change the exit status.

## Tests (`crates/whisper/tests/`)

- `cli.rs` (extended): `self-test` is hidden from `--help`; exit statuses for every `--fail`
  kind; the error report lines; standard output versus standard error.
- `diagnostics.rs`: default level shows only `warn` and `error`; `--log debug`; `WHISPER_LOG`
  and the option overriding it; `--log-format json` lines all parse with the required keys and
  span names (SC-006); invalid `--log`, `WHISPER_LOG`, and `--log-format` values exit 2 naming
  the value; `[redacted]` appears and `self-test-secret` never does (SC-003); a closed standard
  error leaves the exit status unchanged.
- `export.rs`: no endpoint → the test collector receives nothing; endpoint → metrics with
  `service.name = whisper` and the version; `--otlp-spans` → both spans with their parent link and
  `[redacted]` field (SC-007); unresponsive collector → same exit status and at most 2 s slower
  than without export (SC-008); `https://` and remote `http://` without the setting exit 2.
