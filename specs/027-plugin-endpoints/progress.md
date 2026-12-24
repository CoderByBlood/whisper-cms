# Progress: 027. Plugin endpoints

Branch: `027-plugin-endpoints`

- [x] specify — 2026-12-23: `spec.md` written, with two questions for the user (addresses, and who checks that a sender is real)
- [x] clarify — 2026-12-23: 2 questions answered: WhisperCMS checks who sent a message (1A), and endpoints have one fixed place for each plugin (2A)
- [x] spec approved by the user — 2026-12-23
- [x] plan — 2026-12-23: `plan.md`, `research.md`, `data-model.md`, six contracts, and `quickstart.md`; every row of the Constitution Check holds, with the two known deviations about coverage; five changes to the spec proposed, approved, and applied
- [x] plan approved by the user — 2026-12-23, with its five changes to the spec
- [x] tasks — 2026-12-23: 61 tasks in ten phases, each contract with its tests first
- [x] analyze — 2026-12-23: no critical finding; two of high severity fixed (`Proven` and the names of secrets were needed before the task that made them), and one of medium (FR-020 did not say that refused requests have no events)
- [x] implement — 2026-12-23: all 61 tasks; the guide's way from nothing to a signed call was followed in both languages (503 without the secret, 200, 401 for a changed message, 404 without the grant), and its commands take 5 s in Rust and 2 s in AssemblyScript; how long a person takes to read and type was not measured
- [x] gates verified — 2026-12-23: on macOS, from a clean coverage state: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit, and miri; the feature's five timing tests in a release build; and the benchmarks on Linux against `498e68d`, none slower. The required CI checks run every merge gate on every platform before merge
