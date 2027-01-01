# Progress: 088. One key file for secrets

Branch: `088-one-key-file`

- [x] specify — 2027-01-01
- [x] clarify — 2027-01-01: 1 question answered (no command moves old stores)
- [x] spec approved by the user — 2027-01-01
- [x] plan — 2027-01-01
- [x] plan approved by the user — 2027-01-01
- [x] tasks — 2027-01-01: 52 tasks
- [x] analyze — 2027-01-01: nothing critical; 2 high findings (fields without their source, reading rights on Windows without a task) and 5 smaller ones fixed
- [x] implement — 2027-01-01: 52 tasks
- [x] gates verified — 2027-01-01: on macOS, toolchain, fmt, clippy, mobile-android, mobile-ios, dependency-graph, allowlist, source-rules, deny, audit, accessibility, tests, doctests, and coverage passed, and the reference test of the secrets store on the reference machine; Miri does not apply. The code for Windows was only linted; its tests run in CI. The required CI checks run every merge gate on every platform before merge
