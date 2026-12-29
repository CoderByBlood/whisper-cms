# Contract: `cargo xtask` command line

The single local command (FR-012, FR-014). `cargo xtask` is a Cargo alias for
`cargo run --package xtask --`.

## `cargo xtask check [--only <guardrail>... | --except <guardrail>...] [--workspace <path>]`

Runs guardrails in this order: `toolchain`, `fmt`, `clippy`, `tests`, `doctests`, `coverage`,
`timing`, `benchmarks`, `mobile-android`, `mobile-ios`, `dependency-graph`, `allowlist`, `source-rules`, `deny`, `audit`,
`miri`, `accessibility` (`benchmarks` since
2026-12-19, feature 17; `accessibility` since 2026-12-25, feature 32).

- `--only <guardrail>` (repeatable): run only the named guardrails. An unknown name is a usage
  error.
- `--except <guardrail>` (repeatable): run every guardrail but these. It cannot be combined with
  `--only`.
- `--workspace <path>`: the workspace to check; defaults to the workspace containing `xtask`.
  Used by tests to check fixture workspaces.

Output, one line per guardrail as it finishes, then a summary:

```text
PASS  toolchain         0.1s
PASS  tests             40.1s
      slowest tests:
          32.5s  testkit::it index_conformance::the_fake_conforms_for_generated_posts
FAIL  dependency-graph  0.4s
      dependency-graph: disallowed edge application -> testkit (normal dependency)
        Cargo.toml dependencies of application may include only: domain
N/A   miri              0.0s  no [[unsafe]] entries that Miri can check in allowlist.toml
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
- `tests` leaves out the timing tests, and `timing` runs only those, in a release build. When either
  passes, it lists its five slowest tests.
- Each finding names the rule and its location (`path:line`, dependency path, or allowlist entry).

## `cargo xtask --help`, `--version`

Exit status 0, usage or version on standard output.
