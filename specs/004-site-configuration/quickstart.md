# Quickstart: Site Configuration and Local Instance Settings

Validates feature 04 end to end on one desktop platform. Commands are shown for a POSIX shell; on
Windows use the same commands in PowerShell with `$env:NAME = "value"`.

## 1. Prerequisites

```sh
cargo build -p whisper
export WHISPER=$PWD/target/debug/whisper
export DEMO=$(mktemp -d)
# keep the demo away from your real settings
export HOME=$DEMO/home XDG_CONFIG_HOME=$DEMO/home/.config APPDATA=$DEMO/home/AppData
unset WHISPER_SETTINGS WHISPER_SITE_DIR WHISPER_REPOSITORY
```

## 2. Create and validate a site (US2, US1, SC-001)

```sh
$WHISPER init $DEMO/example
$WHISPER validate; echo "exit=$?"
```

Expected: `init` prints the four `created` lines and the next steps (contracts/whisper-cli.md).
`validate` prints two `checked` lines, `configuration is valid`, a `sha256:` fingerprint, and
`exit=0`. `$DEMO/example/repository/.git/HEAD` contains `ref: refs/heads/main`, and
`git -C $DEMO/example/repository log` reports that there are no commits yet.

## 3. `init` refuses to overwrite (US2)

```sh
$WHISPER init $DEMO/example; echo "exit=$?"
mkdir $DEMO/other && touch $DEMO/other/file
$WHISPER init $DEMO/other --settings $DEMO/other.toml; echo "exit=$?"
```

Expected: both exit 73 with an `error:` line naming the path: the first names the default settings
file, which `init` checks before the directory, and the second names `$DEMO/other`, which is not
empty. Nothing in either directory changes, and neither settings file is written.

## 4. Problems are actionable and complete (US1, FR-007, FR-008)

Edit `$DEMO/example/repository/site.toml`: rename `title` to `titel`, set
`base_address = "ftp://example.com"`, and set `time_zone = "Europe/Lodon"`. Then:

```sh
$WHISPER validate; echo "exit=$?"
$WHISPER validate --format json
```

Expected: four problems, sorted by position, each with `-->` file, line, and column: `unknown-setting`
with "did you mean `site.title`?", `invalid-value` for the address scheme, `invalid-value` with a
suggestion of `Europe/London`, and `missing-setting` for `site.title`, because the misspelling
leaves it unset. `exit=78`. The JSON report carries the same problems.
No problem message contains `ftp://example.com` or `Europe/Lodon`.

## 5. Formatting does not change the fingerprint (US3, FR-015)

Create a fresh site with `$WHISPER init $DEMO/fresh --settings $DEMO/fresh.toml` and note the
fingerprint from `$WHISPER validate --settings $DEMO/fresh.toml`. Then reorder the keys in
`[site]` of `$DEMO/fresh/repository/site.toml`, add comments and blank lines, and validate again.

Expected: the same fingerprint. Changing the title by one character changes it.

## 6. Precedence and credentials (US3, US4)

Using the valid site from step 5 (`S=$DEMO/fresh.toml`):

```sh
WHISPER_SITE_DIR=$DEMO/missing $WHISPER validate --settings $S; echo "exit=$?"
WHISPER_SITE_DIR=$DEMO/missing $WHISPER validate --settings $S --site-dir $DEMO/fresh; echo "exit=$?"
WHISPER_SITE_DIR= $WHISPER validate --settings $S; echo "exit=$?"
$WHISPER validate --settings $S --repository https://user:hunter2@example.com/site.git; echo "exit=$?"
```

Expected: the first fails (78) naming the missing `site.toml` under `$DEMO/missing`; the second
passes, because the option beats the variable; the third passes, because an empty variable counts
as unset; the fourth fails (78) with `credential-in-address` and never prints `hunter2`.

## 7. CI use without settings (US1 scenario 4, FR-018)

```sh
$WHISPER validate --site $DEMO/fresh/repository --format json; echo "exit=$?"
```

Expected: only `site.toml` is checked, and the fingerprint matches step 5's.

## 8. Guardrails

```sh
cargo llvm-cov clean --workspace && cargo xtask check
```

Expected: every guardrail passes, with 100 % coverage.
