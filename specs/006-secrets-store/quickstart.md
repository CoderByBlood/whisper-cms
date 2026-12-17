# Quickstart: Secrets Store

Validates feature 06 end to end on one desktop platform. Commands are for a POSIX shell. On Linux,
a Secret Service (GNOME Keyring or KWallet) must be running for the platform key.

## 1. Prerequisites

```sh
cargo build -p whisper
export WHISPER=$PWD/target/debug/whisper
export DEMO=$(mktemp -d)
export WHISPER_SETTINGS=$DEMO/settings.toml GIT_CONFIG_GLOBAL=$DEMO/gitconfig
unset WHISPER_SITE_DIR WHISPER_REPOSITORY WHISPER_SECRETS_KEY
$WHISPER init $DEMO/example --admin ana
```

Keep the real `HOME`: macOS finds the login keychain through it. The platform key is saved under
the service `WhisperCMS secrets` with the account `$DEMO/example`; remove it at the end with
`security delete-generic-password -s "WhisperCMS secrets" -a "$DEMO/example"` (macOS).

Add `staging = "staging"` under `[environments]` in `$DEMO/example/repository/site.toml`.

## 2. Store, list, and read nothing back (US1, US2, FR-010–013)

```sh
printf 'tok-prod' | $WHISPER secret set git.remote.token --environment production
printf 'tok-stage' | $WHISPER secret set git.remote.token --environment staging
$WHISPER secret list
LC_ALL=C grep -ac tok- $DEMO/example/secrets/store; ls -l $DEMO/example/secrets
```

Expected:
- both `set`s print `stored …` and exit 0;
- `list` shows two rows with environments and times, and no values;
- `grep` counts 0;
- the store is `-rw-------` in a `drwx------` directory.

`$WHISPER secret set x --environment nowhere` exits 2 and names the environments that exist.
`$WHISPER secret set git.remote.token` without `--environment` exits 2, because the site now has
two environments.

## 3. Rotate and remove (US2)

```sh
printf 'tok-prod-2' | $WHISPER secret set git.remote.token --environment production
$WHISPER secret remove git.remote.token --environment staging
$WHISPER secret remove git.remote.token --environment staging; echo "exit=$?"
$WHISPER secret list
```

Expected: the production row's time changes; the second `remove` exits 65 naming the secret and
`staging`; one row remains.

## 4. Failures (US5, FR-018, SC-002)

- Change one byte in the middle of `secrets/store` (with `printf` and `dd`), then run
  `$WHISPER secret list`. Expected: exit 65, "altered or damaged". Restore the file from a copy
  taken first.
- In the settings file, set `[secrets]` `key = "environment"` and export `WHISPER_SECRETS_KEY` as
  64 zeros. Expected: `list` exits 77, "wrong key". Unset the variable: exit 69, "unavailable".
  Restore `key = "platform"`.

## 5. File keys and re-keying (FR-006, FR-020)

```sh
$WHISPER secret rekey; $WHISPER secret list                # platform key replaced; still opens
$WHISPER secret new-key $DEMO/k1
$WHISPER secret new-key $DEMO/k1; echo "exit=$?"           # 73: refuses an existing file
$WHISPER secret rekey --new-key-file $DEMO/k1              # re-sealed with k1
$WHISPER secret list; echo "exit=$?"                       # 77: settings still name the platform key
```

Set `[secrets]` `key = "file"` and `key_file = "<DEMO>/k1"` in the settings file. `list` now works.
`$WHISPER secret rekey` without `--new-key-file` then exits 2.

## 6. Guardrails

```sh
cargo llvm-cov clean --workspace && cargo xtask check
```

Expected: every guardrail passes with 100 % coverage. The redaction test (SC-001), the tamper test
(SC-002), the crash test (SC-006), and the platform-store tests run in `adapter-secrets`' suite.
