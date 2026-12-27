# Contract: `whisper` command line

The `whisper` binary's external interface (Principle XVI.1). Verified by tests in
`crates/whisper/tests/it/cli.rs` that run the built binary.

| Invocation | Exit status | Standard output | Standard error |
| ---------- | ----------- | --------------- | -------------- |
| `whisper --help`, `whisper -h` | 0 | usage: name, one-line description, options, and the command list (omitted while there are no commands) | empty |
| `whisper --version`, `whisper -V` | 0 | `whisper <version>`, where `<version>` is the workspace package version | empty |
| `whisper` (no arguments) | 2 | empty | `error:` saying a command is required, the usage, and the `--help` hint |
| `whisper <unknown-command>` | 2 | empty | `error:` naming the unrecognized command, and the `--help` hint |
| `whisper --<unknown-option>` | 2 | empty | `error:` naming the unrecognized option, and the `--help` hint |

Extension rule: later features add subcommands. Adding one MUST NOT change the behavior of any
existing invocation above other than listing the new command in the help output.
