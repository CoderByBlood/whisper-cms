# WhisperCMS Engineering Standards

The constitution (`.specify/memory/constitution.md`) states the rules. This document names the
tools, lints, and configuration that enforce them. When the two disagree, the constitution wins.

Changing this document needs no constitutional amendment, only a reviewed pull request. A change
MUST NOT stop enforcing any MUST rule of the constitution: replacing a tool with one that checks the
same rule is fine, dropping the check is not. Decisions recorded here are explained in
[arc42 section 09](../arc42/09_architecture_decisions.md).

## Toolchain (AD-034)

- `rust-toolchain.toml` pins one specific stable Rust release, currently 1.100.1, with the
  `rustfmt`, `clippy`, and `llvm-tools-preview` components, and the mobile targets the
  admin-client crates must build for: `aarch64-linux-android`, `x86_64-linux-android`,
  `aarch64-apple-ios`, `aarch64-apple-ios-sim`, and `x86_64-apple-ios` (iPadOS uses the iOS
  targets). It also pins `wasm32-unknown-unknown`, the target of plugins built with the Rust SDK
  (specs/024-extension-sdk research R2). rustup installs them automatically with the toolchain.
- Edition 2024. The minimum supported Rust version (`rust-version` in the workspace manifest)
  equals the pinned release.
- The pin changes only in its own pull request, which passes every merge gate on the new release.
- Release builds compile each crate as one unit (`codegen-units = 1`): the program has a sixth less code, nearly
  all of which is in memory while it runs. On Linux an idle server takes 5 MB less, for 5 % more build time.
- A pinned nightly is used only for tools that need it: Miri runs on the dated nightly named by
  `miri-toolchain` in `[workspace.metadata.xtask]` of the root `Cargo.toml`, currently
  `nightly-2026-12-14`. The product is never built with nightly. Install it, only when
  `allowlist.toml` has an `[[unsafe]]` entry, with
  `rustup toolchain install nightly-2026-12-14 --component miri`.
- Guardrail tools and their minimum versions, which `cargo xtask check` verifies before running
  them: `cargo-nextest` 0.9.100, `cargo-llvm-cov` 0.9, `cargo-deny` 0.22, and `cargo-audit` 0.23.
  Install them with
  `cargo install --locked cargo-nextest cargo-llvm-cov cargo-deny cargo-audit`. CI installs exact
  versions: `cargo-nextest` 0.9.111, `cargo-llvm-cov` 0.9.4, `cargo-deny` 0.22.3, `cargo-audit` 0.23.0, and, for the weekly
  mutation run, `cargo-mutants` 27.1.0.
- The **default theme** is the starter of themes, built: `crates/whisper/default-theme/` is generated, so never edit it
  (AD-132). After a change of the AssemblyScript starter (`crates/whisper/starters/{theme,assemblyscript-theme}/`), of the
  SDK in `sdk/assemblyscript/assembly/`, or of how `whisper extension build` writes a package, run `cargo xtask default-theme
  build`. When it says that files were written, the project's owner signs the list with the command that it prints. Tests
  fail until both are done, and refuse a key whose comment is `throwaway`, which serves while a change is not finished.
  A new file of the theme also gets a line in `starter.rs` of `application`, and in `new.rs` and `embedded.rs` of
  `whisper`, and needs an empty file in the package before the first build, as the program that builds it holds it.
- Tools of the guardrail `accessibility`, never part of WhisperCMS (specs/032-default-theme research R14): one named
  build of Chromium, and `axe-core` 4.14.1, exact in the same lock file as AssemblyScript. Nobody installs them: the
  first run fetches Chromium with `curl`, checks its SHA-256, and unpacks it with `unzip` to
  `~/Library/Caches/whispercms-dev/chromium/<build>/` on macOS or `~/.cache/whispercms-dev/chromium/<build>/` on Linux
  (or in `XDG_CACHE_HOME`). It stays there for every branch and feature, and can be deleted at any time. The Chromium
  project has no build for Linux on ARM: install one there, for example with `apt-get install chromium`, and name its
  program in `WHISPER_CHROMIUM`, which wins on every system. To change the build, set `CHROMIUM_BUILD` in
  `crates/xtask/src/chromium.rs` and the SHA-256 of its three archives.
- Tools of the extension SDKs' build, never part of WhisperCMS (specs/024-extension-sdk research R19): Node.js 24 or later
  with npm, which runs the AssemblyScript compiler, and AssemblyScript `0.28.21` with the Binaryen it installs, exact in
  the lock file of `crates/whisper/tests/fixtures/sdk/assemblyscript/`. CI installs Node.js 24 with `actions/setup-node`.
  The `toolchain` guardrail checks for Node.js when `sdk/assemblyscript/` exists, and for the `wasm32-unknown-unknown`
  target when `rust-toolchain.toml` pins it.

## Local check

`cargo xtask check` runs every guardrail below and reports each as `PASS`, `FAIL`, or `N/A`:
`toolchain`, `fmt`, `clippy`, `tests`, `doctests`, `coverage`, `performance`, `benchmarks`, `mobile-android`, `mobile-ios`,
`dependency-graph`, `allowlist`, `source-rules`, `deny`, `audit`, `miri`, and `accessibility`. It runs all of them even when one fails,
and exits with status 1 if any failed. `--only <guardrail>...` runs a subset. CI calls the same
command, so local and CI results agree. The `xtask` crate implements it
(`specs/001-workspace-guardrails/contracts/`, `specs/002-ci-pipeline/contracts/`,
`specs/017-performance-benchmarks/contracts/`).

Before a feature's pull request is pushed, run the fast local checks on your own machine:
`cargo llvm-cov clean --workspace`, then `cargo xtask check --except performance benchmarks`, and by
name, in a release build, the functional and performance tests that the change adds or changes there. Together
they take about ten minutes. Run its new or changed reference tests with `cargo xtask reference NAME`; without a
reference machine, say so in the pull request, and a maintainer runs them. The
whole performance suite, the benchmarks, and the other platforms are left to CI, whose
required checks run every merge gate in parallel and decide whether the pull request merges
(*Continuous integration*). Run any of them locally only to find the cause of a failure in CI, or
when a change could affect memory on a platform whose performance CI does not check.

- `accessibility` has a test of `whisper` write every page of the default theme's two test sites, and Chromium without
  a window show each at 320 and 1,280 pixels, in light and in dark. `axe-core` checks each view against WCAG 2.2, levels
  A and AA, and none may be wider than its screen. One more page is wrong on purpose, and the guardrail fails unless
  that is found. It takes seconds after the build, applies on macOS and Linux, and is not applicable on Windows. What it
  cannot judge, such as reading order and use with a screen reader, is checked by hand.
- `mobile-android` and `mobile-ios` build the library of each crate in `admin-client-crates` (`[workspace.metadata.xtask]`
  in the root `Cargo.toml`, currently `domain`, `application`, `adapter-config`, `adapter-secrets`, `adapter-signing`,
  `adapter-index`, `adapter-markup`, `adapter-wasm`, `adapter-sandbox`, and `adapter-templates`) for every Android
  and every iOS target pinned in `rust-toolchain.toml`; other pinned targets, such as `wasm32-unknown-unknown`, are not mobile platforms. Libraries are not linked, so no Android or Apple SDK is needed and both
  run on every desktop platform. `adapter-policy` is not in the list yet: whether `cedar-policy`
  builds for every mobile target is checked by feature 41, which adds it (TD-15).
  `adapter-secrets` builds for Android, but has no platform key source there; feature 88 makes a
  key file the way on every system (TD-16).
- `tests` needs the programs `git` and `ssh-keygen` (OpenSSH 8.1 or later), with which publishers sign extension
  packages; macOS, Windows, and most Linux distributions have both.
- `tests`, `performance`, `cargo xtask reference`, and `cargo xtask mutants` first run `npm ci` in `crates/whisper/tests/fixtures/sdk/assemblyscript/`, which installs the
  AssemblyScript compiler for the SDK's fixtures, so no test pays for it; the tests build the fixture plugins themselves.
  `audit` also runs `npm audit --audit-level=low` there.
- `benchmarks` compares what the benchmarks cost with the commit the branch started from (below). It
  runs on Linux with Valgrind 3.22 or later (`sudo apt-get install valgrind`) and is not applicable on
  macOS and Windows, where a Linux container or CI answers it.
- `miri` runs the tests of each crate with an `[[unsafe]]` allowlist entry under Miri on the
  pinned nightly; it is not applicable while there are none. An entry whose module Miri cannot check, as it
  calls a C library or is compiled for WebAssembly only, says why in `no_miri`. A crate of which each entry does is left out, and the report names it.
- `source-rules` also requires every `uses:` in `.github/workflows/*.yml` and
  `.github/actions/**/action.yml` to name a full 40-character commit (`pinned-action`).
- `source-rules` also enforces the conventions of [observability.md](observability.md) in library
  code (any `src/` file outside `src/main.rs`, `src/bin/`, and `xtask`): no untyped catch-all
  errors such as `anyhow` or `Box<dyn Error>` (`untyped-error`), and no `print!`, `println!`,
  `eprint!`, `eprintln!`, or `dbg!` (`direct-print`).

## Workspace layout (AD-035)

| Crate | Role | May depend on |
| ----- | ---- | ------------- |
| `domain` | Entities, value objects, domain rules | No workspace crate |
| `application` | Use cases and port traits | `domain` |
| `adapter-*` | One external concern each | `domain`, `application` |
| Binaries | Composition roots | `domain`, `application`, `adapter-*` |
| `testkit` | Port fakes and conformance suites | `domain`, `application` |
| `xtask` | Development tooling (`cargo xtask check`), outside the circles | No workspace crate |
| `whispercms`, `whispercms-test` (`crates/sdk`, `crates/sdk-test`) | The guest SDK for Rust plugins and its test library, outside the circles: they run inside plugins and authors' tests, never in WhisperCMS | No workspace crate, `testkit` included; no workspace crate may depend on them |

`testkit` is a dev-dependency only: any crate MAY list it under `[dev-dependencies]`, and no crate
MAY list it under `[dependencies]` or `[build-dependencies]`. No crate MAY depend on `xtask`.
Dev-dependencies may use a crate's normal set plus `testkit`. The `dependency-graph` guardrail
enforces the table above. Because no adapter may depend on another, an extension host (an
adapter) can never reach `adapter-secrets`: only a binary composes the two, which is how secrets
stay out of extensions' reach (feature 06, FR-016).

- Fakes live in `crates/testkit/src/fakes/<port>.rs`; each implements one port trait in memory.
- A conformance suite lives in `crates/testkit/src/conformance/<port>.rs` as public functions
  that take a factory for the implementation under test and assert the port's documented
  contract. Each adapter's `tests/` directory calls the suite for the ports it implements.
- `crates/testkit/tests/` runs every suite against its fake, which also gives `testkit` its own
  coverage.
- Each crate's integration tests are one test binary, `tests/it/main.rs`, with one module per
  former test file and the shared helpers in `tests/it/support/` declared once in `main.rs`. Every
  `tests/*.rs` file would otherwise be a binary of its own, compiled and linked against every
  dependency, which is most of the time CI spends on Windows. Fixture folders stay in
  `tests/fixtures/`. The exception is a test that captures telemetry with
  `testkit::telemetry::capture`: it stays a binary of its own (`tests/<name>.rs`), because tracing
  caches per process whether a call site is wanted, and tests running at the same time without a
  subscriber would race with the capture. Run one module's tests with `cargo test -p <crate> --test it <module>::`.
- **Types of tests** (constitution, *Types of tests*; AD-190). Most tests are functional and need no
  special name. A test that needs a release build is in a module named after its type, `functional`,
  `performance`, or `reference`, or `<subject>_` and one of them, by which `.config/nextest.toml` selects it:

  | Type | Checks | Runs |
  | ---- | ------ | ---- |
  | functional | behaviour, such as that of a million random cases | before a merge, with `cargo xtask check --only performance` |
  | performance | what does not depend on the machine's speed: memory, disk space, instructions | the same; `benchmarks` too |
  | reference | clock time, and what else depends on the machine | on the reference machine, after every merge, with `cargo xtask reference` |

  - The `performance` guardrail runs the first two in a release build, one at a time; the
    `tests` guardrail leaves them out, because they are slow in an instrumented debug build. So they give no
    coverage: code they reach needs an ordinary contract test too. CI runs them on Linux only; on macOS and
    Windows, run them on demand. For them, the merge gate that all tests pass on every supported platform
    means the CI run on Linux; every other test runs in CI on each platform.
  - Only the test binaries named `it` are built for them, so they live in those. In crates with many tests,
    `main.rs` puts each module that none of them uses under `cfg(debug_assertions)`, so that a release build leaves
    it out: building them all took longer than the tests. A new ordinary module gets the attribute too, unless one
    of them uses it. `crates/xtask/tests/it/check.rs` checks that none is in another binary or is left out.
  - No test has code against noise: no second try, no median of several runs, and no allowance for a slow machine.
- **Reference tests** hold the time bounds of the specifications, on the *Reference machine* (below).
  - One whose site has visitors keeps them on the computer that runs it, never on the machine itself, and is
    marked `#[ignore]` with that reason. It uses `Machine`, `Visitor`, and `Clock` of the test support of
    `whisper`. A time is from the last packet of a request to the first of its answer, at the machine's own connection.
  - Every other one runs on the machine itself.
- **Benchmarks** (AD-063) guard the hot paths: building the index, bringing it to a new commit (`ingestion/update`), finding what an address names,
  rendering, policy decisions, and checking an extension's package. They are the test target `benchmarks` of `whisper`
  (`crates/whisper/tests/benchmarks/`), so the `tests` guardrail runs each once, in a debug build, and
  a broken one fails there. The `benchmarks` guardrail builds them in release at the working tree and at
  the merge base with `main`, and counts the instructions of each with Valgrind, which gives the same
  number on a busy machine as on an idle one: so it counts four benchmarks at a time, and takes their
  times one after the other. No numbers are kept in the repository.
  - A benchmark fails when it takes over 5 % more instructions than at the base. One whose cost varies
    for a good reason may state another tolerance, with that reason, of at most 10 %.
  - A benchmark may also state a bound: at most so many times the instructions of another benchmark of
    the same run, such as `templates/render` at 4× `templates/by-hand`. It fails when the bound does not
    hold, whatever the base costs.
  - A rise that is worth it is explained by an entry in `benchmark-explanations.toml`, which the failure
    prints ready to fill in. Only entries the change itself adds count, so the reviewer sees each; the
    ones already merged may be deleted. Removing a benchmark needs an entry too.
  - `cargo xtask benchmarks [NAME...]` prints times on any desktop platform, for a benchmark or a group
    such as `rendering`; with `--base <commit>`, on Linux, it prints the comparison.
  - A feature that adds a hot path adds its benchmark: a function in the file of its group and a line in
    that file's list, following `specs/017-performance-benchmarks/contracts/benchmark-program.md`. It must
    check its result and do at least 40 million instructions of work in its rounds.
  - Instructions do not show waiting, cache misses, or the disk (TD-32); the reference tests hold the time
    bounds of the specifications.
- **An ordinary test must stay quick.** `tests` prints the slowest tests of every run (`performance` also
  prints what its tests measured), and
  `.config/nextest.toml` stops and fails one that runs for two minutes on any platform. Make such a
  test smaller, or move it to a module of its type if it needs a release build; don't raise the limit. Tests that would
  wait for each other, such as those that compile the SDK's fixtures, are in a test group there, so that
  waiting does not count as their time. Windows
  runs the suite two to three times slower than Linux, so check its CI log when adding a heavy test.
- `crates/xtask/tests/it/doc_links.rs` checks every link between documents, its heading too, and every
  `docs/…` path that a document or the code names. When a document moves, it lists what still names the old
  place.
- `cargo nextest` runs each test in a process of its own, so tests share nothing in memory; a test
  that uses something outside the process, such as a key store entry, must use a name of its own.
- Build settings for speed: the `dev` profile, which tests use, keeps only line tables for debug
  information (file and line in panics, no full debug info to link) and none for libraries (AD-165), and Windows links with
  `rust-lld` (`.cargo/config.toml`). A Dev Drive for the Windows CI job was tried and made every
  step slower: a disk image on the runner is slower than the runner's own disk.

## Lints (AD-036)

The workspace manifest declares the lint table, and every crate inherits it with
`[lints] workspace = true`, except a crate with an `[[unsafe]]` allowlist entry: an inherited
`forbid` cannot be lowered, so such a crate copies the table into its own `[lints]` with
`unsafe_code = "deny"` and every other lint unchanged (today `crates/sdk` and `crates/whisper`).

| Lint | Level | Rule |
| ---- | ----- | ---- |
| `unsafe_code` | `forbid` (`deny` in allowlisted crates only) | XIV.3 |
| `unsafe_op_in_unsafe_fn` | `deny` | XIV.3 |
| `missing_docs` | `deny` | XV.7 |
| `clippy::all`, `clippy::pedantic` | `deny` (priority −1) | XV.1 |
| `clippy::allow_attributes`, `clippy::allow_attributes_without_reason` | `deny` | XV.1: exceptions use `#[expect(lint, reason = "...")]`, never `#[allow]` |
| `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` | `deny` | XV.5 |
| `clippy::unreachable`, `clippy::todo`, `clippy::unimplemented` | `deny` | XV.5 |
| `clippy::indexing_slicing` | `deny` | XV.5 |
| `clippy::undocumented_unsafe_blocks`, `clippy::missing_safety_doc` | `deny` | XIV.4 |
| `warnings` | `deny` | a warning-free build (feature 01, US1) |

`clippy.toml` also lists `WhisperCMS` in `doc-valid-idents`, so the project's name needs no
backticks in documentation.

Test code: `clippy.toml` sets `allow-unwrap-in-tests`, `allow-expect-in-tests`,
`allow-panic-in-tests`, and `allow-indexing-slicing-in-tests` to `true`, because a failed
assertion is how a test reports failure. These cover `#[test]` functions. Helper functions in
`tests/` and the conformance suites in `testkit` are not `#[test]` functions, so they use
`assert!`-family macros or return `Result` instead of `unwrap`. Every other lint applies to test
code unchanged.

## Allowlists (AD-037)

`allowlist.toml` in the repository root lists every reviewed `dyn` and `unsafe` use:

```toml
[[dyn]]
path = "crates/adapter-http/src/router.rs"   # file containing the use, `/` separators
trait_object = "dyn Handler + Send"           # the trait-object type; whitespace is ignored
reason = "Handlers are chosen per route at runtime"
plan = "specs/018-server-runtime/plan.md"     # plan that approved it

[[unsafe]]
crate = "adapter-example"
module = "ffi"
reason = "Platform API reachable only through FFI"
plan = "specs/0NN-short-name/plan.md"
```

The `allowlist` guardrail of `cargo xtask check` fails on any `dyn` or `unsafe` not listed, on any
entry that no longer matches the code, and on an entry with a missing field or a `plan` that does
not exist. Matching rules: `specs/001-workspace-guardrails/contracts/allowlist-format.md`. Only
crates with an `[[unsafe]]` entry may lower `unsafe_code` from `forbid` to `deny`.

## Dependency policy (AD-038)

`cargo-deny` (`deny.toml`) and `cargo-audit` run on every pull request.

- **Advisories:** any known vulnerability or unmaintained crate fails the check, unless it is
  ignored with a reason and an expiry date.
- **Licences:** allowed are MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause,
  BSD-3-Clause, ISC, Zlib, Unicode-3.0, and MPL-2.0. MPL-2.0 crates are used unmodified; a change
  to an MPL-2.0 file must be published under MPL-2.0. Adding a licence needs a pull request that
  changes this list. A licence accepted for one crate only is a `deny.toml` exception, listed here:
  `webpki-root-certs` (CDLA-Permissive-2.0), Mozilla's root certificate data, used by
  `rustls-platform-verifier` where a platform has no usable trust store; and `finl_unicode`
  (Unicode-DFS-2016), Unicode's character data, used by `comrak`.
- **Bans:** wildcard versions and git dependencies from unreviewed sources are denied. Duplicate
  versions are denied except for reviewed `skip` entries with a reason. The current skips are
  `syn` 2, used by `prost-derive` next to the workspace's `syn` 3; the `windows-sys` and
  `windows-link` releases that the exporter's HTTP stack uses next to the ones `clap` uses; the
  `parking_lot` 0.12 and `hashbrown` 0.16 families that parts of `gix` use next to its newer ones;
  `rand_core` 0.9 and `getrandom` 0.3, which `opentelemetry_sdk` uses next to the 0.10 and 0.4
  generation of `gix` and `proptest`; `hashbrown` 0.14, under `gix`'s temporary-file registry;
  `windows-link` 0.100, under `rustls-platform-verifier`'s Android path; `base64` 0.22, under
  `instant-acme`; `synstructure` 0.13, under `x509-parser`; `untrusted` 0.7, under `aws-lc-rs`; and `itertools` 0.14
  and `windows-sys` 0.59, under `tantivy`; `hashbrown` 0.15 and `foldhash` 0.1, under the parser
  generator that builds `cedar-policy`; `unicode-width` 0.1, under its `miette`; and `zruntime` 0.2, under `secret-service`,
  next to the one of the repaired `zbus`.
- **Crate placement:** the `dependency-graph` guardrail fails if `domain` or `application`
  depends, directly or transitively, through normal or build dependencies, on an I/O,
  async-runtime, framework, storage-engine, Git, WebAssembly-runtime, or telemetry-backend crate,
  and names the path. The list is `crates/xtask/banned-core-crates.toml`; its
  `telemetry-backend` category holds `tracing-subscriber`, `opentelemetry_sdk`,
  `opentelemetry-otlp`, and `tracing-opentelemetry`, which only `adapter-telemetry` uses, but for
  `tracing-subscriber`, with which `testkit` and tests also read what was logged; its
  `policy-engine` category holds `cedar-policy`, which only `adapter-policy` uses; its `markup`
  category holds the Markdown and HTML libraries, which only `adapter-markup` uses; its
  `model-client` category holds clients and engines for AI models.
- **No model on the request path (Principle VI, AD-067):** `crates/xtask/request-path.toml` names the
  crates a request runs through, the modules where its code starts, and the reserved places of the
  model gateway, `application::models` and `adapter-models`. The `dependency-graph` guardrail fails
  if such a crate reaches a `model-client` crate or the gateway's; the `source-rules` guardrail
  follows imports and paths from `application::serving`, `adapter-http`, and `adapter-cache` through
  the workspace's modules, and fails if they lead to the gateway's module. Each finding names the
  way there. A crate or module the file names and the workspace lacks is a finding too.
- **Telemetry and errors:** `tracing` (the instrumentation facade) and `thiserror` (typed errors)
  may be used by any crate except that `domain` stays free of `tracing`. The OpenTelemetry crates
  are pinned to one minor release together, with OTLP over HTTP through a blocking `reqwest`
  client; `https` collectors are refused (TD-14), although `reqwest`'s rustls stack is now in the
  tree for Git. `testkit`'s test collector is the only
  crate that depends on `opentelemetry-proto` and `prost` directly. Conventions for using them are in [observability.md](observability.md).
- **Configuration and Git:** `domain` uses `url` (base and repository addresses), `jiff` with its
  bundled time zone database (so every platform accepts the same names), and `sha2` (the
  configuration fingerprint); `domain` also uses `serde_json`, for the JSON that themes and the host
  exchange (specs/025-theme-runtime); `application` uses `strsim` for "did you mean" suggestions. Only
  `adapter-config` parses TOML (`toml`), and only `adapter-git` uses Git in the program (`gix`,
  default features off, with `sha1`, `parallel`, `index`, `credentials`, and the blocking network client over
  `reqwest` with rustls, `aws-lc-rs`, and the platform's trust store), so the file format and the
  Git library stay replaceable. `testkit` uses `gix` too, to write the commits of fixtures without
  starting `git` four times for each, which is slow on Windows; a test holds them equal to those that
  `git` makes. `adapter-git` also uses `reqwest` directly, to trust one extra root certificate. `testkit`'s HTTPS Git server uses `rustls` and `rcgen` (default
  features off, with `aws_lc_rs` and `pem`), and runs Git's own `git http-backend`. The rules for the
  files themselves are in [configuration.md](../guide/configuration.md).
- **Policy:** only `adapter-policy` uses Cedar (`cedar-policy`, default features off, so its
  extension functions and partial evaluation are out; `miette` reads the positions of its
  errors), so the policy engine stays replaceable behind the `PolicyEngine` port. The policy files
  and how Cedar evaluates them are in [policy.md](../guide/policy.md).
- **Signatures:** only `adapter-signing` verifies signatures, of commits and of extension packages (`ssh-key`, with only the key types
  that are accepted), so RSA code is not in the tree (TD-19); `domain` uses `base64ct` to read public
  keys, and `testkit` uses `ssh-key` to sign fixture commits.
- **Extension packages:** only `adapter-wasm` checks WebAssembly, with `wasmparser` (default features off, with `std`,
  `validate`, `features`, and `simd`, so that it can name the vector instructions that it refuses), which checks modules
  and cannot run them; it is banned from the core. `adapter-toolchain` also uses it, only to read the exports and the SDK's
  section of a module it has built. What bounds
  the work and memory of a check is counted before it is done, never timed, so every platform refuses the same
  packages (AD-076): keep it so when `wasmparser` is updated, and run `extension_reference` and `extension_performance`.
  `domain` reads versions with `semver`.
- **Extension sandbox:** only `adapter-sandbox` runs WebAssembly, with `wasmi` (default features off; without `simd`, where
  its latest flaw was); it is banned from the core. The tests of `whisper` also have it, as a dev-dependency only, to run the
  SDK's parity plugins with imports of their own (specs/024-extension-sdk FR-005). **These versions move together:** `wasmparser` is the version that
  `wasmi` uses, so that what is checked is what is run, and `wasm-smith` and `wat`, which only `testkit` uses, belong to the same
  release; `cargo deny` fails on a second version. An update of `wasmi` can change the units that work is counted in: the
  fixed results in the tests of `adapter-sandbox` show it, and then it is a change of the host interface. The functions that extensions can
  call are in `HostInterface` in `domain`; each needs a capability, a hostile test for each argument, and its row in
  [extensions.md](../guide/extensions.md) (AD-077 to AD-080).
- **Secrets:** `domain` uses `zeroize` so that values and keys are wiped when dropped. Only
  `adapter-secrets` encrypts (`chacha20poly1305`, default features off, with `alloc`,
  `getrandom`, and `zeroize`) and reaches the platform credential stores: `security-framework` on Apple
  platforms, `keyring-core` with `windows-native-keyring-store` on Windows (always through an
  explicit store, never the global default), and `secret-service` with `crypto-rust` on Linux.
  `whisper` uses `rpassword` to read a value at a prompt without echo; its tests use
  `portable-pty` (dev-dependency only) to give that prompt a terminal on every platform. The store
  and its keys are described in [secrets.md](../guide/secrets.md).
- **Content:** only `adapter-config` reads YAML (`saphyr-parser`, used as an event parser with
  anchors, aliases, tags, and merges refused), so no YAML value is ever expanded or guessed; its
  `arraydeque` dependency is an approved exception to the maintenance rule (TD-22). `domain` uses
  `unicode-normalization` to keep slugs and content paths in composed form. The content format is in
  [content.md](../guide/content.md).
- **Content index:** only `adapter-index` uses its engine (`tantivy`, a pure-Rust search
  library, with only the features `mmap` and `lz4-compression`; AD-118), so the engine stays
  replaceable behind the `IndexStore` port; it is on the `storage-engine` list of
  `banned-core-crates.toml`. The index is derived: a rebuild replaces it in one commit, and an update, which must give the same
  records, changes it in one (AD-160). `random_updates` compares the two after each of many random commits. Its version
  comes with the format of its files, so raise `INDEX_SCHEMA_VERSION` when an update changes that.
- **Words of a search:** only the module `search::rules` of `domain` uses `frostem`, the published Snowball rules for the
  forms of words (AD-120). It is pinned to one exact version (`=`), because an index and a search must have the same stems: when
  the checksum in the tests of `domain` differs after an update, raise `INDEX_SCHEMA_VERSION`. Its one publisher is an approved
  exception to the maintenance rule (TD-55). `icu_locale_core` checks the codes of languages. The lists of very common words
  in `crates/domain/src/search/common/` have their origin and licence beside them.
- **Web server:** only `adapter-http` serves with `hyper` (features `http1`, `http2`, and `server`) and `hyper-util`
  (`tokio`), which stay banned from the core with `tokio` (AD-065). `gix` is built with its `parallel` feature, so that
  requests on several threads can read one repository.
- **Ingress controller:** the code of `adapter-http` that answers takes only the type `Admitted`, whose fields are
  private to the module `ingress`, so no route can be reached around the checks (AD-068). Keep it so: nothing
  outside that module may read a raw request.
- **Encryption:** only `adapter-http` encrypts for visitors (`rustls` through `tokio-rustls`, with `aws-lc-rs`), and
  only `adapter-acme` speaks to certificate authorities (`instant-acme`); all three are banned from the core
  (AD-070 to AD-072). Versions and methods are those `rustls` offers by default: never add one. A site may be
  served in plain text only through `ServingWay` and `Listening`, which have no case for everyone. When the
  handshake, the limits of HTTP/2, or their libraries change, run `testssl.sh`, `h2spec`, and Pebble again as
  `specs/019-ingress-controller/quickstart.md` says: they are programs from outside, and no gate. `h2` is a
  dependency of tests only.
- **Calls to other servers:** only `adapter-outbound` calls services for plugins, with `hyper` (`client`), `tokio-rustls`, and
  `rustls-platform-verifier` (AD-110). Keep its steps: nothing may look a name up again, follow a redirect, or repeat between the check of an address and the
  connection to it, so never replace them by a client that does. `adapter-acme` uses `hyper-util` and `hyper-rustls` only to ask through a proxy. Both read the
  proxy with the matcher of `hyper-util`; `Tunnel` tells its failures only by their text, so its tests must pass when that library is updated.
- **Content rendering:** only `adapter-markup` reads Markdown (`comrak`, default features off) and
  HTML (`ammonia`, the sanitizer, and `html5ever`, the browser-grade parser it is built on), so both
  stay replaceable behind the `ContentMarkup` port. `ammonia` always runs last, and no other code
  decides what is safe. Approved exceptions to the maintenance rule (TD-30): `comrak` and `ammonia`
  have one principal maintainer each, and `entities` (build time only), `caseless`, and `maplit`
  below them are finished crates that no longer see releases. It also reads the width and height of pictures, from
  their first bytes and behind the port `PictureReader`, with `imagesize` (default features off, only the formats that
  browsers show); its single owner is an approved exception too (2026-12-26). Permitted HTML is in
  [content.md](../guide/content.md).
- **Templates:** only `adapter-templates` renders theme templates, with `minijinja` (default features off, with
  `multi_template`, `fuel`, `std_collections`, and `debug`, which gives the spans of errors, so a rendering that stops
  names its line and column); it is banned from the core (AD-084). A theme's templates reach it
  only through the guard of `adapter-templates`, which refuses what the language does not allow and escapes every
  output for its place; no template is ever evaluated around it. `minijinja` is pinned to one minor release
  (`~3.1`): an update must pass the conformance suite of `TemplateEngine` and render the examples of
  [templates.md](../guide/templates.md) to their checked-in bytes, since its output is what sites publish. Its single principal
  maintainer is an approved exception to the maintenance rule (TD-50).
- **Advisory ignores:** each `ignore` entry in `deny.toml` and in `.cargo/audit.toml` gives a reason that ends
  with its expiry date; reviewers reject an entry without one.

## Tests and coverage

| Check | Tool | Rule |
| ----- | ---- | ---- |
| Dependency graph | `cargo xtask check` (`dependency-graph`), reading `cargo metadata` | I |
| No model on the request path | `cargo xtask check` (`dependency-graph` and `source-rules`), reading `crates/xtask/request-path.toml` | VI |
| Property-based tests | `proptest` | XVI.6 |
| No `#[cfg(test)]` in `src/` | `cargo xtask check` (`source-rules`), parsing `crates/*/src/` | XVI.5 |
| Ordinary tests, and their time limit | `cargo xtask check` (`tests`), running `cargo-nextest` | XVI |
| Memory, disk space, and long random tests | `cargo xtask check` (`performance`): the functional and performance tests that need a release build | VII, VIII |
| Time bounds | `cargo xtask reference`: the reference tests on the reference machine, after every merge | VII, VIII |
| Sandbox fuzzing and penetration | The `tests` guardrail: random modules and modules made to break out (`testkit::random_modules`, `testkit::attackers`), run by `adapter-sandbox` on every platform; a million random ones in the `performance` guardrail | IX |
| A change of configuration never reaches a running instance | The `tests` guardrail: `whisper` (`swap`, `swap_failures`, `random_swaps_functional`) holds every answer of a server against one that is started on the same commit, and against its own answers before a change that fails; `adapter-http` (`instances`) shows that a request has one instance | XI.2 |
| Performance regressions | `cargo xtask check` (`benchmarks`): instructions counted by Valgrind, against the merge base | VII, VIII |
| Coverage | `cargo-llvm-cov`: lines, regions, and functions at 100 %, merged across the platform matrix | XVII |
| No coverage exclusions | `cargo xtask check` (`source-rules`): exclusion attributes and `ignore-filename-regex` | XVII.3 |
| Mutation testing | `cargo-mutants`, a quarter of the code each week on `main`; surviving mutants are filed as defects | XVII |
| Accessibility of the default theme | `cargo xtask check` (`accessibility`): `axe-core` in a pinned Chromium, on macOS and Linux; and without a browser, on every platform, the test module `accessibility` of `whisper` | — |
| Undefined behavior | Miri on allowlisted `unsafe` crates, through `cargo xtask check` (`miri`) | XIV.5 |
| No shared mutable state in the core: no locks, cells, atomics, `static mut`, or `thread_local!`; values that are filled once are allowed | `cargo xtask check` (`source-rules`), parsing `src/` of `domain` and `application` | XV.3 |
| No target-specific `cfg` in the core | `cargo xtask check` (`source-rules`), parsing `domain` and `application` | XVIII.3 |

## Continuous integration (AD-039, AD-042)

CI runs on GitHub Actions. Every merge gate in the constitution is a required status check on
`main`, which accepts changes only through pull requests. The workflows only call `cargo xtask`
commands, so a failing check is reproduced locally with the same command.

| Check | Runner | What runs |
| ----- | ------ | --------- |
| `check (linux)` | `ubuntu-latest` | every guardrail but `performance` and `benchmarks`, including Miri and the builds for Android, on several runners at once: the tests in 2 parts (`--only tests --part 1/2`), and the others |
| `check (macos)` | `macos-latest` | the same but for `accessibility`, and with the builds for iOS in place of those for Android; the tests in 3 parts |
| `check (windows)` | `windows-latest` | the same without builds for phones, with the tests in 5 parts |
| `performance (linux)` | `ubuntu-latest` | `cargo xtask check --only performance` in 5 parts, at the same time as `check` |
| `benchmarks (linux)` | `ubuntu-latest` | `cargo xtask check --only benchmarks`, at the same time as `check`, with the whole history and `valgrind` from the runner's packages |
| `coverage` | `ubuntu-latest` | `cargo xtask coverage merge` of the three platforms' exports; fails if any `check` failed |

- A run takes about 15 minutes, because that is how long a contributor waits for it. When a job takes longer,
  make its tests faster or add a part (`.github/workflows/platform.yml`); never raise its timeout.
- Each part of a platform's tests exports its coverage by source region (`cargo xtask coverage export`). The
  platform's parts are merged and must reach 100 % on that platform alone; the
  `coverage` job then merges the three platforms and requires 100 % of lines, regions, and functions. A region counts as
  covered when any platform ran it (AD-042).
- Android and iOS/iPadOS: `mobile-android` builds the admin-client crates for its targets on Linux, and `mobile-ios`
  on macOS, as what is built does not depend on the machine; tests on an emulator or simulator start with feature 41.
- The platform-key tests of `adapter-secrets` use each runner's real credential store: the
  Keychain on macOS and Credential Manager on Windows. On Linux, the `check` job installs
  `gnome-keyring` and runs `cargo xtask check` inside `dbus-run-session` with a GNOME Keyring
  Secret Service whose login keyring is created with a throwaway, non-empty password
  (`.github/workflows/ci.yml`). Linux contributors need a running Secret Service to reach 100 %
  coverage locally.
- Jobs get `contents: read` only, use no secrets but in *Reference tests* below, and check out without persisting credentials.
  Third-party actions are pinned to commits, which `source-rules` enforces. The build cache is
  written only from `main`. A newer push to a pull request cancels the older run.
- The required checks are listed in `.github/required-checks.toml`. A maintainer with
  administrator rights applies them to the "required checks" ruleset, which nobody can bypass (AD-187), with
  `cargo xtask required-checks apply` (preview with `--dry-run`, compare with `show`).

### Reference machine (AD-190)

A small virtual server, of the kind that most operators run, whose processors nobody else uses:

| Part | Specification |
| ---- | ------------- |
| Processor | 2 dedicated virtual processors, Intel Xeon Platinum 8168 at 2.7 GHz or the same speed |
| Memory | 4 GB |
| Disk | 25 GB, SSD |
| System | Ubuntu 26.04 LTS, 64-bit x86 |

Replacing it with a stronger one needs the same approval as raising a limit (constitution). It runs WhisperCMS and
nothing beside it, and never the visitors of a test.

`cargo xtask reference [NAME...]` copies this workspace there, builds it there and here, runs the tests without visitors
there, and then those whose visitors are here. `REFERENCE_MACHINE`, or `--machine`, is who the machine lets in with
SSH, such as `timing@` and its address. It needs `ssh` and `rsync`, and a system like Unix.
This computer must not fall asleep meanwhile: on macOS, put `caffeinate -is` before the command. Only one run at a time may
use a machine.

The workflow `.github/workflows/reference.yml` does this after every merge, with GitHub's machines as visitors, and lets
every merge have its turn. It keeps one issue, labelled `scheduled-reference`: opened when a test fails or the run does not
come to its end, and closed when all pass. **Nothing is released while it is open.** From GitHub, only `main`
reaches the machine: its key is a secret of the environment `reference-machine`, which GitHub gives to runs of `main` alone. Never let
that workflow run for pull requests, and never put a runner of GitHub on the machine. Otherwise only administrators have
a key, and run there what they have read.

An administrator sets a machine up by hand:

1. A user `timing` without rights of an administrator, who is let in with a key of its own. Passwords are off for SSH.
2. The firewall `ufw` lets nothing in but SSH.
3. The packages `build-essential`, `clang`, `cmake`, `git`, `nodejs`, `npm`, `pkg-config`, `rsync`, and `tcpdump`; and for `timing`,
   `rustup` and `cargo-nextest` in the version that `.github/workflows/ci.yml` names.
4. `crates/whisper/tests/reference-port.sh` as `/usr/local/sbin/reference-port`, owned by `root`, mode 755, and in
   `/etc/sudoers.d/reference-port` the line `timing ALL=(root) NOPASSWD: /usr/local/sbin/reference-port`. It opens the port of
   the tests to one address at a time, and sees the heads of the packets there. When the file changes, copy it again.
5. In GitHub, the environment `reference-machine` for the branch `main` alone, with the secrets `REFERENCE_MACHINE`,
   `REFERENCE_MACHINE_KEY` (the key of `timing`), and `REFERENCE_MACHINE_KNOWN_HOST` (the machine's own key, as in `known_hosts`).

### Scheduled jobs

Scheduled jobs (`.github/workflows/scheduled.yml`) run against `main` in this repository only, and
can be started by hand from the Actions tab or locally with `cargo xtask scheduled <job> --dry-run`:

| Job | When | What runs |
| --- | ---- | --------- |
| `audit` | daily, 06:00 UTC | the `deny` and `audit` guardrails |
| `mutants` | Mondays, 07:00 UTC | `cargo xtask mutants` for a quarter of the source files, on ten machines; each surviving or timed-out mutant is a finding |

Mutation testing changes the code on purpose, one small change (a *mutant*) at a time, and lists the
changes that no test notices. A file's path decides its quarter, so every file is tested every four weeks.
Three parts are left out (`crates/xtask/src/mutants.rs`): `testkit`, which only helps the tests; `whisper`,
where one mutant takes minutes; and the SDK's `wasm` module, which is compiled for WebAssembly alone. A
survivor is not always a defect: some changes make no difference, code for Windows or macOS alone is not
compiled where the mutants are tested, and doctests are not run.

The audit keeps one tracking issue, labelled `scheduled-audit`, and mutation testing one for each quarter,
labelled `scheduled-mutants-1` to `-4`. A job opens the
issue on the first finding, updates it while findings remain, and closes it when a run finds
nothing. These jobs alone get `issues: write`.
