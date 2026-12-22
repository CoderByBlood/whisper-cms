# Progress: 024. Extension SDK

Branch: `024-extension-sdk`

- [x] specify — 2026-12-21: spec.md and checklists/requirements.md written
- [x] clarify — 2026-12-21: 3 questions answered (the SDK from the repository until the first release; AssemblyScript as the second language; everything Rust gets, with a `whisper` command for test files)
- [x] spec approved by the user — 2026-12-21
- [x] plan — 2026-12-21: plan.md, research.md (R1–R22), data-model.md, contracts/ (5), quickstart.md; 3 spec changes proposed
- [x] plan approved by the user — 2026-12-21: with the 3 spec changes (applied to spec.md) and the 2 coverage deviations
- [x] tasks — 2026-12-21: 50 tasks in 9 phases; contract tests before each implementation; fakes and conformance suites for `Toolchain` and `PackageFolder`
- [x] analyze — 2026-12-21: 0 critical, 4 high fixed (exit statuses aligned with docs/contributing/observability.md; FR-005 tested in AssemblyScript; FR-008 and FR-012 tested), 1 medium fixed (telemetry tests in their own binaries, catalogue and docs rows), 3 low fixed; rerun clean
- [x] implement — 2026-12-21: T001–T050 done. Found in implementation: `--locked` only when the project has a `Cargo.lock` (R11); the SC-006 test measures the `each` fixture, and the AssemblyScript JSON reader was made faster to meet it (R21)
- [x] gates verified — 2026-12-21: on macOS, `cargo llvm-cov clean --workspace` then `cargo xtask check --except timing benchmarks`: 13 passed (toolchain, fmt, clippy, tests, doctests, coverage 100 %, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri); `sdk_timing` passed in release; diagrams regenerated (`check-diagrams` passes once the new SVGs are committed). The required CI checks run every merge gate on every platform before merge
