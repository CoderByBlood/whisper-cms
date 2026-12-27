# Contract: `whisper serve`

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

```text
whisper serve [--listen ADDRESS] [--environment NAME] [--format human|json]
              [--settings FILE] [--site-dir DIR] [--repository SOURCE]
```

| Setting | Option | Variable | Default |
|---------|--------|----------|---------|
| `server.listen` | `--listen` | `WHISPER_LISTEN` | `127.0.0.1:8080` |
| `server.environment` | `--environment` | `WHISPER_ENVIRONMENT` | the site's only environment |

`ADDRESS` is an IP address and a port: `0.0.0.0:80`, `[::1]:8080`; port `0` lets the system choose. The
variables apply to `whisper serve` only.

`--development` shows in the headers of each answer what plugins did, and `--dry-run` with it applies none of their
proposals (since 2026-12-22, feature 26). `--development` is refused when other machines can reach the server.

## Output

On standard output, one line for each step, then, when it accepts requests:

```text
repository  production  main  d0025bc40615
integrity   no problems
index       reused, 1000 posts, 0 pages
serving     http://127.0.0.1:8080/  fingerprint sha256:4be1…
```

`--format json` prints one line when ready and one for a refusal
(`docs/schemas/serve.schema.json`):

```json
{"outcome":"serving","address":"127.0.0.1:8080","environment":"production","commit":"…","fingerprint":"sha256:…","index":"reused"}
{"outcome":"refused","reason":"address_unavailable","message":"…"}
```

Warnings go to standard error: a remote that cannot be used, each refused commit, and an address that other
machines can reach, as the server does not encrypt. After a stop, for people only: `stopped`, or
`stopped; connections closed before they were finished: N`.

## Exit statuses

| Status | When |
|--------|------|
| 0 | Stopped as asked |
| 2 | Unknown or ambiguous environment, or a bad option |
| 65 | Damaged repository, a changed working copy, or a missing branch |
| 69 | The address cannot be listened on, or the remote cannot be reached for a clone |
| 73 | The index or the media folder cannot be written |
| 75 | Another server runs on the site directory (`serve.lock`), or another process rebuilds the index that has to be built |
| 77 | The remote refuses the credentials for a clone |
| 78 | Invalid settings, configuration, policy, or content; no `trusted_commit`; `--development` on a server that others can reach; or no repository and no `repository` setting to clone it from |

Every refusal is reported as `whisper pull`, `whisper integrity`, `whisper validate`, or `whisper rebuild-index`
reports it, with that command's status. A signal before `serving` ends the process with the platform's
own status.

## Other commands

- `whisper validate` and `whisper rebuild-index` report `reserved-address` for a redirect from below
  `/_whisper/`, and `invalid-value` for such a base address.
- An index of schema version 7 is stale: run `whisper rebuild-index`, or start the server, which rebuilds it.
- While a server runs, commands that read the index work, and `whisper rebuild-index` too (since 2026-12-24, AD-118).
