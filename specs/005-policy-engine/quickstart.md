# Quickstart: Identities, Roles, and Policy Engine

Validates feature 05 end to end on one desktop platform. Commands are for a POSIX shell; on
Windows use PowerShell with `$env:NAME = "value"`.

## 1. Prerequisites

```sh
cargo build -p whisper
export WHISPER=$PWD/target/debug/whisper
export DEMO=$(mktemp -d)
export HOME=$DEMO/home XDG_CONFIG_HOME=$DEMO/home/.config APPDATA=$DEMO/home/AppData
unset WHISPER_SETTINGS WHISPER_SITE_DIR WHISPER_REPOSITORY
```

## 2. `init` requires an administrator (FR-021, SC-006)

```sh
$WHISPER init $DEMO/example; echo "exit=$?"
$WHISPER init $DEMO/example --admin ana --admin-name "Ana Example"; echo "exit=$?"
$WHISPER validate; echo "exit=$?"
$WHISPER policy validate; echo "exit=$?"
```

Expected: the first exits 2 and creates nothing. The second prints the `created policy` line
(contracts/whisper-cli.md); `policy/roles.toml` explains each role in comments, and
`policy/identities.toml` lists `admins.ana` as the only administrator. Both validations exit 0 and
print the same policy fingerprint.

## 3. Problems are reported with positions (US3, FR-016)

Make three edits:

- in `policy/roles.toml`, change one grant's action to `content.publsh`;
- in `policy/roles.toml`, add a role `loop` with `includes = ["contributor"]`, and add
  `includes = ["loop"]` to `contributor`;
- in `policy/identities.toml`, give `extensions."*"` the role `editor`.

Then:

```sh
$WHISPER policy validate; echo "exit=$?"
$WHISPER policy validate --format json
```

Expected: `unknown-action` with "did you mean `content.publish`?", `role-cycle` naming `contributor`
and `loop`, and `forbidden-grant` for the extension assignment, each with file, line, and column;
exit 78. Undo the edits afterwards.

## 4. Nobody can be locked out (FR-017)

Set `disabled = true` on `admins.ana` and run `$WHISPER policy validate`. Expected: `no-administrator`,
exit 78. Undo.

## 5. Cedar files and `forbid` (US4, FR-009, FR-014a)

Create `$DEMO/example/repository/policy/no-page-deletes.cedar`:

```cedar
@id("no-page-deletes")
forbid(principal, action == Whisper::Action::"content.delete", resource)
when { context.item.kind == "page" };
```

Expected: `whisper policy validate` passes with a different fingerprint. Misspell `content.delete`
and it fails with `cedar-invalid` at the action's line and column. The role-matrix tests (step 7)
show an Editor allowed to delete a post but denied a page, with reason naming `no-page-deletes`.

## 6. Formatting does not change the fingerprint (SC-004)

Reorder roles and grants in `roles.toml`, add comments and blank lines, and validate again.
Expected: the same policy fingerprint.

## 7. Guardrails

```sh
cargo llvm-cov clean --workspace && cargo xtask check
```

Expected: every guardrail passes with 100 % coverage; the role-matrix, invariant, and timing tests
run in `adapter-policy`'s test suite. Then confirm SC-003 at its real bounds:

```sh
cargo test --release -p adapter-policy --test timing
```
