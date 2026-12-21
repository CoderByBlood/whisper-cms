# Quickstart: Extension SDK

How to check that the feature works from end to end, on macOS, Windows, or Linux.

**Prerequisites**:

- the pinned Rust toolchain (`rust-toolchain.toml` now includes `wasm32-unknown-unknown`);
- Node.js 24 or later with npm;
- `git` and `ssh-keygen`;
- a build of `whisper` from this branch (`cargo build -p whisper`), with `target/debug` on the `PATH`.

## 1. A Rust plugin from the starter (US4, US1, US2)

```sh
whisper extension new hello --id acme/hello --language rust --sdk "$PWD"
cd hello
whisper extension build
whisper extension test
cargo test
```

**Expected**:

- `new` lists the files it wrote.
- `build` prints `package/`, the events `request.received`, and the capabilities `log` (required) and `observe-requests` (required).
- `whisper extension test` reports `1 test, 0 failed`, and `cargo test` passes, using `whispercms-test`.
- `package/extension.toml` matches contracts/sdk-rust.md, and `package/module.wasm` is at most 256 KiB.

## 2. The same for AssemblyScript

```sh
whisper extension new hello-as --id acme/hello-as --language assemblyscript --sdk "$PWD"
cd hello-as
npm install
whisper extension build
whisper extension test
```

**Expected**: the same reports. The module has no start section, and imports only `whispercms:log.write` and
`whispercms:events.read`.

## 3. Seal, sign, validate, install, serve (SC-002)

Follow the starter's `README.md`:

1. `whisper extension seal package`.
2. `ssh-keygen -Y sign -n whispercms-extension -f <key> package/files.sha256`.
3. `whisper extension validate package`.
4. Install it into a site whose policy trusts the key and grants `log` and `observe-requests`.
5. Start `whisper serve` and request `/hello`.

**Expected**: the log shows `/hello` from `acme/hello`.

## 4. Mistakes stop the build (US1 scenario 2, US2 scenario 3)

In each project, try each of these in turn, then build:

- an unknown event (`request_recieved: on_request` / `export function requestRecieved`);
- a handler with another event's data;
- two handlers for one event;
- `id = "hello"`.

**Expected**: each build fails, and its message names the function, or the setting with its problem code.

## 5. The harness decides as a server (US3)

The test files in `crates/whisper/tests/fixtures/sdk/` cover each case. Run the suites with
`cargo test -p whisper --test it sdk::`.

**Expected**:

- A test that grants nothing sees `denied = { log = 1 }`.
- A never-ending handler reports `over-budget` within one second.
- An event the plugin does not handle reports `not-subscribed`.
- A changed expected line fails, showing the difference with the file, test, and event.

## 6. The checks

```sh
cargo llvm-cov clean --workspace
cargo xtask check --except timing benchmarks
```

**Expected**:

- `tests` prepares the fixtures, then runs the SDK suites, which cover parity, data, cost, size, and the starters.
- `allowlist` accepts the two `[[unsafe]]` entries of `sdk`, and `miri` passes for `sdk`.
- `source-rules` passes the AssemblyScript documentation rule.
