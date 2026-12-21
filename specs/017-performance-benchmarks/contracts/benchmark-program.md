# Contract: the benchmark program

Test target `benchmarks` of `whisper`. The gate runs the program of the base too, so this contract only
grows: an option is never removed or given another meaning.

| Arguments | Effect |
| --------- | ------ |
| `--list --format terse` | `<name>: test` per benchmark, then per test of this contract (`contract/...`); with `--ignored`, nothing |
| none, or `[FILTER...]` with any of `--exact`, `--nocapture` | prepares a temporary folder, runs, a benchmark for one round, what is listed by a name that holds a filter, or is one with `--exact`, and prints `ok` or the failure; filters that name none are no error, since a test runner gives them to every program |
| `--describe` | JSON: `[{"name", "rounds", "tolerance"?: {"percent", "reason"}, "at_most"?: {"times", "of"}}]` |
| `--prepare DIR` | makes the sites and their indexes in DIR; a benchmark's later runs read them |
| `--work DIR NAME ROUNDS` | sets up, does the work ROUNDS times (0 is allowed), prints nothing |
| `--time DIR [NAME...]` | JSON: `[{"name", "nanoseconds"}]`, per round, the median of five |

Exit 0 on success; 1 with a message on standard error when a benchmark fails or gives a wrong result; 2 for an
unknown benchmark or argument. Same DIR, name, and rounds: the same work.

## Adding a benchmark

Write its function in the file of its group and add an entry to that file's list: its `name`, its `rounds`,
enough for 40 million instructions (the gate says how many it does), the `site` it reads, if any, and its
`work`, which sets up, then gives `timed` the part that counts and checks its result. A new group is a new
file and one line in `main.rs`. Neither `xtask` nor CI changes (FR-012).
