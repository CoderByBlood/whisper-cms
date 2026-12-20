# Progress: 019. Ingress controller with HTTPS and HTTP/2

Branch: `019-ingress-controller`

- [x] specify — 2026-12-19: scope widened at the user's request to encryption, certificates, and HTTP/2; nothing of the first version was committed
- [x] clarify — 2026-12-19: nothing to clarify; the defaults are listed under Assumptions
- [x] spec approved by the user — 2026-12-19: the widened spec, with automatic certificates by one explicit setting, proxies as a stated choice, and HTTP/3, automatic wildcards, and encryption between instances left out
- [x] plan — 2026-12-19: new plan for the widened scope; no deviation; six changes of spec wording
- [x] plan approved by the user — 2026-12-19: including the six spec changes, now in spec.md; renewed the same day with one change: only loopback counts as the same machine
- [x] tasks — 2026-12-19: 51 tasks; finished parts of the first version are restored and reviewed
- [x] analyze — 2026-12-19: no critical finding; two high ones fixed (how a test stands in for another machine, how the authority's adapter is tested alone) and four smaller ones; second pass clean
- [x] implement — 2026-12-19: all 51 tasks; what the design documents say was corrected where the code differs
- [x] gates verified — 2026-12-19: passed locally: the full `cargo xtask check` on macOS and in the Linux container (format, clippy, tests, doctests, 100 % coverage, timing, mobile, dependency graph, allowlist, source rules, deny, audit; benchmarks on Linux), and clippy for Windows; Miri does not apply; the tests for Windows run in CI only; the required CI checks enforce the gates on every platform before merge

## First version

The spec and plan of an ingress controller without encryption were approved, and it was built, on 2026-12-19. The user then rejected its
scope, as it left visitors unprotected without a proxy. The work was set aside in a local Git stash (commit `3996fd6d`) to be reviewed against the new plan,
which may reuse what still fits.
