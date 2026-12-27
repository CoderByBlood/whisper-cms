# Contract: Commands

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Every command has `--format human|json`. People read results on standard output, and problems and warnings on standard error; JSON is one document on standard output, as `docs/schemas/extension-report.schema.json` says.

## `whisper extension validate <FOLDER> [--site <REPOSITORY>]`

Checks the package completely. With `--site`, the policy in that working copy decides whether the signing key is trusted.

```text
acme/gallery 1.2.0, a plugin by acme
requires   host interface ^0.1; this version of WhisperCMS has 0.1.0
files      14, 1.3 MB
signed by  SHA256:OFQ/ueQbrVt02DGMQdRjRubNIMqML7xSQLKEWcTyb24
package    sha256:…
trust      not checked, like grants; name a site with --site
```

With `--site`, the last line is `trust      acme is a trusted publisher of this site`.

A package without a signature is refused with `unsigned`; every other problem is reported with it.

## `whisper extension seal <FOLDER>`

```text
wrote /home/ana/gallery/files.sha256, 14 files
Sign it with the publisher's key:

  ssh-keygen -Y sign -f ~/.ssh/id_ed25519 -n whispercms-extension /home/ana/gallery/files.sha256

Replace ~/.ssh/id_ed25519 with your key. Then check the package with `whisper extension validate`.
```

The path is quoted where a shell needs it. If a signature was removed, the first line is followed by `removed the signature, which no longer fitted; sign it again`. If the signature fits, the command says `already sealed and signed` and writes nothing. JSON gives the line as a list
of arguments.

## `whisper extension install <FOLDER> [--replace] [--site <REPOSITORY> | --settings … --site-dir …]`

Installs in the working copy of the site, found as by `whisper validate`.

```text
installed acme/gallery 1.2.0, a plugin by acme, signed by SHA256:OFQ/…
in        /srv/site/repository/extensions/acme/gallery
It takes effect once it is committed and a server starts with that commit.
A signature says who made an extension, not that it is safe.
```

With a replaced package, `replaced acme/gallery 1.2.0 with 1.3.0, …`, or `replaced acme/gallery (damaged) with …` when the version of what was there cannot be read. After an interrupted install, a warning on standard error says that the old package was put back first, and JSON says `"recovered": true`. The same package again: `acme/gallery 1.2.0 is already installed; nothing was changed`.

Refusals with help:

```text
error[unknown-publisher]: the policy of this site does not trust the publisher `acme`
  --> /home/ana/gallery/extension.toml:2:6
  = help: the package was signed by SHA256:OFQ/…. Compare this with the fingerprint that the publisher gives in a place you trust. If it is the same, add this to
    policy/publishers.toml, and try again:

    schema = 1
    kind = "publishers"

    [publishers.acme]
    keys = ["ssh-ed25519 AAAA…"]
```

The first two lines are left out when the policy has publishers already. For a known publisher with another key, the help gives the key to add to their `keys`.

```text
error: acme/gallery 1.2.0 is installed; to install 1.3.0 in its place, add --replace
```

## Exit statuses of the three commands

| Status | Meaning |
|--------|---------|
| 0 | Done, or nothing to do |
| 1 | `install`: a child theme in the site would not fit the package any more, `child-does-not-fit` (since 2026-12-25, feature 33) |
| 2 | Wrong use; also a folder inside the site's `extensions/` |
| 65 | The package is refused, or another version is installed |
| 66 | The folder, or the site, does not exist or cannot be read |
| 73 | The list or the working copy cannot be written |
| 75 | Another install is running |
| 78 | The settings or the policy of the site are not valid |

## `whisper validate`

Checks every installed package of the working copy after the content, and reports their problems with the others. Human output gains `checked 2 extensions` when there are any. JSON gains `extensions`, their number, `null` when anything is invalid. When the policy is not valid, trust in publishers
is not checked, as the policy's problems come first. An `unfinished-install` is looked for only where the folder is a Git repository.

## `whisper serve`

With extensions, one more line, and a warning for each that is refused:

```text
extensions  acme/gallery 1.2.0 (plugin), acme/plain 2.0.1 (theme)
warning: the extension extensions/acme/old is not loaded: `module.wasm` was changed after it was signed (changed-file); `whisper validate` tells more
```

A theme that does not show the site is `(theme, not used)`, and a child theme that does is `(theme, without code)` (since 2026-12-22 and 2026-12-25, features 25 and 33). When all are refused the line is `extensions  none`. For what lies in `extensions/` outside of any package, the warning begins `something in the folder extensions is not loaded`.

JSON gains `extensions`: `{ "loaded": [{ "id", "version", "kind", "package" }], "refused": [{ "path", "reason", "message" }] }`. Later features added more, such as `installed`, the themes that are not loaded; `docs/schemas/serve.schema.json` has everything.
