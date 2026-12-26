# Contract: Command Line

## `whisper init … [--no-theme]`

Also writes `extensions/whispercms/default/`, `policy/whispercms-publisher.toml`, `policy/whispercms-grants.toml`, and `theme = "whispercms/default"` in `site.toml`. It lists each with what it means and how to take it back. The next step that it prints adds `extensions` to `git add`. `--no-theme` writes and prints what it did before.

## `whisper theme add [--site DIR] [--format human|json]`

| Site | Result | Status |
| ---- | ------ | ------ |
| Without the theme | All four, as `init` | 0 |
| The same version | `unchanged`, no file written | 0 |
| An intact older version | `replaced`, with both versions | 0 |
| A changed package, or a newer one | `package-changed` or `package-newer`; nothing written | 1 |
| Trusts `whispercms` with another key only | `publisher-differs`; nothing written | 1 |
| Names another theme | The rest is added; the line to change is shown | 0 |

It never commits, and needs no network. A failure in between leaves the working copy as it was.

## `whisper theme names ADDRESS [--site DIR] [--format human|json]`

Prints the names for a page of the site in order, and which one the active theme has.

## `whisper extension new --kind theme`

The project is the default theme under the given name. `whisper extension test` accepts `expect.tried`, a list of names; `expect.template` is the one that was used.

## `cargo xtask default-theme build | check`

`build` writes the package without a signature and prints the command that signs it. `check` compares it with the starter, checks the signature, and fails for a key marked `throwaway`. The merge gates run the same comparison as a test.
