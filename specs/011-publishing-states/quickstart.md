# Quickstart: Publishing States and Scheduling

How to check the feature end to end. Contracts: [library-api.md](contracts/library-api.md) and
[whisper-cli.md](contracts/whisper-cli.md).

## Prerequisites

A built workspace (`cargo build`) and a site made by `whisper init`, as in feature 10's quickstart.

## 1. Statuses are validated

Add to the site's repository a post with `status = "scheduled"` and no `date`, commit, and run
`whisper validate`: it reports `missing-setting` on `date`, naming the scheduled post. Add the date
and the commit is valid, whatever the date is.

## 2. Scheduled items appear at their moment

With posts in every status committed, one scheduled for `2026-12-21T09:00`:

```sh
whisper pull && whisper rebuild-index
whisper content list --at 2026-12-21T08:59:59   # the scheduled post is hidden
whisper content list --at 2026-12-21T09:00      # it is visible
whisper content list --format json --at 2026-12-21
```

The first run's last line names `2026-12-21T09:00` as the next change.

## 3. The contract tests

```sh
cargo test -p domain --test it visibility::
cargo test -p application --test it visibility::
cargo test -p adapter-index --test it conformance::
cargo test -p whisper --test it content_list::
cargo test -p whisper --test it index_equivalence::
cargo test --release -p whisper --test it index_timing::
```

## 4. The gates

`cargo llvm-cov clean --workspace && cargo xtask check`, then `cargo make check-diagrams`.
