# Quickstart: verifying commit signers

Runs the feature end to end on one machine with the `git` program and `ssh-keygen`. Expected
outputs are in contracts/whisper-cli.md.

## 1. Setup

```sh
cargo build --release -p whisper && export PATH="$PWD/target/release:$PATH"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
work=$(mktemp -d)
ssh-keygen -q -t ed25519 -N '' -f "$work/ana" -C ana    # the administrator
ssh-keygen -q -t ed25519 -N '' -f "$work/bob" -C bob    # an editor, added later
sign() { git -C "$work/source/repository" -c user.name=t -c user.email=t@example.com \
  -c gpg.format=ssh -c user.signingkey="$1" -c commit.gpgsign=true "${@:2}"; }
plain() { git -C "$work/source/repository" -c user.name=t -c user.email=t@example.com "$@"; }
```

## 2. A site with a signed first commit

```sh
whisper init "$work/source" --admin ana --signing-key "$work/ana.pub" \
  --settings "$work/source.toml"
plain add -A && sign "$work/ana" commit -qm first
trusted=$(plain rev-parse HEAD)
printf 'schema = 1\nsite_directory = "%s/instance"\nrepository = "%s/source/repository"\ntrusted_commit = "%s"\n' \
  "$work" "$work" "$trusted" > "$work/instance.toml"
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # cloned, current, exit 0
```

Without `trusted_commit` the same pull exits 78; with a commit not in the remote's history, 65.

## 3. Accepted and refused commits

```sh
echo a >> "$work/source/repository/index.md"; plain add -A; sign "$work/ana" commit -qm ok
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # fast-forward, 1 verified, 0

echo b >> "$work/source/repository/index.md"; plain add -A; plain commit -qm unsigned
echo c >> "$work/source/repository/index.md"; plain add -A; sign "$work/ana" commit -qm after
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # refused …: it is not signed; 65
git -C "$work/instance/repository" log -1 --format=%s main         # ok  (the stop)
```

## 4. Recovery

```sh
plain reset -q --hard HEAD~2                                       # drop the unsigned commit
echo d >> "$work/source/repository/index.md"; plain add -A; sign "$work/ana" commit -qm fixed
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # fast-forward, 1 verified, 0
```

## 5. Policy governs its own changes

Add `[admins.bob]` with `roles = ["editor"]` and `keys = ["<contents of $work/bob.pub>"]` to
`policy/identities.toml`, and a signers rule granting `content/*` to `editor`.

```sh
sign "$work/bob" commit -qam "bob adds himself"                    # signed by bob: unknown signer
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # refused: key … belongs to no admin; 65
plain reset -q --hard HEAD~1 && sign "$work/ana" commit -qam "ana adds bob"   # (re-apply the edit first)
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # accepted, 0
mkdir -p "$work/source/repository/content"; echo x > "$work/source/repository/content/a.md"
plain add -A; sign "$work/bob" commit -qm "bob writes content"
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # accepted, 0
echo '# x' >> "$work/source/repository/site.toml"; sign "$work/bob" commit -qam "bob edits config"
whisper pull --settings "$work/instance.toml"; echo "exit $?"     # refused: admin:bob may not change site.toml; 65
```

## 6. Integrity and branches moved by hand

```sh
whisper integrity --settings "$work/instance.toml"; echo "exit $?"         # sound, 0
git -C "$work/instance/repository" -c user.name=t -c user.email=t@example.com \
  commit --allow-empty -qm "by hand"                                     # moves main by hand
whisper integrity --settings "$work/instance.toml"; echo "exit $?"         # unverified branch: main …; 65
```
