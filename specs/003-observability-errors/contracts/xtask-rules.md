# Contract: `xtask` Changes

## Source rules

Two rules join `source-rules` in `cargo xtask check` (rules and scope in data-model.md and
research R11). Each finding uses the existing format, with the rule name, `path:line`, and a
message ending in `see docs/contributing/observability.md`.

```rust
// crates/xtask/src/source_rules.rs — existing entry point, unchanged signature
pub fn source_rule_findings(sources: &[SourceFile], config_files: &[ConfigFile]) -> Vec<Finding>;
// crates/xtask/src/workspace.rs — new
impl SourceFile { pub fn is_library_code(&self) -> bool; }
```

`is_library_code` is true for a `.rs` file under `crates/<name>/src/` when `<name>` is not `xtask`
and the path in the crate is neither `src/main.rs` nor under `src/bin/`.

Tests (`crates/xtask/tests/it/source_rules.rs`, extended), at least two forms each (SC-004):

- `untyped-error`: `use anyhow::Result;`, `fn f() -> anyhow::Result<()>`, `eyre::Report`,
  `Box<dyn std::error::Error>`, `Box<dyn Error + Send + Sync>` in a library file are findings with
  the right line; the same in `src/main.rs`, `src/bin/x.rs`, `tests/`, and `crates/xtask/src/` are
  not; `thiserror::Error` is not.
- `direct-print`: `println!`, `eprintln!`, `print!`, `eprint!`, `dbg!` in a library file are
  findings; the same in `src/main.rs`, `tests/`, and `xtask` are not; `writeln!` is not.

## Banned core crates

`Category` gains `TelemetryBackend` (`telemetry-backend`); `Category::ALL` lists it.
`banned-core-crates.toml` gains the four entries in data-model.md.

Tests (`crates/xtask/tests/it/dependency_graph.rs`, extended): the category parses; a fixture where
`application` depends on `tracing-subscriber` is a finding naming the category.
