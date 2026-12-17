# Quickstart: Git Repository Access

Validates feature 07 end to end with a release build. Commands are for macOS and Linux shells;
Windows PowerShell equivalents differ only in syntax. Contracts:
[whisper-cli.md](contracts/whisper-cli.md); statuses: [research.md](research.md) R10.

## 1. Prerequisites

```sh
cargo build --release -p whisper
export PATH="$PWD/target/release:$PATH"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null   # keep your own Git settings out
work=$(mktemp -d)
```

`git` must be installed: the steps use it to make commits, and local-path remotes need it
(research R5).

## 2. A source site and a new instance

```sh
whisper init "$work/source" --admin alice --settings "$work/source.toml"
git -C "$work/source/repository" add -A        # `whisper init` does not commit
git -C "$work/source/repository" -c user.name=t -c user.email=t@example.com commit -qm first
git -C "$work/source/repository" switch -c staging
cat > "$work/instance.toml" <<EOF
schema = 1
site_directory = "$work/instance"
repository = "$work/source/repository"
EOF
```

Add `staging = "staging"` under `[environments]` in the source's `site.toml` on both branches and
commit it.

## 3. Clone and pull (User Story 1)

```sh
whisper pull --settings "$work/instance.toml"; echo "exit $?"
```

Expect `cloned … into …/instance/repository`, `production … current` (the clone brought the
default branch), `staging … created`, exit 0. Commit to
`staging` in the source and pull again: `staging … fast-forward`, `production … current`, exit 0.

Rewrite the source's `staging` (`git commit --amend` on its last commit) and pull: `staging` is
`refused`, `production` still current, exit 65; `git -C "$work/instance/repository" log -1 staging`
still shows the old commit.

## 4. Integrity (User Story 2)

```sh
whisper integrity --settings "$work/instance.toml"; echo "exit $?"          # sound, 0
echo "# edited" >> "$work/instance/repository/site.toml"   # still valid TOML; invalid is 78
whisper integrity --settings "$work/instance.toml" --format json; echo "exit $?"
```

Expect `"sound":false` with a `changed_file` problem for `site.toml`, exit 65. Restore the file
(`git -C … restore site.toml`). Delete the instance's `staging` branch and run again: a
`missing_branch` problem, exit 65. Point `site_directory` at an empty directory: exit 66.

Before and after each `whisper integrity`, `find "$work/instance" -type f -exec shasum {} +` gives
the same output (SC-005).

## 5. Remotes that are refused

- Set `repository = "ssh://git@example.com/site.git"` and run `whisper pull` on an empty site
  directory: exit 78, the message suggests HTTPS with a stored token, nothing is created.
- Set `repository = "https://127.0.0.1:9/site.git"`: exit 69, the message names the address and
  the reason; nothing is created.

Private HTTPS remotes with a token are exercised by the automated tests, which run a loopback HTTPS
Git server (research R11). To try one by hand, store the token first:
`whisper secret set git.remote.token --environment production`.

## 6. Automated checks

```sh
cargo llvm-cov clean --workspace && cargo xtask check
cargo test --release -p adapter-git --test timing   # SC-004's bounds apply without debug assertions
```
