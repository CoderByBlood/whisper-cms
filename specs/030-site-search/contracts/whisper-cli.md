# Contract: `whisper search`

`whisper search <words>… [--at <moment>] [--type <kind>]… [--limit <n>] [--format human|json]`

The results of a search as visitors find them on the search page at a moment, now unless `--at` gives another. It reads the site's content index as `whisper content list` does, and never changes it.

- Words are joined with a space. After `--`, words may begin with `-`.
- Without `--type`, the kinds that the search page has; with it, those kinds, also ones that are left out.
- `--limit`: 1 to 100, 20 if not given.
- Text: how many there are, then for each its place, title, and address. If words were ignored because they are common or over the limit, a line says which.
- JSON: `docs/schemas/search.schema.json`, with `total`, `items` (`kind`, `path`, `title`, `address`, `date`, `score`), and `ignored`, beside `outcome`, `commit`, and `moment`, as `whisper content list` has them.

| Exit | When |
| ---- | ---- |
| 0 | Done, also without results |
| 2 | Wrong arguments, or an unknown kind |
| as `whisper content list` | No repository, no index, or an old one |
| 65 | The site turned search off (reason `search_off`) |

This is the only place that prints words of a search: those that its caller typed.

## Changed: commands that read the index

`content list`, `content render`, `address resolve`, `taxonomy list`, `type list`, and `redirect list` work while a server runs and while the index is rebuilt. They no longer exit 75, and their reason `in_use` goes.

`rebuild-index` exits 75 only while another rebuild runs. While a server runs, it works; the server keeps answering from the commit it started on until it is started again.

A second server on the same site directory is refused with 75 and the reason `in_use`, as feature 18 says. The lock is the server's own, `serve.lock` in the site directory.
