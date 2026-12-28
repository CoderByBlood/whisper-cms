# Contract: What Operators and Visitors See

## Visitors

- No status, header, or page is new. Every answer is that of the old or the new instance.
- `GET /_whisper/health` stays healthy during a swap and after a failed one.

## Log

| Level | Message | Fields |
| ----- | ------- | ------ |
| info | `a commit changes the configuration; a new instance is made for it` | `commit`, `served`, `changed` |
| warn | The warnings of a start, with the same text on one line, without `warning: ` | `commit` |
| info | `the new instance serves the site` | `commit`, `former`, `changed`, `milliseconds`, `fingerprint`, `index` |
| warn | `` `extensions/…` is no longer in force, as the policy of the site does not allow it any more (reason) ``, for a swap and for a start | `commit` |
| warn | `a change of the configuration is not in force, and the site is served as before` | `commit`, `served`, `step`, `reason`, `next` (when it is tried again, if it is) |
| error | `the newest commit is not served, and the site is that of an earlier one, also after a start` | The same |
| warn | `a problem of a file` | `commit`, `problem` |
| warn | ``there are more problems; `whisper validate` shows them`` | `commit`, `more` |
| warn | `a start cannot come back to what is served now` | `reason` |
| info | `the former instance has ended` | `commit`, `milliseconds`, `unfinished` |
| info | `the server stops, so its new instance serves nobody` | `commit` |

After a start on an earlier commit, the line that begins with `the newest commit` takes the place of the one before it, once more each day. A sample page that neither instance shows is a warning, also at a first start.

Problems of files are told line by line, as `whisper validate` has them, at most 20. The same failure is told once, and again after a day.

## Metrics

| Name | Kind | Labels |
| ---- | ---- | ------ |
| `whisper.instance.swaps` | Counter | `outcome`: `swapped`, or the step at which it failed |
| `whisper.instance.swap.duration` | Histogram, seconds | `outcome` |
| `whisper.instance.present` | Gauge: instances in memory, the finishing ones included | none |
| `whisper.live.waiting` | As before | `reason`: `swap` takes the place of `configuration` |

Span: `whisper.instance.swap`, with the spans of a start in it.

## Commands and files

- `whisper serve` has no new option. Its output at a start is the same, but if it serves an earlier commit, it warns on standard error before `serving`, with the newest commit, the reason, and how to repair it. In JSON: `held_back` with `commit`, `step`, and `reason`.
- `ops/served.toml` is new. It belongs to `ops/`, which is backed up; without it only the way back at a start is lost.
- `index/` has another layout (see the data model). It is derived; the first start builds it again.
- `whisper rebuild-index` and `whisper content list` use the index that is present.

## Plugins

The host interface stays 0.3.16. New for authors, in the guide: two instances of a plugin may exist for a while, each with its own memory; *started* may be told to one that never gets a visitor; *stopping* also comes after a swap.
