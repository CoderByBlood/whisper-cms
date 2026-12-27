# Contract: `whisper secret` (feature 06)

Instance options are as for `whisper validate` (specs/004-site-configuration/contracts/whisper-cli.md):
`--settings FILE`, `--site-dir DIR`, `--repository ADDRESS`, and their variables. Every subcommand
loads the configuration first, so status 78 still means invalid configuration.

```text
whisper secret set <NAME> [--environment ENV]
whisper secret list [--format human|json]
whisper secret remove <NAME> [--environment ENV]
whisper secret rekey [--new-key-file PATH]
whisper secret new-key <PATH>
```

`--environment` may be omitted when `site.toml` defines exactly one environment. No subcommand takes
a value as an argument, and none prints one.

## `set`

Reads the value from standard input up to end of file. When standard input is a terminal, it
prompts `value for <NAME> (<ENV>): ` on standard error, with no echo, and reads one line. A final
newline is removed in both cases.

```text
stored git.remote.token for production
```

## `list`

```text
ENVIRONMENT  NAME              CHANGED
production   git.remote.token  2026-12-17T10:04:11Z
staging      git.remote.token  2026-12-16T08:00:00Z
```

Sorted by name, then environment. With no secrets it prints `no secrets`. JSON:
`{"format":1,"secrets":[{"environment":"production","name":"git.remote.token","changed":"…"}]}`.

## `remove`

```text
removed git.remote.token from staging
```

## `rekey`

With `--new-key-file PATH`, whatever the current key source: re-seals the store with the key in
that file (made by `new-key`). The operator then points the settings at it:

```text
re-sealed /srv/example/secrets/store with the key in /run/keys/new.key
next: set secrets.key_file (or WHISPER_SECRETS_KEY) to the new key; the old key no longer opens the store
```

Without `--new-key-file`, it needs `secrets.key = "platform"`: it generates a new key, re-seals the
store, saves the new key in the platform store, and only then removes the old one. With a file or
environment-variable key and no `--new-key-file`, it is a usage error (2). Either way, the old key
no longer opens the store (FR-020).

## `new-key`

Writes a new random key, as 64 hexadecimal characters, to `<PATH>`, readable by its owner only.
It refuses an existing file.

```text
created key /run/keys/whisper.key
```

## Errors

Errors go to standard error as `error: <message>`. They name the environment and the secret,
never the value.

| Status | When |
| ------ | ---- |
| 0 | Success. |
| 1 | The store cannot be read or written, or the value cannot be read from standard input. |
| 2 | Usage: a bad name, `set` for `tls.automatic`, which only the server writes (since 2026-12-20, feature 19), an unknown or missing `--environment`, a value given on the command line (there is no such option), a value that is empty or over 64 KiB, or `rekey` without `--new-key-file` when the key comes from a file or variable. |
| 65 | The store is altered or damaged, its format version is unsupported, or `remove` names a secret that is not stored. |
| 69 | The protection key is unavailable. |
| 73 | The store already holds 1,024 secrets, or `new-key` cannot create its file (including an existing one). |
| 77 | The protection key is wrong. |
| 78 | Invalid configuration, including `secrets.key` settings, a key that is not 64 hexadecimal characters, and a key file that group or others can read or write (Unix). |
