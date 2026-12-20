# Data Model: Extension Packages and Manifests

Types are in `domain::extension` unless it says otherwise.

## Package on disk

```text
gallery/
├── extension.toml          manifest
├── module.wasm             the module
├── files.sha256            list of files
├── files.sha256.sig        signature over the list
├── templates/…             themes only
└── assets/…                themes only
```

Installed at `extensions/<publisher>/<name>/` in the site repository.

## `PackagePath`

| Field | Rule |
|-------|------|
| text | At most 200 bytes and 8 parts, separated by `/`; letters `A`–`Z`, `a`–`z`, digits, `.`, `-`, `_`; no part empty, beginning or ending with `.`, or a Windows device name with or without an ending |

`role()` gives `Manifest`, `Module`, `List`, `Signature`, `Template`, or `Asset`; a path that has none is refused.

## `PackageLimits` (constants)

| Limit | Value |
|-------|-------|
| `MODULE` | 16 MiB |
| `FILE` | 8 MiB |
| `MANIFEST` | 256 KiB |
| `SIGNATURE` | 16 KiB |
| `PACKAGE` | 64 MiB, without list and signature |
| `FILES` | 2,000, without list and signature; also the most folders |

## `ModuleLimits` (constants)

| Limit | Value |
|-------|-------|
| `TYPES` | 10,000 |
| `ITEMS` | 50,000 of anything else in one section |
| `WORK` | 250 million units, counted as research R7 says |
| `TOGETHER` | 4 MiB of modules handed over at once, or one larger one |
| `AT_ONCE` | 4 modules checked at the same moment |

## `FileList`

| Field | Rule |
|-------|------|
| `entries` | `(PackagePath, Digest)`, in byte order of the paths, none twice, none of them the list or the signature, at most `FILES` |

Its text is as research R3 says; `parse(text())` is the same list, and `parse` accepts nothing else. `fingerprint()` is the SHA-256 of the text: the `PackageFingerprint`.

## `Manifest`

| Field | Setting | Required | Rule |
|-------|---------|----------|------|
| `id: ExtensionId` | `id` | yes | `publisher/name`; each part must also be a valid `PackagePath` part |
| `version: ExtensionVersion` | `version` | yes | Semantic version, at most 128 bytes |
| `kind: ExtensionKind` | `kind` | yes | `plugin` or `theme` |
| `host: HostRequirement` | `host_interface` | yes | Range of semantic versions, at most 128 bytes |
| `name: Option<ShownText>` | `name` | no | One line of at most 200 characters, without control characters |
| `description: Option<…>` | `description` | no | 1 to 500 characters |
| `license: Option<…>` | `license` | no | 1 to 100 characters |
| `homepage: Option<…>` | `homepage` | no | An `https` or `http` address without credentials |
| `schema` (not kept) | `schema` | yes | `1` |

No text may hold control characters or characters that change the direction of writing. Reserved and refused as not supported yet: `capabilities`, `events`, `routes`, `configuration`, `agents`.

## `HostInterface`

`HostInterface::CURRENT` is `0.1.0`. `HostRequirement::check(&HostInterface) -> Result<(), Incompatible>`, where `Incompatible` is `WhisperTooOld` or `ExtensionTooOld`.

## `Publisher` (`domain::policy`)

| Field | Rule |
|-------|------|
| `name: IdentityName` | Unique |
| `keys: Vec<SigningKey>` | At least one, none twice; no key in two publishers |

## `CheckedPackage` (`application::extensions`)

Made only by `check_package`.

| Field | Meaning |
|-------|---------|
| `manifest: Manifest` | |
| `files: FileList` | What was checked |
| `signer: KeyFingerprint` | The key that signed |
| `trust: Trust` | `Trusted`, or `NotChecked` without a policy |
| `size: u64` | Of all files |

## `InstalledExtensions` (`application::extensions`)

| Field | Meaning |
|-------|---------|
| `loaded: Vec<CheckedPackage>` | In name order; each `Trusted` |
| `refused: Vec<RefusedPackage>` | Its place, its reason (the first problem in the order of the checks), and all its problems |

## Order of the checks

1. Entries: kinds, names, limits.
2. Contents: sizes and digests; then list against files.
3. Signature over the list; then the key against the policy.
4. Manifest: syntax, settings, values, place.
5. Host interface.
6. Module; presentation only in themes.

All are done where the ones before leave something to check, and all problems are reported. Refused at once, without going on: no folder, too many entries, too much in total.

## Reasons (`ProblemCode`)

Existing ones are used where they fit: `unexpected-file`, `duplicate-path`, `too-large`, `is-link`, `unreadable`, `missing-setting`, `unknown-setting`, `invalid-value`, `wrong-type`, `syntax`, `unsupported-schema`, `too-complex`.

| New | Meaning |
|-----|---------|
| `bad-file-name` | A name that not every platform can hold |
| `too-many-files` | |
| `missing-file` | The manifest, the module, the list, or a file of the list is not there |
| `changed-file` | A file's digest is not that of the list |
| `unlisted-file` | Not for a file that is refused already |
| `bad-file-list` | The list is not in its one form |
| `unsigned` | The only problem of a package that has neither a list nor a signature |
| `bad-signature` | Not a signature of this list, made for an extension package |
| `unknown-publisher` | The policy does not name the publisher |
| `untrusted-key` | The publisher's keys in the policy do not include the signing key |
| `wrong-place` | The folder does not match the manifest |
| `not-supported-yet` | A reserved setting |
| `incompatible-host` | |
| `bad-module` | Not valid WebAssembly 2.0 |
| `module-is-component` | |
| `plugin-with-presentation` | Templates or assets in a plugin |
| `duplicate-key` | Two publishers with one key (policy) |
| `unfinished-install` | An install was stopped between its two renames |

## States of an installed package

```text
(absent) --install--> in the working copy --commit--> in the commit --start--> loaded
                             ^                                          \--> refused
                             └── install --replace
```
