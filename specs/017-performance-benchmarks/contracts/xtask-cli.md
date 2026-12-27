# Contract: `cargo xtask` command line (additions)

## `cargo xtask check` — guardrail `benchmarks`

After `timing`. Compares the working tree with the merge base of `HEAD` and `origin/main`, or `main` without
it (research R4).

- **PASS**, with the table below. When `HEAD` is the base and nothing is changed, the costs alone.
- **N/A** except on Linux: "instructions are counted with Valgrind, on Linux only; run it in a Linux container
  or see the check `benchmarks (linux)`". Never PASS there.
- **FAIL** when a verdict fails or a bound does not hold (data-model.md); when the explanations or descriptions are invalid; when a
  benchmark fails or does under 40 million instructions; when the base cannot be found, built, or measured; when
  Valgrind is missing or older than 3.22, with `sudo apt-get install valgrind`.

A base without the benchmark program has no benchmarks: all are new. The temporary folder and its worktree
are removed however the run ends, unless it is killed; the next run prunes what is left.

```text
base 46c2ce6a1f0b
benchmark                   instructions at base        now   change  time at base        now
ingestion/rebuild-index                5,953,511  6,548,900  +10.0 %     310.00 µs  340.00 µs  slower
policy/allowed                            19,045     19,050   +0.0 %       4.10 µs    4.10 µs  unchanged
```

Each bound measured adds a line after the table, such as
`templates/render costs 3.01 times templates/by-hand; at most 4 is allowed`. A failure adds, for each benchmark that
fails, what to do; for a bound that does not hold, how to count it again with `cargo xtask benchmarks --base HEAD`:

```text
ingestion/rebuild-index costs 10.0 % more; at most 5 % is allowed.
See it again, on Linux, with: cargo xtask benchmarks --base 46c2ce6a1f0b ingestion/rebuild-index
If the rise is worth it, add to benchmark-explanations.toml:
  [[explanation]]
  benchmark = "ingestion/rebuild-index"
  allow = 11
  reason = "..."
```

## `cargo xtask benchmarks [--base REV] [NAME...]`

A NAME is a benchmark or a group; without one, all. An unknown one exits 2 and lists them.

- Without `--base`, on every desktop platform: builds the benchmarks, runs them, and prints the time of each.
- With `--base`: the comparison of the guardrail with the commit REV, for the benchmarks named. Exits 1 when it
  fails, and on macOS and Windows, saying why.

## `benchmark-explanations.toml`

```toml
[[explanation]]
benchmark = "rendering/many-links"
allow = 12            # percent; or `removed = true`
reason = "Links are now checked against the address of every translation"
```

## Workflow

Job `benchmarks (linux)` in `.github/workflows/ci.yml`: `ubuntu-latest`, 30 minutes, `contents: read`, checks out
the whole history, installs `valgrind`, and runs `cargo xtask check --only benchmarks`. The `check`
jobs leave `timing` and `benchmarks` out (specs/002-ci-pipeline/contracts/workflows.md). `.github/required-checks.toml` lists it; the repository's owner applies that with
`cargo xtask required-checks apply` once the job has reported.
