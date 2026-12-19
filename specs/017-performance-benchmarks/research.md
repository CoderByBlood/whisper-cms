# Research: Performance Benchmark Suite

Measurements were made with a throwaway program in the Linux container of the local gate (Ubuntu
24.04, arm64, Valgrind 3.22), calling the same use cases and adapters as `whisper`.

## R1. What cost is: instructions, counted by Valgrind's Cachegrind

**Decision**: a benchmark's cost is the number of instructions its process executes with its work, less
the number without it, divided by the rounds: `(I(rounds) − I(0)) / rounds`. Both come from
`valgrind --tool=cachegrind --cache-sim=no`, whose `I refs` line counts every thread.

**Rationale**: nothing else running on the machine changes the count. Six runs of each:

| Work | Instructions | Spread |
| ---- | ------------ | ------ |
| rebuild of 500 posts | 2,977 million | 0.011 % |
| 20 renders of a post of 20 sections | 292.8 million | 0.007 % |
| 500 resolutions | 39.2 million | 0.025 % |
| 1,000 policy decisions, with their set-up | 39.5 million | 0.046 % |

Whole-process counts grow with the work: 1, 2, and 50 renders gave 18.6, 33.0, and 724.8 million. The
remaining spread is from hash maps, whose seeds differ per process: mostly up to 20,000 instructions, and
about once in twenty runs of a set-up, 330,000. So a benchmark must do at least 40 million instructions of
work; `rounds` is chosen for that, and the gate refuses one that does less. The spread is then under 1 %
(FR-003), against a tolerance of 5 %.

**Alternatives considered**:
- Time: varies by a tenth and more on a shared runner, so it would miss regressions or invent them.
- Callgrind with `--toggle-collect` on one function: tried, and wrong. It lost track of calls and gave
  50 renders the cost of one.
- Hardware counters (`perf stat`): not offered by GitHub's virtual machines, nor in the container.
- Valgrind's client requests, which start and stop counting: need `unsafe` (Principle XIV).
- `gungraun` (formerly `iai-callgrind`): a library and a runner that must match in version, for what is
  one command and one line of output here. Compares with a stored baseline, not with another commit.
- Criterion and Divan measure time. CodSpeed and Bencher are services outside the repository.

## R2. What instructions do not show

Waiting for a disk or a lock, and cache misses, cost time and few instructions. So the comparison also
shows the time of each benchmark at both commits, for the reader and not for the verdict, and the timing
tests keep their fixed bounds (FR-014). Recorded as TD-32. Many rises each inside the tolerance are not
caught by this gate either; the same fixed bounds are what stops them.

## R3. Where benchmarks live: a test target of `whisper`

**Decision**: `crates/whisper/tests/benchmarks/`, a test target with `harness = false`.

**Rationale**:
- Principle XIII.1 counts benchmarks as tests, and tests live in `tests/` (XVI).
- `whisper` is the composition root: its tests may use every adapter and `testkit`, so no dependency rule
  changes and no crate is added. Nothing of it can ship (FR-015).
- The `tests` guardrail runs each benchmark once, on every platform, as an ordinary test, so its check of
  the result (FR-002) is made there too.

A program of its own is needed because the gate must run one benchmark in a process with a given number
of rounds, at two commits. It answers the questions `cargo nextest` asks a test program.

**Alternatives considered**: a `[[bench]]` in `benches/`: the same, but outside `tests/`. A new crate: would
need a new role in the dependency graph that may use `testkit` and every adapter.

## R4. The base is measured in the same run

**Decision**: the base is the merge base of `HEAD` and `origin/main` (`main` if there is no remote). It is
checked out with `git worktree` in a temporary folder, built, measured, and removed. The change is the
working tree as it is, uncommitted work included.

In CI the job checks out GitHub's merge commit with the whole history, so that the merge base is the tip
of `main` and only the change differs. On `main` itself the base is `HEAD`: nothing to compare, and the
costs are printed.

- The base is built without the `RUSTUP_TOOLCHAIN` that `cargo xtask` sets, so a commit that pins another
  toolchain is built with that one.
- Outside the repository, the base does not inherit `.cargo/config.toml` of the change.
- The folder a commit is built in does not change its cost (measured: same spread as above).

**Alternatives considered**: numbers committed to the repository: every pull request would change them and
conflict, and they differ between processors. Numbers stored by CI: need storage and write access, and are
wrong when the runner image changes.

## R5. One build folder, cleaned between commits

**Decision**: both commits build with `--target-dir target/benchmarks`; before each build,
`cargo clean --release --workspace` removes the workspace's own crates, and the built program is copied out.

**Rationale**: third-party crates are then built once. Without the cleaning the result is wrong, not just
slow: Cargo names the artifacts of both checkouts alike and compares file times, and in the trial it took
the program of one checkout for the other's.

## R6. Explanations

**Decision**: `benchmark-explanations.toml` in the repository root. An entry counts when the base's file
does not hold an equal one (FR-006). Only entries that count are checked for a known benchmark and for
repetition, since old ones may name benchmarks that are gone. Old entries may be deleted at any time.

**Alternatives considered**: a line in the commit message: lost in a squash, and not there before the commit.
A label: not local, not reviewed with the code.

## R7. A guardrail of `cargo xtask check`

**Decision**: the gate is the guardrail `benchmarks`, between `timing` and `mobile`. CI runs
`cargo xtask check --only benchmarks` in a job `benchmarks (linux)` beside the others, and the `check` jobs
leave it out, as with `timing`. On macOS and Windows it is `N/A`, with the reason. `cargo xtask benchmarks`
measures times on every platform, and compares with any commit on Linux (contracts/xtask-cli.md).

Building takes about 45 s per commit on ten cores; measuring all benchmarks at one commit, about a minute.
CI's runner is slower, and its cache of third-party crates is written from `main` (SC-003).

## R8. The sites

Two sites of 500 items, made by rules and not at random, committed with fixed dates: `plain` has posts of
about 3 KB with links; `full` adds taxonomies, a declared type with fields, 50 commits that move items, and
declared redirects. 500 keeps a rebuild under ten seconds in Valgrind while most of the work is still per
item. Sites of 10,000 stay with the timing tests.
