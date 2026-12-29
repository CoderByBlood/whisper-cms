# Research: Extension SDK

**Feature**: 024-extension-sdk | **Date**: 2026-12-21 | **Plan**: [plan.md](plan.md)

Each decision gives what was chosen, why, and what else was weighed. Facts about AssemblyScript were checked on 2026-12-21 with
AssemblyScript 0.28.21 (`asc`) and the Binaryen it ships with, by compiling small modules in a scratch folder; facts about Rust,
with the pinned Rust 1.100.1.

## R1. What the two SDKs are, and where they live

**Decision**:

- **Rust**: the crate `whispercms` in `crates/sdk/`, used inside the module, and the crate `whispercms-test` in `crates/sdk-test/`,
  used by an author's Rust tests on their own computer. Both are members of the workspace, so they get its lints, its documentation
  rule, and its tests and coverage (R17).
- **AssemblyScript**: the package `@whispercms/sdk`, whose sources are `sdk/assemblyscript/assembly/*.ts` and whose `package.json`
  is at the root of the repository (R16).
- **Everything else is in `whisper`**: the starter command, the build of a package, and the harness, for both languages. The work
  itself is done by use cases in `application`, a new adapter `adapter-toolchain` that runs the compilers, `adapter-config` for test
  files, and the existing sandbox.

**Rationale**:

- Keeping the build, the manifest, and the harness in `whisper` means that one implementation serves both languages and any later
  one.
- The harness then runs the module through the very code that a server uses (FR-015).
- The guest libraries stay small, and hold only what has to run inside the module, or inside an author's test.

**Alternatives considered**:

- **A build tool in each language**: a Cargo subcommand and an npm script. Rejected: two implementations of manifest generation
  that could disagree, and neither could reuse the host's checks.
- **The guest SDK depending on `domain` for the names of events**: rejected. `domain` brings its dependencies into every module. A
  check that the SDK matches `domain` does the same job without the cost (R18).

## R2. The Rust target, and the settings of a module

**Decision**:

- **Target**: `wasm32-unknown-unknown`, with `std`. Its default target features in Rust 1.100.1 are exactly WebAssembly 2.0
  without SIMD: `bulk-memory`, `multivalue`, `mutable-globals`, `nontrapping-fptoint`, `reference-types`, and `sign-ext`
  (`rustc --print cfg`). That is what the host accepts (`adapter-wasm` validates against WASM2 minus SIMD).
- **Toolchain**: `rust-toolchain.toml` gains the target.
- **Build settings**: `whisper extension build` builds in release with the starter's profile: `opt-level = "s"`, `lto = true`,
  `codegen-units = 1`, `panic = "abort"`, and `strip = "debuginfo"`. Each is passed as a `--config` override on the command line,
  so an author's own profile cannot produce a module that the host refuses. The crate type is `cdylib`.
- **What `wasm32` brings with it**: no start section, an exported `memory`, and std's allocator.

**Rationale**:

- `std` lets authors write ordinary Rust: `String`, `Vec`, `format!`.
- The default features need no flags, so nothing in the starter can drift from what the host accepts.
- The build still checks every module as the host does (R11), so a later Rust that enables more features is refused, with a
  reason, rather than accepted.

**Alternatives considered**:

- **`wasm32v1-none`**: no `std`, so the SDK would need an allocator of its own, which is more `unsafe` code.
- **`wasm32-wasip1`**: needs WASI imports, which the host does not offer.

## R3. The Rust bridge to the host, the only `unsafe`

**Decision**:

- **The bridge**: the module `crates/sdk/src/wasm.rs`, compiled only for `target_arch = "wasm32"`. It declares the two imports in
  an `unsafe extern "C"` block with `#[link(wasm_import_module = …)]`, and implements the trait `Host` (R8) for the zero-sized type
  `Wasm` with two safe methods:
  - `write(level, &str)` passes the text's address and length;
  - `read(&mut [u8])` passes a buffer that the host may fill.
- **Its `SAFETY:` comments** say what makes each call sound: the host reads or writes only within the given range of the
  module's own memory, and faults the invocation otherwise (host interface 0.3.0).
- **The exports**: the macro `plugin!` (`crates/sdk/src/plugin.rs`, R4) expands, in the author's crate, to
  `#[unsafe(no_mangle)] extern "C" fn whispercms_event` and `whispercms_start`, and to a `#[unsafe(link_section)]` static.
- **Allowlist**: `wasm` has an `[[unsafe]]` entry in `allowlist.toml`; the attributes of `plugin!` need none, since the guardrail counts only `unsafe` blocks, functions, implementations, traits, and extern blocks. So `sdk` lowers `unsafe_code` to `deny` and denies
  `unsafe_op_in_unsafe_fn`.
- **In the author's crate**: `plugin!` expands where it is called, and the `unsafe_code` lint fires on `no_mangle` and
  `link_section` in an external macro's expansion too. The expansion therefore marks its items `#[allow(unsafe_code)]`, so an
  author's crate may `deny(unsafe_code)` and still build. It cannot `forbid` it, because `forbid` cannot be lowered; the SDK's
  documentation says so, and the starter's `Cargo.toml` sets `unsafe_code = "deny"`. The author writes no `unsafe` either way.

**Rationale**: XIV.1 allows `unsafe` for "a platform API that is reachable only through FFI". Calling an import, and exporting a
function under a fixed name, are exactly that: Rust has no safe way to do either. Everything else in the crate is safe and runs
natively in tests.

**Alternatives considered**:

- **Declaring the imports `safe fn`** (Rust 2024): rejected. A safe function taking a raw address would let safe code write
  anywhere in the module's memory, which is unsound.
- **wasm-bindgen**: rejected. It generates JavaScript glue and imports of its own that the host refuses.

## R4. Registering handlers in Rust: `plugin!`

**Decision**: the author names each handler in one macro call:

```rust
whispercms::plugin! {
    start: on_start,
    request_received: on_request,
    system_started: on_started,
}

fn on_request(request: &RequestReceived, host: &impl Host) { … }
```

**What the macro expands to**:

- **A function returning a struct literal**: `fn __whispercms_handlers<H: Host>() -> Handlers<H>`. The struct is `Handlers<H>`, an
  SDK struct with one `Option<fn(&E, &H)>` field per event and one for `start`, and the literal fills the rest from `..Handlers::NONE`.
  On every target this type-checks the table, and it counts as a use of each handler.
- **On `wasm32` only, the exports**: `whispercms_event` calls the SDK's dispatcher with `Wasm` (R3). `whispercms_start` is
  exported only when `start` is given.
- **On `wasm32` only, the custom section `whispercms-sdk`**: it holds the SDK's host interface range and the names of the
  handled events (R10).

**What the compiler says about mistakes**:

| Mistake | Error |
|---------|-------|
| An event that does not exist | E0560: the struct has no field of that name, with the nearest names suggested |
| A handler for the data of another event | E0308: mismatched types, at the handler |
| Two handlers for one event | E0062: the field is specified more than once, pointing at both |

Each names the function, before anything runs (FR-007).

**Rationale**:

- It is one table, explicit, and checked by the compiler. Handlers are ordinary functions.
- The host handle is passed in rather than reached through globals, which is idiomatic Rust (XI.5, VII.1.4). An author can also
  call a handler in a native unit test with `Recorder` (R8).
- It needs no procedural macro, and so no new dependency.

**Alternatives considered**:

- **Attribute macros** (`#[whispercms::on("request.received")]`): they need `syn` and `quote` in a proc-macro crate. Two handlers
  for one event would then surface as a link error about a symbol, not about the functions.
- **A trait with a method per event**: a default method cannot tell the dispatcher "no handler", so every module would read every
  event, and the manifest could not be derived.

## R5. Registering handlers in AssemblyScript: exports named after events

**Decision**:

- **The author's file**: the project's entry file `assembly/index.ts` exports a function for each handled event, named after it in
  lowerCamelCase:
  - the six names: `requestReceived`, `contentResolved`, `responseAnswering`, `responseSent`, `systemStarted`, and
    `systemStopping`;
  - optionally `start`;
  - and nothing else.
- **The build compiles twice**:
  1. The entry file alone, to read its exports from the module. An export with any other name stops the build, naming it:
     "`requestRecieved` is not an event; the events are …".
  2. A generated entry file `target/whispercms/entry.ts`, which imports the author's file as a namespace and the SDK's dispatcher.
     It assigns each export to the matching field of the SDK's `Handlers` and exports `whispercms_event`, plus `whispercms_start`
     when `start` is exported.

**What `asc` reports** (all verified):

| Mistake | Error |
|---------|-------|
| A handler with the data of another event | TS2322: the type `(SystemStarted) => void` is not assignable to `(RequestReceived) => void`, quoting `plugin.<name>` |
| Two handlers for one event | TS2300: Duplicate identifier, showing both declarations |

**What the author never sees**: the entry points, event numbers, lengths, or addresses (US1).

**Rationale**:

- Exporting functions is how JavaScript and TypeScript developers already declare handlers.
- The errors come from the compiler, and name the functions.

**Alternatives considered**:

- **An object literal of handlers passed to `dispatch` in an export the author writes**: verified to work, and unknown names and
  wrong types are errors. Rejected because:
  - `asc` accepts two entries for one event without a word (verified), which breaks the edge case of the spec;
  - the author would write the raw entry point.
- **A compiler transform with decorators**: a JavaScript plugin of the compiler that the SDK would have to maintain and test.
- **Registration in top-level code**: that runs in a start function, and every call is in a new instance.

## R6. The AssemblyScript module: runtime, start, and abort

**Decision**: the build runs `asc` from the project's own `node_modules/assemblyscript`, which `whisper` finds by Node's lookup
from the project folder, with these flags:

- `--runtime stub`: a bump allocator without a collector. Each invocation is a new instance that lives for milliseconds, so
  collecting is wasted work.
- `-O3 --noAssert`.
- `--exportStart _initialize`.
- `--use abort=~lib/@whispercms/sdk/sdk/assemblyscript/assembly/entry/abort`, the SDK's `abort` by its internal path in
  `asc` (R9; found in implementation: the name through the re-export of `entry.ts` is not found).

Then Binaryen's `wasm-ctor-eval --ctors=_initialize --all-features`, from the same `node_modules`, runs `_initialize` at build time,
folds what it sets into the module's globals and data, and removes it.

**What was verified**:

- Without these steps `asc` always emits a start section, which sets the allocator's offset. The host refuses start sections.
- With them the module has no start section and no `_initialize`, imports only `whispercms:log.write` and
  `whispercms:events.read`, and exports only `memory` and `whispercms_event`.
- Under Node it logged a path and trapped after routing a `throw` through the log.

**What the build checks**:

- If top-level code calls the host, `wasm-ctor-eval` cannot run it, and `_initialize` is still exported. The build refuses the
  module: "top-level code must not call the host; move it into a handler or `start`".
- The module then gets every check of R11.

**Rationale**: these are the compiler's own options and a tool from its own dependency, Binaryen, so they add nothing to install.
The output depends only on the sources and the pinned versions.

**Alternatives considered**:

- **`--runtime incremental`**: larger, and slower to start in each instance.
- **Rewriting the start section in `whisper`**: needs a WebAssembly encoder as a new dependency.

## R7. The data of events in each SDK

**Decision**: each event is a type with named, typed values, as data-model.md lists:

- `headers` is a struct with one optional value per header that the host passes (`REQUEST_HEADERS`, `RESPONSE_HEADERS`).
- `cut` is the list of the names of what was cut, with a method `was_cut(name)` (Rust) or `wasCut(name)` (AssemblyScript).
- Unknown fields are skipped in both languages (FR-005).
- A missing or mistyped field ends the invocation with an error line (R9): `request.received: path is missing`.

**How each language decodes it**:

- **Rust**: `serde` derive and `serde_json`, already workspace dependencies, read the canonical JSON.
- **AssemblyScript**: a small JSON reader of our own, `sdk/assemblyscript/assembly/json.ts`. It reads objects, arrays, strings
  with every escape of RFC 8259, integers, booleans, and `null`, and skips any value it does not want. It refuses input over
  16 KiB, the host's limit.

**Rationale (Principle III)**: the AssemblyScript JSON libraries need a compiler transform, or are no longer maintained. The SDK's
only input is the host's own canonical, bounded JSON. A reader of a few hundred lines, with no dependency, adds nothing to every
author's supply chain, which Safety ranks above saving that code.

**Alternatives considered**:

- **A binary format for event data**: that changes host interface 0.3.0, which is out of scope.
- **Giving AssemblyScript authors the raw JSON**: that breaks US1.

## R8. Commands and their results

**Decision**:

**Rust**:

- `trait Host` has two required methods, `write(Level, &str) -> i32` and `read(&mut [u8]) -> i32`, both documented as the host
  interface's own calls. Its provided methods are what authors use:
  - `log(level, text) -> Result<(), LogError>`, with `LogError` being `Denied` or `OverLimit`;
  - `debug`, `info`, `warning`, and `error`, which call `log` at their level;
  - `event::<E>() -> Result<E, ReadError>`, with `ReadError` being `OutOfPhase` or `Malformed { reason }`.
- The dispatcher uses `event::<E>()` before it calls a handler.
- `Recorder` is a second `Host`, native only. It records lines, denies `log` when it is built so, and gives chosen event data, so
  that authors and the SDK's own documentation can run handlers in ordinary tests. Its documentation says that only the harness
  decides as a server does.

**AssemblyScript**:

- `log.debug/info/warning/error(text): Logged`, with `Logged` being `Written`, `Denied`, or `OverLimit`.
- `events.read<E>(): E | null`, with `events.lastError` for why it is `null`.

**Rationale**:

- The results are exactly those of host interface 0.3.0, typed (FR-003).
- There is no command that the host interface lacks (FR-004).
- The raw codes are mapped by pure functions, which run natively in tests.

## R9. Failures: panics, aborts, and throws

**Decision**:

- **Rust**: the generated exports install a panic hook at the start of each invocation. It writes
  `panicked at <file>:<line>: <message>` through `log` at the error level, cut at the line limit. With `panic = "abort"` the module
  then traps.
- **AssemblyScript**: the SDK's `abort` writes `<message> at <file>:<line>` the same way, then traps (verified).
- **What it costs**: every SDK plugin imports `whispercms:log.write`, so every generated manifest requests `log` (R10).

**What a site sees**: one that does not grant `log` still runs the plugin, and a failure is then reported without its message:
"failed: unreachable".

**Rationale**: the edge case of the spec asks for the message wherever the language makes it available. Without the log the host
has no channel to receive it.

**Alternatives considered**:

- **Logging failure messages only when the plugin logs anyway**: the build cannot tell an import made for failures from any other.
- **No failure messages at all**: a trap without its message is the hardest failure for an author to find.

## R10. The manifest from the code

**Decision**: `whisper extension build` writes `extension.toml` from four sources.

**From the project settings** (R11):

| Field | Value |
|-------|-------|
| `schema` | 1 |
| `kind` | `plugin` |
| `id`, `version`, `name`, `description`, `license`, `homepage` | from the settings |

**From the module**:

- **`events`**: the handled events in the order of their numbers.
  - Rust: from the custom section `whispercms-sdk`, which `plugin!` writes.
  - AssemblyScript: from the first compile's exports (R5).
- **`host_interface`**: the range of the SDK that the module was built with.
  - Rust: from the same custom section.
  - AssemblyScript: from the SDK's `package.json` (`"whispercms": {"hostInterface": "^0.3"}`).
- **`capabilities`**, each with its `need`:
  - one per capability that the module's imports take (`HostInterface::FUNCTIONS`);
  - plus `observe-requests` when any handled event needs it (`EventName::needs`);
  - `need` is `"optional"` for those the settings list as optional, and `"required"` for the others;
  - a setting that names a capability the module does not use stops the build.

**How it is written**: the manifest is rendered in a fixed order, then parsed and checked by the same code as
`whisper extension validate`, so the build refuses what validation would, with the same problem codes (FR-010).

**Rationale**:

- What a plugin requests is decided by what its compiled module imports, which is also what the host checks at load.
- Need is a decision of the author, not a fact of the code, so it belongs in the settings. Changing FR-009 to say so is spec
  change 1 of the plan.

**Alternatives considered**:

- **Marking a capability optional in code** (a macro argument in Rust, a decorator in AssemblyScript): this differs between the
  two languages, and adds syntax for one flag.
- **Probing the module at build time** to learn its handlers: needs a new count of host calls in the sandbox's result, while the
  custom section and the exports are static facts.

## R11. `whisper extension build`

**Decision**: `whisper extension build [PROJECT] [--out FOLDER] [--format human|json]`. `PROJECT` defaults to `.`, and the package
folder to `PROJECT/package/`.

1. **Language**: the project is Rust if it has a `Cargo.toml`, and AssemblyScript if it has a `package.json`. Both, or neither, is
   refused.
2. **Settings**:
   - Rust, from `cargo metadata --no-deps --format-version 1`: `version`, `description`, `license`, and `homepage` of the package,
     and `id`, `name`, and `optional` from `[package.metadata.whispercms]`.
   - AssemblyScript, from `package.json`: `version`, `description`, `license`, `homepage`, and the `"whispercms"` object with `id`,
     `name`, and `optional`.
   - The identity and version are parsed as the manifest parses them.
3. **Compile**: through the `Toolchain` port, which `adapter-toolchain` implements.
   - Rust: `cargo rustc --release --locked --lib --target wasm32-unknown-unknown`, with the profile of R2, the target directory
     `<cargo target>/whispercms` (so that an author's `cargo test` that builds the plugin does not wait on its own lock), and
     `--remap-path-prefix` for the folders of the workspace and of the project, as `cargo metadata` names them (R20). The flag
     for the project's own folder goes to its own crate only. When every crate got it, `cargo` compiled all dependencies anew for
     each plugin of a workspace (corrected with CI's speed, 2026-12-25): 0.4 s instead of 2.6 s for each plugin after the first.
   - `--locked` only when the workspace has a `Cargo.lock` (found in implementation: a new project from the starter has none, and
     `--locked` refused its first build). That first build writes the lock file, and every later one keeps to it.
   - `cargo` runs without `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`, and the variables of compiler
     wrappers, which would otherwise outrank these settings and change the module (found in implementation: a build under
     `cargo llvm-cov` inherited its instrumentation). Only the project's own `.cargo/config.toml` can still add flags, and the
     check of step 4 holds whatever they do.
   - AssemblyScript: as R5 and R6.
   - The compiler's own output is passed through, so authors see its errors as they always do.
4. **Check the module** with the host's `ModuleReader` and `HostInterface::misuses` against the generated requests. A module the
   host would refuse stops the build with the same reason: vector instructions, a start section, too large a memory, an unknown
   import.
5. **Write the manifest** (R10).
6. **Write the package folder**: `extension.toml` and `module.wasm`. Any `files.sha256` and `files.sha256.sig` in it are removed,
   since they no longer match.
   - Any other file in the folder stops the build: the folder belongs to the build.
   - It never seals or signs (FR-012). The next steps are printed: `whisper extension seal`, `ssh-keygen -Y sign`, and
     `whisper extension validate`.

**Rationale**: the steps of the host's check are reused, not copied, so the build cannot accept what a site would refuse.

## R12. The harness: `whisper extension test`

**Decision**: `whisper extension test [PROJECT] [--package FOLDER] [FILE...] [--format human|json]`. It runs every test of each
`FILE`; by default those are `PROJECT/tests/*.toml`, and `-` reads one file from standard input.

**Before anything runs**:

- It reads the package folder: `extension.toml` and `module.wasm`. A folder without them gets "build it first:
  `whisper extension build`".
- It checks the manifest and the module as the package check does, except for the list of files and the signature. A sealed
  package is accepted as it is.
- It parses every test file (R13). A file that is malformed or does not match the manifest is refused before anything runs.

**For each test**, the use case `trial` in `application` acts as a server would:

1. **Grants**: `Access::decide(requests, grants)`. A required capability that is not granted gives the outcome `not-loaded`, and
   nothing runs.
2. **Start**: runs when the module exports it. If it fails, the extension is not loaded, and the remaining steps report
   `not-loaded`.
3. **Each step's event**:
   - It is built with the host's own constructors (`Event::request`, `Event::content`, and so on), so its bytes and its cuts are
     what a server would send.
   - An event that the manifest does not subscribe to reports `not-subscribed`.
   - It runs through `invoke` with fresh `ExtensionStates` for the test, so failures count toward quarantine as on a server, and a
     later step can report `quarantined`.
   - Its work and time are those of `RequestBudget::share(1, …)` for request events, as for a server with this one plugin, and the
     limits of one invocation for system events.
4. **Comparison**: each step's invocation (its ending, lines, lines left out, denials, and calls out of phase) is compared with
   the step's expectations. Only what a step expects is compared.

**What it reports**: every difference with the file, the test's name, the step's event, and what was expected and found. It exits
with status 0 only when everything holds (FR-014).

**To observe the invocation**: `invoke` gains a sibling `invoke_observed`, which returns the `Invocation` with the `Invoked`. The
server keeps calling `invoke`, whose behaviour does not change.

**Rationale**:

- The harness is the server's own path with one plugin and chosen grants. FR-015 holds by construction, and SC-005 is checked by
  tests that run the same plugin both ways.
- No site, server, network, or key is touched (FR-017).

**Alternatives considered**:

- **A separate fake host that imitates the server's decisions**: two implementations to keep in step, which FR-015 forbids in
  effect.

## R13. The test file

**Decision**: TOML, the format of manifests and site settings, with `format = 1`. contracts/test-file.md gives the full format.

- **A test** has a `name`, optional `grants` (by default, everything the manifest requests), optional `start` expectations, and
  steps.
- **A step** names an event with `send` and gives the event's inputs: for `request.received`, `method`, `path`, `query`, and
  `headers`; for system events, `commit`; and so on. It also gives optional `expect` values:
  - `outcome`: an `Ending` name, `not-loaded`, `not-subscribed`, `quarantined`, or `over-budget`, which matches `out-of-work` or
    `out-of-time`;
  - `lines`: each with its level and text, in order;
  - `lines-left-out`;
  - `denied`: each capability with its count;
  - `out-of-phase`.
- **Errors**: `adapter-config` parses it with spans, so each error names the file, the line, and the column, and unknown keys are
  errors.

**Rationale**:

- Whether a never-ending handler runs out of work or out of time first depends on the machine's speed. `over-budget` lets a test
  file give the same result on every platform (SC-009), while the precise names stay available.
- Test files give the inputs that a server takes from a request, not raw JSON, so they cannot describe data that no host would
  send.

## R14. The Rust test library, `whispercms-test`

**Decision**: a library for an author's native tests.

- **`Plugin::build(project)`** runs `whisper extension build` on the project.
- **`plugin.test(name)`** gives a builder of one test: grants, steps, and expectations as typed values.
- **`run()`** writes the test as a test file, runs `whisper extension test --format json -` with it on standard input, and returns
  typed results: `Outcome`, `Line`, and the denials and the rest. Its `assert_passed()` fails a Rust test with the command's own
  report.
- **Finding `whisper`**: the environment variable `WHISPER`, else `whisper` on the `PATH`. Every error says which.

**Rationale**:

- A Rust test and a test file then run through the same command, so they cannot disagree (SC-009).
- The library composes no adapters, so it needs no exception to Principle I, and builds in seconds.
- Like `whisper extension test`, it needs no site, server, network, or key.

**Alternatives considered**:

- **Linking the harness into the author's tests**: the library would become a composition root outside the binaries (I.1.4), and
  pull the sandbox, `application`, and their dependencies into every plugin's tests.

## R15. The starter: `whisper extension new`

**Decision**: `whisper extension new FOLDER --id publisher/name --language rust|assemblyscript [--sdk SOURCE]`.

- **Refusals**: an invalid identity, or a `FOLDER` that exists and is not empty, writes nothing (FR-020).
- **What it writes**:
  - Rust: `Cargo.toml` with `[package.metadata.whispercms]`, `src/lib.rs`, `tests/hello.toml`, `tests/hello.rs`, `README.md`, and
    `.gitignore`.
  - AssemblyScript: `package.json`, `assembly/index.ts`, `assembly/tsconfig.json`, `tests/hello.toml`, `README.md`, and
    `.gitignore`.
- **The example handler**: one for `request.received` that logs the path. The example test sends `/hello` and expects that line.
- **Templates**: they are files in `crates/whisper/starters/`, embedded in `whisper`. The use case `starter` in `application`
  fills them (identity, name, crate or package name, SDK source) as pure text, and `whisper` writes them.
- **`--sdk`**: by default the SDK is the Git address of the repository at the tag `v<version of whisper>`. `--sdk PATH` uses a
  local checkout instead, which is what the project's checks do, and what authors do before a release is tagged.

**Rationale**:

- One command for both languages.
- The starter is checked by building and testing it on every platform (FR-019, SC-002).

## R16. Distribution from the repository

**Decision**:

- **Rust**: `whispercms = { git = "https://github.com/CoderByBlood/whisper-cms", tag = "…" }`, or `rev`. Cargo finds the package in
  the workspace, workspace inheritance included.
- **AssemblyScript**:
  - Authors install it with `npm install git+https://github.com/CoderByBlood/whisper-cms.git#<tag or commit>`.
  - npm cannot install a package from a subfolder of a Git repository, so the root `package.json` is that of `@whispercms/sdk`:
    - `"private": true`, which forbids publishing;
    - `"files"` naming `index.ts`, `entry.ts`, and `sdk/assemblyscript/assembly/`. AssemblyScript 0.28 resolves a package
      import `@whispercms/sdk` as `index.ts` at the package's root and `@whispercms/sdk/entry` as `entry.ts` there, and
      ignores `ascMain` (verified while implementing). The two root files only re-export the sources;
    - `assemblyscript` as a peer dependency (`0.28.x`).
  - It has no dependencies of its own, so the repository's root needs no `node_modules`.
- **Nothing is published to a registry** (FR-025). The first release adds tags and registry publishing.

**Alternatives considered**:

- **A separate repository or branch for the AssemblyScript SDK**: that is publishing outside the repository, and the copy could
  drift.
- **Copying the SDK into each new project**: authors would edit it, and could not upgrade.

## R17. Coverage and checks for code that runs only in WebAssembly

**Decision**:

- **`crates/sdk`, natively**: its native code has 100 % line, region, and function coverage from native tests. That code is the
  event types and their decoding, `Host`'s provided methods, the dispatcher with `Recorder`, the result mappings, and the
  type-checking half of `plugin!`.
- **`crates/sdk`, in WebAssembly**: `wasm.rs` and the exports that `plugin!` writes compile only for `wasm32`, so `llvm-cov`
  cannot measure them. They are covered by contract tests instead: the fixture plugins built from them run through the harness and
  through a server, on every platform. This is a recorded deviation from XVII.4 (Complexity Tracking).
- **The AssemblyScript SDK** is not Rust workspace code, and no maintained coverage tool exists for AssemblyScript. Every exported
  item is reached by the fixture plugins and the test files that the whisper tests run.
  - An `xtask` rule fails when an exported item has no documentation comment.
  - A second rule fails when an exported item is named in no fixture.
  - This is a recorded deviation from XVII.1 (Complexity Tracking).
- **`crates/sdk-test`**: its tests run the real `whisper` binary of the same build, found next to the test executable, so its
  coverage and `whisper`'s come from those runs.
- **Miri**: the `miri` gate now applies, as `sdk` has the first `[[unsafe]]` entry. It runs the crate's native tests. The `wasm32`
  module cannot run under Miri, which has no WebAssembly host. Since 2026-12-28 the entry says so in `no_miri`, and Miri leaves the
  crate out: its native tests hold no `unsafe` block.

**Alternatives considered**:

- **Coverage instrumentation inside WebAssembly** (`-C instrument-coverage` with `minicov`): needs nightly and a runtime in the
  module.
- **Not checking the AssemblyScript SDK**: rejected outright.

## R18. Parity with the host interface (FR-022, SC-003, SC-008)

**Decision**:

- **The parity fixtures**: each language has a fixture plugin, `parity`, that handles every event, uses every command, and logs
  each value it receives as `name=value`. That is at most 20 lines per event, within the line limit.
- **The tests in `whisper`**:
  - **Completeness**: they iterate `EventName::ALL` and `HostInterface::FUNCTIONS`, and fail unless each parity plugin's manifest
    subscribes to every event and its module imports every function. An event or command added to the host interface without the
    SDKs therefore fails the checks.
  - **The data**: they send each event with values from the host's documented examples, cut values included, through the harness,
    and compare the logged values with `Event::data()` field by field.

**Rationale**: the checks rest on the host's own tables, so they cannot fall out of date.

## R19. Tools in CI and in the local check

**Decision**:

- **New tools**:
  - Node.js 24 LTS, installed in CI by `actions/setup-node`, pinned by commit;
  - the `wasm32-unknown-unknown` target, in `rust-toolchain.toml`;
  - AssemblyScript `0.28.21`, exact in the fixtures' `package-lock.json`.
- **Fixtures**: the AssemblyScript fixtures share one `package.json` and `package-lock.json` in
  `crates/whisper/tests/fixtures/sdk/assemblyscript/`, which depend on `@whispercms/sdk` by `file:` at the repository's root and on
  `assemblyscript`. The Rust fixtures are one Cargo workspace in `crates/whisper/tests/fixtures/sdk/rust/`, excluded from the root
  workspace, with its own `Cargo.lock`.
- **The `tests` guardrail**: it first prepares the fixtures, running `npm ci` there and building the Rust fixtures for `wasm32`,
  so that no single test pays for it. Tests also build what is missing, so `cargo test` alone still works, only more slowly.
- **The `toolchain` guardrail**: it checks for `node` 24 or later and for the target.
- **The `audit` guardrail**: it adds `npm audit` on the fixtures' lock file.
- **`engineering-standards.md`**: it names all of these.

**Rationale**: the checks must build and test both SDKs and both starters on every platform (FR-023, SC-002). Pinned tools keep
local and CI results the same.

## R20. Determinism (FR-011, SC-009)

**Decision**:

- **The manifest** is rendered in a fixed order from sorted values, so the same project gives the same bytes on every platform.
- **The module** is the same on every build on one platform. A Rust module is not the same across platforms: it embeds source paths
  for panic locations with the platform's separators (`src\lib.rs` on Windows), which `--remap-path-prefix` cannot change.
  Removing them needs nightly (`-Zlocation-detail=none`).
  - Each platform's test builds the starter twice and compares the bytes.
  - Spec change 2 says FR-011 the way that holds.
- **Test results** do not depend on the platform once `over-budget` is used for runaway handlers (R13).

## R21. Cost and size (SC-006, SC-007)

**Decision**:

- **SC-006**: a test in `whisper` sends the `each` plugin of each language, which reads the event and logs one of its values, a
  `request.received` of 16 KiB, built with the host's constructor at its limits, through the harness. It asserts that the
  invocation's `work` is at most 2,000,000 units, 10 % of `InvocationLimits::STANDARD.work`. Work units are counted, not timed,
  so this is an ordinary test, the same on every platform. *Found in implementation*: the test first named the parity plugins,
  but what they add is the work of their own logging (they write every value, in lines cut to fit), not the SDK's, so the
  parity plugins are only checked for the values they receive. Measured: Rust 0.46 M units; AssemblyScript 2.04 M at first,
  0.92 M once the reader of JSON scanned strings with direct loads and widened ASCII to UTF-16 eight bytes at a time, leaving
  other text to the standard decoder.
- **SC-007**: the same tests assert that each starter's module is at most 256 KiB. The AssemblyScript module checked in R5 was
  2.3 KiB.
- **No benchmark is added**: the SDK is not on a server's hot path.

## R22. Documentation (FR-023, FR-024)

**Decision**:

- **Rust**:
  - `missing_docs` is denied, as in every crate.
  - Every example in the docs is a doctest. Doctests run natively: they type-check `plugin!` and call handlers with `Recorder`.
  - The parity and starter fixtures run the same code in WebAssembly.
- **AssemblyScript**:
  - Every export has a TSDoc comment, enforced by `source-rules` (R17).
  - Examples in the documentation are included from fixture or starter files, and a test compares each code block in
    `docs/guide/extensions.md` with its file byte for byte, so every example is built and run.
- **`docs/guide/extensions.md`**: it starts with the SDK in both languages, then documents the test file format, and keeps the host
  interface as the reference for other languages (FR-024).
