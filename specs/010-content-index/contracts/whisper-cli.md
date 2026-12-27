# CLI Contract: `whisper rebuild-index`

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

```text
whisper rebuild-index [--settings FILE] [--site-dir DIR] [--repository DIR] [--format human|json]
```

The instance is found as `whisper validate` finds it, with the same options and variables.

## Order of work

1. Read the settings and `site.toml`; refuse as `whisper validate` does (78).
2. Open the repository (66 when there is none), and read the policy from its working copy; an
   invalid policy is reported as `whisper validate` reports it (78). The policy is read here, before
   step 3, because the content check needs it; when the working copy holds an uncommitted change,
   step 3 refuses it, so a valid policy read here is always the checked-out commit's.
3. Check the repository's preconditions (research R4): 65. Uncommitted changes count in `site.toml`
   and under `policy/`, `content/`, and `extensions/` (the last since 2026-12-27).
4. Check the content of the checked-out commit; on any problem print the report of
   `whisper validate` and exit 78. The index is untouched.
5. Rebuild the index (research R3); 75, 73, or 1 on failure, with the previous index unchanged.

## Human output

Success, on standard output:

```text
indexed 3 posts and 2 pages from 5b6c7d8e9f0a (schema 1) in 0.2 s
```

Refusals, on standard error, one line each, then the fix:

```text
the working copy has uncommitted changes:
  changed: content/posts/hello.md
  added: content/posts/draft.md
commit or discard them, then run `whisper rebuild-index` again
```

```text
the content index is being rebuilt by another WhisperCMS process; wait for it to finish
```

## JSON output

```json
{
  "outcome": "built",
  "commit": "5b6c7d8e9f0a…",
  "schema_version": 1,
  "posts": 3,
  "pages": 2,
  "seconds": 0.2
}
```

On refusal: `{"outcome": "refused", "reason": "<kind>", "message": "…", …}` where `reason` is
`no_repository`, `nothing_checked_out`, `unfinished_update`, `unverified`, `uncommitted` (with
`"changes": [{"kind": "changed", "path": "…"}]`), or `invalid` (with the `whisper validate` JSON
fields `format`, `valid`, and `files`).

On failure: `{"outcome": "failed", "reason": "<kind>", "message": "…"}` where `reason` is
`in_use`, `unwritable`, `io` (any other failure of the index), or the kind of a repository error
as `whisper pull --format json` names it.

## Exit statuses

| Status | Meaning |
|--------|---------|
| 0 | The index was rebuilt. |
| 1 | A file could not be read or written. |
| 2 | Bad options. |
| 65 | Nothing checked out, an unfinished update, an unverified commit, uncommitted changes, or a damaged repository. |
| 66 | The site directory holds no repository. |
| 73 | The index folder cannot be created. |
| 75 | Another process is rebuilding the index. |
| 78 | Invalid settings, `site.toml`, policy, or content. |
