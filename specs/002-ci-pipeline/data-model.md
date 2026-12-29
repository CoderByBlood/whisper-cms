# Data Model: Continuous Integration Pipeline

The feature has no product data. These are the files and values `xtask` reads and writes.

## Workspace settings — root `Cargo.toml`, `[workspace.metadata.xtask]`

| Field | Type | Rule |
| ----- | ---- | ---- |
| `admin-client-crates` | list of package names | At least one. Starts as `["domain", "application"]`. A name that is not a workspace member makes Cargo's build fail, which the `mobile` guardrail reports with Cargo's message naming the crate. |
| `miri-toolchain` | string | A dated nightly, `nightly-YYYY-MM-DD`. Required only when `allowlist.toml` has an `[[unsafe]]` entry; a missing or malformed value is then a `miri` finding. |

Mobile targets are not stored here: they are the `targets` list in `rust-toolchain.toml`, which
rustup installs automatically.

## Coverage export — `coverage-<platform>.json` (written by `coverage export`)

```json
{
  "format": 1,
  "platform": "linux",
  "regions": [
    { "path": "crates/xtask/src/report.rs", "start": [12, 5], "end": [14, 6],
      "count": 3, "function_entry": true }
  ]
}
```

| Field | Rule |
| ----- | ---- |
| `format` | Always `1`; `merge` rejects any other value. |
| `platform` | The operating system that measured it (`linux`, `macos`, `windows`). |
| `regions[].path` | Workspace-relative, `/`-separated, under `crates/*/src/`. Files elsewhere (tests, dependencies, macro sources outside the workspace) are dropped. |
| `regions[].start`, `end` | 1-based `[line, column]`; `start` ≤ `end`. |
| `regions[].count` | Execution count, summed over the instantiations in this export. |
| `regions[].function_entry` | True for the first region of a function record. |

Only LLVM *code* regions are exported; skipped, gap, expansion, and branch regions are not.

## Merged coverage (computed by `coverage merge`)

- **Region key:** `(path, start, end)`. Covered if its count is above zero in any export.
- **Function:** a region with `function_entry` in any export. Covered if that region is covered.
- **Line:** `(path, line)` for every line some region spans. Covered if any region that starts on
  the line is covered; if no region starts on it, if the innermost (shortest) region spanning it
  is covered.
- **Result:** for each metric, covered and total; passes only when covered = total for all three.
  Each uncovered region is reported as `path:line:column`, sorted.

## Required-check list — `.github/required-checks.toml`

```toml
repository = "CoderByBlood/whisper-cms"
ruleset = "protect main"
integration-id = 15368          # GitHub Actions
checks = ["check (linux)", "check (macos)", "check (windows)", "coverage"]
```

| Field | Rule |
| ----- | ---- |
| `repository` | `owner/name`. |
| `ruleset` | Name of an existing repository ruleset; not found is an error. |
| `integration-id` | The app that must report each check. |
| `checks` | Non-empty, no duplicates. |

## Tracking issue (GitHub)

| Attribute | Value |
| --------- | ----- |
| Identity | The label `scheduled-audit`, or `scheduled-mutants-1` to `-4`, one for each quarter; at most one open issue per label. |
| Title | `Scheduled audit found advisories` or `Mutation testing found surviving mutants (quarter <q> of 4)`. |
| Body | The run's link and an item for each finding: its rule, location, and message; mutants are grouped by file. A list longer than 60,000 characters is cut, and says how many findings the run's log lists besides. |

State transitions per run:

| Open issue? | Findings? | Action |
| ----------- | --------- | ------ |
| no | yes | open one with the label |
| yes | yes | replace its body, add a comment linking the run |
| yes | no | comment "resolved by <run>" and close it |
| no | no | nothing |
| more than one | any | update the oldest, report the others as duplicates in the output |
