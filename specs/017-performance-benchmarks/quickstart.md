# Quickstart: Performance Benchmark Suite

Contracts: [xtask-cli.md](contracts/xtask-cli.md), [benchmark-program.md](contracts/benchmark-program.md).

**Prerequisites**: for sections 2 to 5, Linux with Valgrind 3.22 and a clone that has `main` (the container of the
local gate, with `valgrind` added).

## 1. Times, on any desktop platform (US3)

`cargo xtask benchmarks` prints a time for each benchmark; `cargo xtask benchmarks rendering` for three; a name
that does not exist exits 2 and lists them. On macOS, `--base main` exits 1 and says why, and
`cargo xtask check --only benchmarks` is `N/A`. One benchmark of a built project takes under 2 minutes (SC-004).

## 2. The gate (US1)

1. Commit the suite on a local `main`, and branch: the check passes, all `unchanged`.
2. Make `rebuild_index` check the content twice: it fails, and names the rebuild benchmarks.
3. Change a comment only: it passes.

## 3. Explanations (US2)

Add the entry the failure suggests: it passes and shows the reason. Lower `allow` below the rise, remove the
reason, name a benchmark that does not exist, give it twice: each fails and names the entry. Merge it into the
local `main`, regress again: it fails.

## 4. Adding and removing (US4)

A new benchmark is `new`. Remove one: it fails; with `removed = true` and a reason, it passes.

## 5. Precision (SC-001, SC-002)

1. For each benchmark, the cost measured with twice its rounds is within 1 % of the cost with its rounds; so the
   measure follows the work, and the tests of `compare` show that a rise of 12 % fails for any benchmark.
2. Measure one commit 21 times and compare each with the first: no verdict but `unchanged`.

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, on macOS and in the Linux container.
