# Extensions

An extension adds to what a site can do. A **plugin** adds behaviour, and a **theme** presents the
site. Each comes as a **package**: a folder with a manifest, a WebAssembly module, and, for a theme,
templates and assets. Its **publisher** signs it, and a site accepts only packages signed by
publishers that its policy trusts.

This version of WhisperCMS checks, installs, and loads packages. It does not run their modules yet,
and does not use themes' templates and assets yet.

## What a signature does not say

A signature says who made an extension, and that nobody changed it since. It does **not** say that
the extension is safe, does what its description says, or has no mistakes. Trusting a publisher
means trusting what they make and how they keep their key. WhisperCMS never calls an extension safe.

## Use an extension

1. Get the package from its publisher, as a folder.
2. Install it in the working copy of the site:

   ```sh
   whisper extension install gallery
   ```

   The first time, this is refused with `unknown-publisher`. The message shows the fingerprint of the
   key that signed the package, and the lines to add to the policy.
3. Compare the fingerprint with the one that the publisher gives in a place you trust, such as their
   own website, and not in the package. If they are the same, add the lines to
   `policy/publishers.toml` ([policy](policy.md#publishers-file)), and install again.
4. Commit `policy/` and `extensions/` with your signature. Whoever signs the commit must be allowed
   to change these paths.
5. Start the server with that commit. `whisper serve` lists the extensions that it loaded.

To install another version, add `--replace`. To remove an extension, delete its folder
`extensions/<publisher>/<name>/` and commit. The commands are described in
[usage](usage.md#extensions).

Every package is checked again, completely, at every start, as its files are in the commit that is
served. One that is refused is not loaded: the server warns and serves the site without it.
`whisper validate` reports every problem before you commit.

## The package

```text
gallery/
├── extension.toml       the manifest
├── module.wasm          the WebAssembly module
├── files.sha256         the SHA-256 of every other file, written by `whisper extension seal`
├── files.sha256.sig     the publisher's signature over files.sha256
├── templates/           themes only
└── assets/              themes only
```

Nothing else may be in it, and no links. A file's name may have the letters A to Z, digits, `.`,
`-`, and `_`. No part of a path begins or ends with `.`, or is a name that Windows keeps for a
device, such as `con`. Two names must differ in more than capitals.

Installed, a package is in `extensions/<publisher>/<name>/` in the site repository, byte for byte as
it was signed. The **package fingerprint**, the SHA-256 of `files.sha256`, identifies it.

### Limits

| What | At most |
| ---- | ------- |
| The manifest | 256 KiB |
| The module | 16 MiB |
| Any other file | 8 MiB |
| The signature | 16 KiB |
| All files together, without the list and the signature | 64 MiB |
| Files, without the list and the signature | 2000 |
| A path | 200 bytes, 8 parts |
| Types in a module | 10000 |
| Entries in any other section of a module | 50000 |

There is also a limit to the work that checking a module takes. Only modules made to take long, or
with extremely large functions, reach it. It is counted and not timed, so every computer decides
alike.

## The manifest

`extension.toml` says who and what the extension is:

```toml
schema = 1
id = "acme/gallery"
version = "1.2.0"
kind = "plugin"
host_interface = "^0.1"

name = "Gallery"
description = "Shows pictures in a grid."
license = "Apache-2.0"
homepage = "https://acme.example/gallery"
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `id` | string | yes | — | The publisher and the extension's name, as `publisher/name`. |
| `version` | string | yes | — | The extension's version, a semantic version such as `1.2.0`. |
| `kind` | string | yes | — | What the extension is: `plugin` or `theme`. |
| `host_interface` | string | yes | — | The versions of the host interface it works with, such as `^0.1`. |
| `name` | string | no | — | The extension's name for people, at most 200 characters. |
| `description` | string | no | — | What it does, on one line of at most 500 characters. |
| `license` | string | no | — | Its licence, such as `Apache-2.0`, at most 100 characters. |
| `homepage` | string | no | — | Where to read more: an `https` or `http` address without credentials. |

The name before the `/` in `id` is the publisher's name in the site's policy. It and the
extension's name are also names of folders, so the rules for files' names hold for them too.

Any other setting is refused. `capabilities`, `events`, `routes`, `configuration`, and `agents` are
refused with `not-supported-yet`: later versions of WhisperCMS will support them.

### The host interface

The **host interface** is what WhisperCMS offers to modules. It has a version of its own, which is
`0.1.0` in this version. `host_interface` is a range as Cargo writes it: `^0.1` accepts every `0.1`
version, and `>=1.2, <1.5` those between. An extension whose range does not include the version of
the running WhisperCMS is refused with `incompatible-host`, which says which of the two to update.

### The module

`module.wasm` is a core module of WebAssembly 2.0. Components and later proposals, such as threads
and exceptions, are refused.

## Publish an extension

1. Make a key, once, and keep it safe. Give its fingerprint on your website:

   ```sh
   ssh-keygen -t ed25519 -f acme
   ssh-keygen -l -f acme.pub
   ```

2. Put the manifest, the module, and a theme's templates and assets in a folder, and seal it:

   ```sh
   whisper extension seal gallery
   ```

   This writes the list of files and shows the line that signs it.
3. Run that line with your key. WhisperCMS never reads a private key:

   ```sh
   ssh-keygen -Y sign -f acme -n whispercms-extension gallery/files.sha256
   ```

4. Check the result, as every site will:

   ```sh
   whisper extension validate gallery
   ```

After any change, seal and sign again. Everyone can compare the files with the list without
WhisperCMS: `cd gallery && shasum -a 256 -c files.sha256`.

## Problems

A package is refused with every problem that can be found, each with its file and what to do.

| Code | Meaning | What to do |
| ---- | ------- | ---------- |
| `too-many-files` | The package has more files or folders than one may have. | Check that this is the folder of the package. |
| `is-link` | There is a link in the package. | Put the file itself in its place. |
| `unexpected-file` | A package, or the folder `extensions/`, has no place for this file. | Delete it, or move it elsewhere. |
| `unreadable` | A file or folder cannot be read. | Let the user who runs WhisperCMS read it. |
| `bad-file-name` | Not every platform can hold a file with this name. | Rename it, or delete it if a tool left it behind. |
| `duplicate-path` | The names of two files differ only in capitals. | Rename one of them. |
| `too-large` | A file, or the whole package, is larger than it may be. | Make it smaller. |
| `missing-file` | The manifest, the module, the list, or a file in the list is not there. | Get the package again; as its publisher, seal and sign it again. |
| `bad-file-list` | `files.sha256` is not as `whisper extension seal` writes it. | As its publisher, seal and sign it again. |
| `changed-file` | A file was changed after the package was signed. | Get the package again; as its publisher, seal and sign it again. |
| `unlisted-file` | A file was added after the package was signed. | Get the package again; as its publisher, seal and sign it again. |
| `unsigned` | The package has no signature. | Ask its publisher for a signed package; as its publisher, seal and sign it. |
| `bad-signature` | The signature was not made of this list, or not for an extension package. | Get the package again; as its publisher, sign it again. |
| `unknown-publisher` | The policy does not name the publisher. | Compare the fingerprint, then add the publisher to the policy. |
| `untrusted-key` | The policy gives the publisher other keys. | Ask the publisher whether the key is theirs, then add it to their `keys`. |
| `syntax` | The manifest is not valid TOML. | Correct it at the place that is shown. |
| `not-utf8` | The manifest is not UTF-8 text. | Save it as UTF-8. |
| `byte-order-mark` | The manifest starts with a byte-order mark. | Save it without one. |
| `unsupported-schema` | The manifest's `schema` is not `1`. | Update WhisperCMS, or use an older version of the extension. |
| `unknown-setting` | The manifest has a setting that does not exist. | Correct its name, or delete it. |
| `not-supported-yet` | The manifest has a setting for later versions of WhisperCMS. | Use a version of the extension without it. |
| `missing-setting` | The manifest lacks a required setting. | Add it. |
| `wrong-type` | A setting has the wrong kind of value. | Write it as the table above says. |
| `invalid-value` | A setting's value breaks its rule. | Write it as the table above says. |
| `credential-in-address` | `homepage` has a user name or password. | Delete it from the address. |
| `wrong-place` | The package is in a folder that belongs to another extension, or to none. | Use `whisper extension install`, which puts each in its folder. |
| `incompatible-host` | This version of WhisperCMS does not have the host interface that the extension requires. | Update WhisperCMS or the extension, as the message says. |
| `module-is-component` | The module is a WebAssembly component. | Build a core module, for example for `wasm32-unknown-unknown`. |
| `bad-module` | The module is not valid WebAssembly 2.0. | Build it again without later proposals. |
| `too-complex` | Checking the module would take too long. | Make it smaller, or split very large functions. |
| `plugin-with-presentation` | A plugin has templates or assets. | Delete them, or make it a theme. |
| `unfinished-install` | An install was stopped while it replaced a package. | Run the install again. |
