# CLI Contract: `whisper content list`

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

```text
whisper content list [--settings FILE] [--site-dir DIR] [--repository DIR] [--at MOMENT]
                     [--format human|json]
```

The instance is found as `whisper validate` finds it, with the same options and variables.

`--at` is a moment, in UTC as dates are stored or in a form that is easier to type: a day
(`2026-12-21`, the first instant of that day), a local date-time (`2026-12-21T09:00`), or a
date-time with an offset (`2026-12-21T09:00:00+01:00`, `…Z`). Without an offset it means that time
in the site's time zone. Without `--at`, the moment is now.

## Order of work

1. Read the settings and `site.toml`; refuse as `whisper validate` does (78).
2. Read `--at` in the site's time zone; a form that cannot be read, or a local time the time zone
   skips or repeats, is a usage error (2) that names the accepted forms.
3. Open the repository (66 when there is none) and find the checked-out commit (65 when nothing is
   checked out).
4. Open the index and check that it was built from that commit with the site's time zone (65).
   Another process may use or rebuild it meanwhile (since 2026-12-24, AD-118).
5. Print every post, newest first as administration lists them, then every page, depth first by
   slug, and the next change.

## Human output

On standard output; dates and moments in the site's time zone:

```text
at 2026-12-21T08:00:00+00:00 [UTC], commit 5b6c7d8e9f0a

posts
  hidden   scheduled  2026-12-21T09:00:00+00:00  -       2026/launch
  visible  published  2026-12-17T00:00:00+00:00  sticky  2026/hello
  hidden   private    2026-12-01T00:00:00+00:00  -       2026/internal
  hidden   draft      -                          -       2026/notes

pages
  visible  published  -                          about
  hidden   draft      -                          about/team

next change: 2026-12-21T09:00:00+00:00 [UTC]
```

When nothing is waiting, the last line is `next change: none`.

Dates are shown to the second with their offset, in UTC in JSON, and the date column is as wide as the longest date. Refusals, on standard error, one `error:` line that ends with the
fix, as `whisper rebuild-index` reports them:

```text
error: the content index was built from commit 1a2b3c4d5e6f, but 5b6c7d8e9f0a is checked out; run `whisper rebuild-index`, then try again
```

## JSON output

```json
{
  "outcome": "listed",
  "commit": "5b6c7d8e9f0a…",
  "moment": "2026-12-21T08:00:00Z",
  "posts": [
    {"path": "2026/hello", "status": "published", "date": "2026-12-17T00:00:00Z",
     "sticky": true, "visible": true}
  ],
  "pages": [
    {"path": "about", "status": "published", "date": null, "visible": true}
  ],
  "next_change": "2026-12-21T09:00:00Z"
}
```

`moment` and `next_change` are UTC instants in RFC 3339; `next_change` is `null` when nothing is
waiting. On refusal: `{"outcome": "refused", "reason": "<kind>", "message": "…"}` where `reason` is
`no_repository`, `nothing_checked_out`, `no_index`, `stale_index`, `damaged_index`, `other_commit`,
`other_time_zone`, or, since feature 13, `other_configuration`; settings problems are reported as `whisper validate` reports them.

## Exit statuses

| Status | Meaning |
|--------|---------|
| 0 | The items were listed. |
| 1 | A file could not be read. |
| 2 | Bad options, including a moment that cannot be read. |
| 65 | Nothing checked out, or no index, or an index that is stale, damaged, or built from another commit or time zone. |
| 66 | The site directory holds no repository. |
| 78 | Invalid settings or `site.toml`. |
