# Contract: `cargo xtask` command line

The single local command (FR-012, FR-014). `cargo xtask` is a Cargo alias for
`cargo run --package xtask --`.

## `cargo xtask check [--only <guardrail>...] [--workspace <path>]`

Runs guardrails in this order: `toolchain`, `fmt`, `clippy`, `tests`, `doctests`, `coverage`,
`dependency-graph`, `allowlist`, `source-rules`, `deny`, `audit`, `miri`.

- `--only <guardrail>` (repeatable): run only the named guardrails. An unknown name is a usage
  error.
- `--workspace <path>`: the workspace to check; defaults to the workspace containing `xtask`.
  Used by tests to check fixture workspaces.

Output, one line per guardrail as it finishes, then a summary:

```text
PASS  toolchain         0.1s
FAIL  dependency-graph  0.4s
      dependency-graph: disallowed edge application -> testkit (normal dependency)
        Cargo.toml dependencies of application may include only: domain
N/A   miri              0.0s  no [[unsafe]] entries in allowlist.toml
...
11 passed, 1 failed, 1 not applicable
```

| Situation | Exit status |
| --------- | ----------- |
| every guardrail passed or is not applicable | 0 |
| at least one guardrail failed | 1 |
| usage error (unknown option, unknown guardrail name) | 2 |

Rules:

- A failing guardrail never stops the run; every selected guardrail reports a status.
- No guardrail is skipped silently: a guardrail that cannot run (missing tool, too old a version,
  no network for advisories) is `FAIL` with the reason and the install or fix command.
- Each finding names the rule and its location (`path:line`, dependency path, or allowlist entry).

## `cargo xtask --help`, `--version`

Exit status 0, usage or version on standard output.
