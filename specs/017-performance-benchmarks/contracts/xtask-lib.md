# Contract: `xtask` library (additions)

Pure functions, then one function that runs tools through `ToolRunner`.

| Item | Behavior and errors |
| ---- | ------------------- |
| `GuardrailName::Benchmarks` | `benchmarks`; after `Timing` |
| `BenchmarkDescription`, `Tolerance`, `Measurement`, `Explanation`, `Verdict`, `Comparison` | data-model.md |
| `parse_descriptions(json) -> Result<Vec<BenchmarkDescription>, String>` | every rule of data-model.md; the error names the benchmark |
| `parse_explanations(toml) -> Result<Vec<Explanation>, String>` | empty text is no entries; the error names the entry and its key |
| `new_explanations(now, base) -> Vec<Explanation>` | entries of `now` without an equal in `base` |
| `instructions(valgrind_output) -> Option<u64>` | the count of the `I refs` line, with or without separators |
| `compare(commit, base, now, descriptions, explanations) -> Result<Comparison, Vec<String>>` | the verdicts, or the costs alone without a base commit; the errors are explanations that do not fit |
| `Comparison::{passed, verdicts, render}` | contracts/xtask-cli.md |
| `benchmarks_guardrail(root, os, runner) -> Outcome` | the guardrail of contracts/xtask-cli.md |
| `benchmarks_command(root, base, names, os, runner) -> Result<String, BenchmarksError>` | `cargo xtask benchmarks`; the error tells a usage error (exit 2) from a failure (exit 1) |

`os` is the operating system's name, as `std::env::consts::OS` gives it, so that each platform's answer is tested
on all.
