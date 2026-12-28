# Contract: Configuration

Only the settings of the machine change; `site.toml` does not.

```toml
[server.notices]
from = "github"
```

| Setting | Values | Default |
| ------- | ------ | ------- |
| `server.notices.from` | `github`, `gitlab`, `forgejo` | none: the address answers `404` |

The secret is `repository.notice`: `whisper secret set repository.notice --environment production`. `openssl rand -hex 32` makes a good one. For GitLab, store the signing token that GitLab shows.

| Problem | Where | When |
| ------- | ----- | ---- |
| Unknown value | `server.notices.from`, with the closest one | `validate`, `serve` |
| The site has no `repository` to fetch from | `server.notices` | `validate`, `serve` |
| No secret, or one that cannot be read | names the command that stores it | `serve` ends |
| The secret is too short or too simple | the rule, never the value | `secret set`, `serve` ends |
| `trusted_commit` is missing with a source | as today | `serve` |

Fixed, without a setting: a look each minute, 5 s between fetches, 10 minutes for one, the pauses after failures, 25 MB for a notice.
