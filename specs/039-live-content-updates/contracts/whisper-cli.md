# Contract: `whisper`

## `whisper serve`

- Does not pull any more. Without a repository it clones, as before. The first step is called `repository` and says which commits were verified.
- Shows whether notices are accepted, and from whom, but never the secret.
- `serve.schema.json` gets `notices`, and `index` can also be `updated`: the index of an earlier commit with the same configuration was brought to the served one.

While it runs:

| Log | Level | Fields |
| --- | ----- | ------ |
| a commit was taken up | info | `commit`, `items`, `milliseconds`, `fingerprint` |
| a commit changes the configuration, and waits for a restart | warn | `commit`, `changed` |
| the content of a commit is invalid, and is not served | warn | `commit`, and each problem as `whisper validate` shows it, at most 20 with the number of the others |
| a commit was refused | warn | `commit`, `reason`, as `whisper pull` says it |
| a branch of the remote cannot be followed, and stays as it is here | warn | `environment`, `branch`, `reason` |
| the branch is behind what is served | warn | `commit`, `served` |
| the history of the branch was rewritten; what is served stays until a restart | warn | `commit`, `served` |
| the branch is gone | warn | `environment`, `served` |
| the remote has commits that are not here; `whisper pull` gets them | info | `environment`, `commit` |
| the remote has nothing new | info | |
| the remote could not be asked | warn | `reason` |
| a fetch failed, and is tried again | warn | `reason`, `next` |
| fetching is given up until the next notice | error | `reason` |
| a notice was refused | warn | `reason`; once a minute for each |
| a change could not be taken up, and is tried again | error | `reason` |

The same report comes once, and again after a day. No line has a secret, the address of a sender, or text of an item, other than what `validate` names.

| Metric | Kind | Labels |
| ------ | ---- | ------ |
| `whisper.live.updates`, `whisper.live.update.duration` | counter, seconds | `outcome`: `taken_up`, `configuration`, `invalid`, `refused`, `behind`, `rewritten`, `missing`, `failed` |
| `whisper.live.waiting` | 1 or 0 | `reason` |
| `whisper.live.waiting.since` | seconds since 1970, 0 if nothing waits | |
| `whisper.git.notices` | counter | `outcome` |
| `whisper.git.fetches`, `whisper.git.fetch.duration` | counter, seconds | `outcome` |
| `whisper.git.remote.ahead` | 1 or 0 | |
| `whisper.live.changes.told` | counter | `outcome` |

Spans: `whisper.live.look`, `whisper.live.update` with its steps, `whisper.git.fetch`, `whisper.live.tell`.

## Others

`whisper pull` is unchanged for its user. `whisper secret set repository.notice` checks the value. `whisper rebuild-index` while a server runs: the server goes on with what it has open, and its next change is written into the new index.
