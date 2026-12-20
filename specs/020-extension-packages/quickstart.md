# Quickstart: Extension Packages and Manifests

Contracts: [whisper-cli.md](contracts/whisper-cli.md), [manifest.md](contracts/manifest.md), [library-api.md](contracts/library-api.md).

**Prerequisites**: a release build, `ssh-keygen`, a site made by `whisper init` with signed commits and `trusted_commit` set.

## 1. Make and sign a package (US5, US3)

1. In a new folder `gallery`, write `extension.toml` as in contracts/manifest.md. Write the smallest module: `printf '\0asm\1\0\0\0' > gallery/module.wasm`.
2. `whisper extension validate gallery` exits 65: `unsigned`, and the missing list.
3. `ssh-keygen -t ed25519 -f acme -N ''`, `whisper extension seal gallery`, then the line it shows with `-f acme`.
4. `whisper extension validate gallery` exits 0 and says that trust was not checked. `cd gallery && shasum -a 256 -c files.sha256` agrees.
5. Misspell `version` in the manifest, and add a file `notes.txt`: both are reported at once.

## 2. Install (US1)

1. `whisper extension install gallery` exits 65 with `unknown-publisher` and the lines to add; `git status` in the repository shows nothing.
2. Add the lines, and install again: exit 0. `diff -r gallery <repository>/extensions/acme/gallery` shows nothing.
3. Change a byte of any file of `gallery`: installing with `--replace` exits 65 and names the file. Restore it.
4. Raise the version, seal, sign, install: refused naming both versions; with `--replace`, done.

## 3. Load (US2)

1. Commit and sign. `whisper serve` lists `acme/gallery`.
2. Change a byte of `extensions/acme/gallery/module.wasm`: `whisper validate` reports `changed-file`. Commit all the same: the server starts, warns, and serves the site without it.
3. Remove the publisher from the policy and commit: the extension is refused with `unknown-publisher`.

## 4. Compatibility (US4)

Set `host_interface` to `^0.2`, then to `<0.1`, and seal each time: sealing is refused both times, the first asking to update WhisperCMS, the second the extension. `whisper extension validate` says the same, besides `changed-file`.

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, and `cargo make check-diagrams`.
