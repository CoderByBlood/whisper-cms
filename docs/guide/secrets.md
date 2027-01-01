# Secrets

Each WhisperCMS instance keeps the credentials it needs, such as a Git remote token, a commit
signing key, a model provider's key, or what proves who sent a message to a plugin, in an encrypted **secrets store** (Principle IX). Each
secret belongs to one of the site's environments, so production and staging hold different values
under the same name. Only [the trusted components listed below](#who-reads-the-values) read values.
Extensions can never reach the store. No command prints a value, and no log, metric, trace, or error
message contains one.

The store is local to the instance. It is never committed and never copied by Git, and each
instance holds its own (Principle IV).

## Where the store lives

```text
<site directory>/
├── repository/         the site repository: never holds a secret
└── secrets/            readable by its owner only on Unix (0700)
    ├── store           the encrypted store (0600)
    └── lock            held while a change is written
```

The store is one file, sealed as a whole with XChaCha20-Poly1305 under a 256-bit **protection
key**. A new random nonce is drawn for every write, and the header (format version and key check)
is authenticated with the contents. A change to any byte of the file is detected before any secret
is used. A change is written to a temporary file, synced, and renamed over the store, so a crash
leaves either the old store or the new one, never a mix. Two commands that change the store at the
same time are applied one after the other.

On Unix, WhisperCMS warns if the store can be read by its group or others. The key, not the file
mode, is what protects the values.

Each store has an ID, which is in the file and no secret. By it the store's key is found again, also after the site
directory was moved or renamed.

## The protection key

Nothing opens the store without its key, so **back the key up**. You need no setting: the first secret makes the key, in
a file outside the site directory that only you can read, and the command says where it is:

```text
$ whisper secret set git.remote.token
made the protection key /home/ana/.local/share/whispercms/keys/6f1c….key; nothing opens this site's secrets without it, so back it up, apart from the secrets
stored git.remote.token for production
```

If a server makes the key, as with an [automatic certificate](https.md), the same words are in its log. The file is named
after the store's ID, in this folder of the user who runs WhisperCMS:

| System | Folder |
| ------ | ------ |
| macOS | `~/Library/Application Support/WhisperCMS/keys/` |
| Windows | `%LOCALAPPDATA%\WhisperCMS\keys\` |
| Linux and others | `$XDG_DATA_HOME/whispercms/keys/`, or `~/.local/share/whispercms/keys/` without that variable |

So run the commands as the user who runs the server: another user has another folder. WhisperCMS never makes a new key
while a store exists.

The key is as safe as your account on the device. WhisperCMS asks for no passphrase, and relies on what the device brings,
such as disk encryption and the screen lock. The key does not protect a server that was taken over: whoever controls
the running server can read what it can read.

### A key of your own

The `[secrets]` table of the local instance settings ([configuration](configuration.md)) takes the key from elsewhere, for
containers and for servers whose keys are kept by other means. WhisperCMS then never makes or changes it.

| Setting | The key is |
| ------- | ---------- |
| none, or `key = "file"` | in the file that WhisperCMS makes, as above |
| `key_file = "PATH"` | in that file: 64 hexadecimal characters |
| `key = "environment"` | in the `WHISPER_SECRETS_KEY` variable: 64 hexadecimal characters |

```toml
[secrets]
key_file = "/run/secrets/whisper.key"
```

`whisper secret new-key <PATH>` writes a new random key to a new file, readable by its owner only.
It never replaces an existing file.

### A key file of your own

On macOS and Linux, WhisperCMS refuses a key file unless one of these is true:

- It belongs to the user who runs WhisperCMS, and nobody else may read or write it: `chmod 600`.
- It belongs to `root`, its group may at most read it, and others may do nothing: `chmod 440`.

The second is how Kubernetes provides a secret to a program that is not `root`. Set the mode, and the group that the
program is in:

```yaml
spec:
  securityContext:
    runAsUser: 1000
    fsGroup: 1000
  volumes:
    - name: whisper-key
      secret:
        secretName: whisper-key
        defaultMode: 0440
```

On Windows, WhisperCMS makes key files that only their owner can use, and warns if others can read one that it uses.
The system itself and its administrators always can.

If the file is really in the site directory, such as by a link, WhisperCMS warns: every copy of that directory then carries
the key too. A path in the settings that leads there is refused.

## Commands

Every command finds the instance as `whisper validate` does: `--settings`, `--site-dir`,
`--repository`, and their variables. It loads the configuration first, and exits 78 if that is
invalid. `--environment` may be left out when `site.toml` defines one environment.

Before the site directory holds a repository there is no `site.toml`, so no environment is known
yet: `set`, `list`, and `remove` then accept any valid environment name, and `--environment` is
required. This is how the token for a private remote is stored before the first `whisper pull`.

```sh
whisper secret set git.remote.token --environment production    # reads the value
whisper secret list [--format human|json]
whisper secret remove git.remote.token --environment staging
whisper secret rekey [--new-key-file PATH]
whisper secret new-key /run/keys/whisper.key
```

- **`set`** reads the value from standard input, up to its end, or, when standard input is a
  terminal, from a prompt that does not echo what is typed. One final line ending is removed. No
  command takes a value as an argument, so a value never reaches shell history or the process
  list. A value is 1 byte to 64 KiB. A store holds at most 1,024 secrets.
- **`list`** shows each secret's environment, name, and the time it last changed, sorted by name
  and then environment. It shows no value, length, or hash. With no store it prints `no secrets`
  and needs no key. `--format json` prints
  `{"format":1,"secrets":[{"environment":…,"name":…,"changed":…}]}`.
- **`remove`** removes one secret from one environment.
- **`rekey`** re-seals the store under a new key without changing any secret. Afterwards the old
  key no longer opens it.
  - With `--new-key-file PATH`, the new key is the one in that file, made by `new-key`. Then point
    `secrets.key_file` or `WHISPER_SECRETS_KEY` at it.
  - Without `--new-key-file`, WhisperCMS makes the new key, which takes the place of the one it made before. The old key is
    gone then: back the new one up. If the re-key is interrupted at any moment, the next command finishes it.
    With a key of your own, `--new-key-file` is needed.

A secret name is 1 to 128 lowercase letters, digits, `.`, `_`, and `-`, starting with a lowercase
letter, such as `git.remote.token`.

## The certificate that the server obtains

With an [automatic certificate](https.md), `whisper serve` keeps the certificate, its key, its account
with the certificate authority, and when it may ask again, in one secret of the environment it serves:
`tls.automatic`. Only the server writes it, so `whisper secret set` refuses the name. `whisper secret
list` shows it, and after `whisper secret remove tls.automatic` the next start asks for another
certificate with a new account. Without a protection key the server does not start, as it could not keep
what it obtains and would ask the authority again at every start, until that refuses.

A certificate of your own stays in its files and never enters the store.

## The Git remote's token

`git.remote.token` is the token `whisper pull` sends to an HTTPS remote that asks for credentials,
as the password of the user `x-access-token`, which GitHub and GitLab accept for access tokens
(Bitbucket needs another user name, which a later release adds). It is read only when the remote
asks, so a public remote never sees it. `whisper pull --environment NAME` chooses whose token is
sent; `--environment` may be left out when `site.toml` defines one environment.

```sh
whisper secret set git.remote.token --environment production   # before the first clone too
whisper pull --environment production
```

If the first clone's `site.toml` does not define the environment named, `whisper pull` warns that
its token stays stored until removed with `whisper secret remove`. A token never appears in
output, logs, telemetry, the repository's files, or an error message.

## Secrets of plugins

A service that sends messages to an [endpoint of a plugin](extensions.md#prove-who-sent-a-message) shares a secret with the site. Its name is
`plugin.`, the publisher, the plugin's name, and what the endpoint calls it. In the publisher's and the plugin's name, `.` is written `_.` and `_` is
written `__`. `whisper extension install` and `whisper serve` show the full name:

```sh
whisper secret set plugin.acme.shop.signing --environment production
```

`whisper serve` reads it once, at its start, so start the server again after a change. The plugin never gets it: WhisperCMS checks each message itself,
and calls the plugin only for those that are proven. While the secret is not stored, or does not fit the form that the endpoint names, the server warns at the
start, and the endpoint answers 503.

A [service that a plugin calls](extensions.md#the-key-of-a-service) may ask for a key, which is stored in the same way, under what the service's declaration calls it.
WhisperCMS adds it to each call to that service, and to no other, and the plugin never gets it. While it is not stored, the server warns at the start, and calls that need it fail with `no-key`.

Nothing keeps secrets of plugins from other parts of WhisperCMS but its own code, which reads each only for its purpose. After a plugin is removed, `whisper secret remove` removes its secrets; nothing else does.

The [settings of an extension](extensions.md#settings) are no place for a password or a key: they are files in the site's repository, which everybody who can read it can read,
also after they were deleted. An extension that needs a key declares a service or an endpoint, and gets the use of it, never the key itself.

## The password of a proxy

If the server reaches the internet through [a proxy that asks for a user](usage.md#a-proxy-on-the-way-out), its password is the secret `outbound.proxy.password`.
`whisper serve` reads it once, at its start.

## The secret of notices

If the host of the repository [tells the server of new commits](live-content.md#tell-the-server-of-new-commits), it proves that with the secret `repository.notice`.
It has at least 32 visible characters without spaces, 10 of them different, or it is a signing token of GitLab, and `whisper secret set` refuses any other. `whisper serve` reads it once, at its start.

## Backup and restore

Back up `secrets/store` together with the key, kept apart from each other. A copy of the store
opens anywhere with the same key, and with no other. Without the key the store cannot be
recovered: WhisperCMS has no way around the encryption.

- The place of the key is in [the table above](#the-protection-key), or it is where your deployment keeps its other secrets.
- A backup that holds both the store and its key is as secret as what is in the store. The backup of a whole device,
  such as Time Machine or that of a phone, may hold both.
- A copy of the site directory alone holds no key. Whoever copies a site to another computer brings the key file too, into
  the same folder there, or enters the secrets again.

To restore, put `store` back in `secrets/` and make the same key available.

## Exit statuses

| Status | When |
| ------ | ---- |
| 0 | Success. |
| 1 | The store cannot be read or written, or the value cannot be read from standard input. |
| 2 | A bad secret name, `set` for `tls.automatic`, an unknown or missing `--environment`, an empty or oversized value, a value given on the command line, or `rekey` without `--new-key-file` when the key is supplied by a file or variable. |
| 65 | The store is altered or damaged, its format version is newer than this release reads, or `remove` names a secret that is not stored. |
| 69 | The protection key is unavailable: its file is missing or cannot be read, the user has no home directory to keep one in, the variable is not set, or an early build kept it elsewhere (below). |
| 73 | The store already holds 1,024 secrets, or `new-key` cannot create its file (including when the file exists). |
| 77 | The protection key is the wrong one: it does not open the store. |
| 78 | Invalid configuration, including the `[secrets]` settings, a key that is not 64 hexadecimal characters, a key file that [others may read](#a-key-file-of-your-own) or that belongs to another user, and the former setting `"platform"`. |

Errors name the environment and the secret, and never the value or the key.

Early builds kept the key in the Keychain, the Credential Manager, or the Secret Service, which WhisperCMS no longer reads.
Remove the line `key = "platform"` from the settings and the file `secrets/store` from the site directory, and enter the
secrets again. A store whose key was in a file or the variable opens as before.

## Who reads the values

Only these parts of WhisperCMS can read a value, each for one purpose. No plugin or theme is ever given one.

| Reader | What it reads secrets for |
| ------ | ------------------------- |
| `git_remote` | The site's [Git remote](#the-git-remotes-token), when it asks for credentials. |
| `certificate_keeper` | [The certificate that the server obtains](#the-certificate-that-the-server-obtains). |
| `endpoint_proofs` | Checking who sent a message to an [endpoint of a plugin](#secrets-of-plugins). |
| `service_keys` | Adding the key of a service to a [plugin's calls](#secrets-of-plugins). |
| `outbound_proxy` | [The password of a proxy](#the-password-of-a-proxy). |
| `notices` | Checking who sent a [notice of new commits](#the-secret-of-notices). |
| `commit_signer` | Signing commits. Nothing uses it yet. |
| `model_gateway` | The keys of model providers. Nothing uses it yet. |

## What is recorded

Every operation opens a `whisper.secrets.operation` span, with fields `operation` (`set`, `list`,
`remove`, `read`, `rekey`), `environment`, `name`, `reader` (for reads, from [the list above](#who-reads-the-values)),
and `outcome`. It also adds one to the
`whisper.secrets.operations` counter, labelled `operation` and `outcome`
([observability](../contributing/observability.md)). Values and keys are never recorded.
