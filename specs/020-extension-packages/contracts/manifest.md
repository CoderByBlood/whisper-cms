# Contract: Manifest and Policy File

## `extension.toml`

```toml
schema = 1
id = "acme/gallery"
version = "1.2.0"
kind = "plugin"                 # or "theme"
host_interface = "^0.1"

name = "Gallery"
description = "Shows pictures in a grid."
license = "Apache-2.0"
homepage = "https://acme.example/gallery"
```

Settings and rules: [data-model.md](../data-model.md), *Manifest*. An unknown setting is refused with a suggestion. `agents` is refused with `not-supported-yet`. (`capabilities`, `events`, `routes`, and settings were refused as well until features 21, 22, 25, and 29 brought them, from 2026-12-20 to 2026-12-24.)

`docs/guide/extensions.md` has the table of settings, and a test compares it with the schema.

## `policy/publishers.toml`

```toml
schema = 1
kind = "publishers"

[publishers.acme]
keys = ["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIC7pTlN1laDT6iFyPKIt8hD5lCF+l35ER6mNseZFEha0"]
```

| Setting | Type | Required | Meaning |
|---------|------|----------|---------|
| `publishers.<name>` | table | yes, at least one | A publisher whose extensions the site accepts |
| `publishers.<name>.keys` | array of strings | yes, at least one | Their SSH public keys, one line each, of the types that admins may use |

Problems: a publisher defined twice, `duplicate-identity`; a key of two publishers, `duplicate-key`; a name, key, or type that is not valid, as for admins. Versions before this one refuse a policy with this file; that is said in the changelog.
