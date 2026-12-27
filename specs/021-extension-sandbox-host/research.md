# Research: Extension Sandbox Host

Measured on 2026-12-20 in release builds on an Apple M-series machine with macOS. The probes are not part of the repository.

## R1. The engine

**Decision**: `wasmi` 2.0.6, an interpreter in Rust, with the features `std`, `validate`, `memory64`, `auto-dispatch`, and `deterministic`, and **without `simd`**.

20 copies of one real module (Rust, with a Markdown parser and JSON, 2.0 MB), each prepared on its own:

| Engine | Prepare 20 | Memory then | `nop` with a new instance | Markdown, 1.5 KB | JSON, 100 records |
|--------|-----------|-------------|---------------------------|------------------|-------------------|
| Wasmi, lazy | **12 ms** | 52 MB | 0.05 ms | 0.8 ms (first 3.9) | 0.7 ms |
| Wasmi, eager | 411 ms | 122 MB | 0.05 ms | 0.8 ms | 0.7 ms |
| Wasmtime 51, Winch | 2,575 ms | 311 MB | 0.05 ms | 0.45 ms | 0.6 ms |
| Wasmtime 51, Cranelift | 21,142 ms | 161 MB | 0.06 ms | 0.13 ms | 0.15 ms |
| Wasmtime 51, Pulley (interpreter) | 23,313 ms | 154 MB | 0.05 ms | 2.7 ms | 2.5 ms |

**Rationale**:
- A server starts in under a second (constitution, SC-005). Only Wasmi prepares modules fast enough. Wasmtime would need compiled code kept on disk, and loading that is `unsafe`: whoever can change those files controls the server.
- One way of running code on every platform, iOS included, gives the same results everywhere (FR-004, SC-010) and no second engine to test. No machine code is made at run time, so a whole class of escapes does not exist.
- Work is counted by WebAssembly instruction, independently of the engine's inner code.
- It is 5 to 6 times slower than Cranelift for real work. Extensions exchange small values, and bulk work stays in the host (arc42 5.4).

**What speaks against it**: One person does most of its development. It had two flaws that could break the sandbox in the last 13 months:

| Advisory | Versions | Cause |
|----------|----------|-------|
| GHSA-g4v2-cjqp-rfmq, December 2025 | 0.41 to 1.0.0 | Use after free when memory grows at the system's limit |
| GHSA-qrr7-2g7f-r9rg, November 2026 | 2.0.0 to 2.0.2 | Vector store instructions, if `simd` is on and `memory64` is off |

Version 2 is three months old. It was audited twice, in versions before 1.0, and SRLabs reports flaws in version 2 at present. Our answers: vector instructions are left out (R2); the other features are those of the default build, which is tested most;
advisories fail the build (`cargo deny`); the module is checked before it gets to the engine; fuzzing in our own tests (R12); one port, so that the engine can be replaced. arc42 gets a risk for it.

**Alternatives**: Wasmtime, above. Wasmi 1.1: older, but counts work by its inner code, so a budget would change with each release, and has no way to leave the translation uncounted (R3). `tinywasm`: not audited. Wasmer: compiles like
Wasmtime. A process for each extension: the strongest isolation, but costs memory and time for each, and iOS does not allow it.

## R2. Which modules are accepted

**Decision**: As in feature 20, except that these are refused now:

| Refused | Why | What to do |
|---------|-----|------------|
| Vector instructions | The flaw above was in them. Compilers for WebAssembly leave them off by default, and an interpreter gains little from them | Build without `simd128` |
| A start *section*, which runs code as a side effect of loading | The engine cannot stop it on time (R4), and code should run only when the host calls it | Export the function as `whispercms_start` |
| A memory that begins with more than 16 MiB | It could never run | Lower the memory at the start |

No package was published under the old rule. `wasmparser` goes **from 0.264 to 0.228**, the version in Wasmi, so that what is checked is what is run, and no duplicate needs an exception (TD-43). Tried: one type in our code changes. The engine checks functions again when
it first translates them.

## R3. Counting work

**Finding**: In its lazy mode, Wasmi adds the cost of translating a function to the call that first uses it: the same call cost 1,302,116 units first, and 1,300,028 later. An invocation near the limit would fail once and succeed later (FR-004).

**Decision**: Translating and checking cost 0 units (`CustomFuelCosts`). Then first and later calls cost exactly the same, measured with several modules. The time that translation takes is bounded by the module's size and by the time limit, and is spent once.

**Budget**: **20 million units**. An instruction is 1 unit. 32 bytes copied or filled are 1 unit. `memory.grow` and `table.grow` are 100, as they were measured to be far more work than others. A call to the host is 100 and 1 more for each 32 bytes. Making the instance's memory and tables counts like filling them; the engine does not count it, so the adapter does. Copying the module's data into them is not counted: it is never more than the module has.
50 million units took 12 ms for ordinary loops, 22 ms for division and for memory accesses that miss every cache, 38 ms for square roots, and 71 ms for copying at 64 bytes a unit. So 20 million are 5 to 15 ms here, and about twice that on the constitution's 2 GHz machine.

## R4. Stopping in time

**Decision**: The engine gets work in portions of 1 million units, and stops when one is used up (`call_resumable`). The host looks at the clock and gives the next. After 100 ms it gives none (of processor time since AD-158, 2026-12-27; by the clock, 1 s). Measured: the count at the end is the same whatever the portions are; a portion takes at most 1.5 ms,
so SC-003 holds with room. No thread, no signal, no `unsafe`.

A limit in work that is reached is `out-of-work`, one in time `out-of-time`. Both are failures.

## R5. Memory

| What | Limit |
|------|-------|
| Memory of an instance | 16 MiB (256 pages), one memory |
| Table entries of an instance, all tables together | 50,000, in at most 10 tables |
| Value stack | 1 MiB |
| Depth of calls | 1,000 |
| Instances at one time | 16, so 256 MiB of memory |

An extension that asks for more gets the answer that WebAssembly defines for it, −1, and can go on. An invocation that finds no free place waits until its time limit and is then `busy`.

**Finding, idle memory**: A prepared module keeps its code and data: 1.16 times its size. The idle server with 20 packages of 1 MB, of which nothing is kept, has 37 to 49 MB today. With 20 MB of modules kept it is about 70 MB. **SC-005's 50 MB for 20 modules of 1 MB cannot be met** by any engine that loads at start.

**Decision**: Propose to change it: the server without extensions stays under 50 MB, as the constitution says, and each loaded extension adds at most 1.5 times the size of its module and 100 KB. 20 extensions of 200 KB, a more usual size, add under 8 MB.

## R6. The boundary

**Decision**: Plain functions of core WebAssembly, for any language.

- Each capability is an import module: capability `log` is `whispercms:log`. So a glance at the imports tells which capabilities a module uses (FR-012), before anything runs.
- Entry points are exports that begin with `whispercms_`. One exists: `whispercms_start`, no parameters, no results, optional. Another name with that beginning is refused, so a typing error is not silent.
- Host functions return a number: 0 done, 1 denied, 2 over a limit. An address outside the module's memory, or text that is not UTF-8, ends the invocation as a fault.
- Nothing is given to an extension yet, so the direction inwards of FR-003 comes with feature 22.

The interface's version becomes **0.2.0**. An extension that requires `^0.1` is refused as too old, as versions below 1.0 work; none exists.

**Alternatives**: The component model: needs a component runtime, which Wasmi does not have. WASI: gives what we do not want to give. JSON over memory: slower, and has no types either.

## R7. Requests and grants

**Decision**: In the manifest, one table for each capability, so that later ones can have settings of their own, such as the hosts of network access:

```toml
[capabilities.log]
need = "required"     # or "optional"
```

In the policy, a new kind of file:

```toml
schema = 1
kind = "grants"

[grants."acme/gallery"]
capabilities = ["log"]
```

It is part of the policy's fingerprint and changes only by a signed commit of someone who may change the policy. No `"*"` is accepted. `whisper init` writes no such file. Cedar decides actions on the site, such as proposals (feature 58); a capability opens
a part of the host interface, before any action can be asked for.

## R8. Denying

**Decision**: Functions of a capability that was requested and not granted are there, return 1 at once, and do nothing else. The host counts them in the invocation's result. A function that was never requested is not linked at all, and the module was refused before.

## R9. Logging by extensions

**Decision**: The adapter writes no log. It returns the lines with the result of the invocation, also of one that failed, and the use case writes them with the extension's name, as data of the event and never as its message. Limits: 1,000 bytes for a line, 20 lines for an invocation, 100 lines a minute for an extension.
Longer lines are cut; more lines are counted, get the answer 2, and one line says how many. Control characters are replaced, as for other foreign text. Lines appear when the invocation ends, 100 ms later at most.

Denials are logged once for each invocation and capability, with their number, and count towards the 100 lines. Metrics count all.

## R10. Quarantine

**Decision**: A pure state machine in `domain` (data-model.md). The constitution forbids shared mutable state in the inner circles, so the adapter keeps each extension's state behind the port `ExtensionStates`, which applies a pure function to it as one step. Time is a monotonic duration that the caller gives.

Rules that the spec leaves open:
- An invocation that began before the quarantine and ends in it changes nothing.
- A trial that ends as `busy` is none: the next invocation is the trial.
- A trial that is never reported, because its thread died, is given up after one second.

## R11. Starting a server

**Decision**: The module's bytes are there when a package is checked, so it is prepared and tried in the same portion, on at most four processors, and not read a second time. Order: check; compare with the grants; prepare; try once, with `whispercms_start` if there is one. The limits are the ordinary ones.
Expected for 20 modules of 1 MB: 3 ms to prepare, 1 ms to try. 20 hostile ones that use their whole work add about 100 ms.

The prepared modules stay in `Started`, for feature 22. Admin clients will load in the same way (52).

## R12. Proving it

| Claim | How |
|-------|-----|
| SC-001 | Hostile modules in text form, one for each way out that the WebAssembly specification closes: addresses, tables, types of indirect calls, stacks, growth, host functions with hostile arguments. Each twice, with its neighbour's memory compared |
| SC-002 | `wasm-smith` makes random valid modules that import our functions. 200 of them in the ordinary tests, a million in the timing tests, with a small budget. Each runs twice, and both results must be equal |
| SC-004 | A timing test: the real HTTP adapter answers requests while one thread for each four processors invokes attackers, as in feature 19 |
| SC-010 | The results of fixed modules, with the units used, are written in the test, and the test runs on all platforms |

Attackers are written in WebAssembly's text form, and `wat` translates them. The example of the documentation is in that form too: it needs no toolchain in CI and no `unsafe`. A kit for Rust, where such exports need `unsafe`, is a matter of its own, and arc42 foresees one.

In debug builds the engine is compiled with optimization (`[profile.dev.package.wasmi]`), or the ordinary tests would run out of time.

## R13. Telemetry

Labels must be fixed words (docs/contributing/observability.md), so metrics do not name extensions; logs and spans do. An invocation that uses more than half of its work or time is logged, at most once a minute for each extension, so that a slow extension can be found in the log (story 4).

## R14. Measured with the built feature

On the development machine (macOS, ARM, 2026-12-20), by the timing tests and by hand.

| What | Measured | Bound |
|------|----------|-------|
| A million random modules (SC-002) | 41 s, the slowest 0.14 s, 268 MB for 16 at once with their modules | no harm |
| The slowest attacker (SC-003) | 15 ms; most end in microseconds | 110 ms |
| 95 % of 10,000 requests while extensions attack (SC-004) | 2.8 ms | 50 ms |
| Start with 1,000 posts, without extensions and with 20 of 1 MB (SC-005) | 70 and 163 ms | 1 s |
| Idle, without extensions, with 20, and with 40 of 1 MB (SC-005) | 23, 60, and 91 MB | 50 MB without |
| Without extensions, before this feature and after (SC-006) | 47.1 and 46.7 ms; 22,480 and 22,816 KB (+1.5 %) | as fast, +2 % |
| An invocation that does nothing (SC-007) | 0.002 ms | 0.1 ms |

**Finding, memory of loaded extensions**: From 20 to 40 extensions of 1 MB, each adds 1.6 MB at most, as SC-005 allows. The first ones add about 14 MB more, once: `vmmap` shows it as empty regions that the allocator of macOS keeps from the checks at the start. With 60 extensions it is no more. Checking 1 or 2 MB at a time
instead of 4 saves 4 MB of it and takes 14 to 46 ms longer, so it stays. The timing test measures both: what each adds, and once at most 16 MB.

**Finding, modules made of small parts**: The engine keeps about 94 bytes for a function and 52 for an export. A module with 10,000 types, and 50,000 globals and exports, keeps 15 MB, also when it has only 2 MB. With 1,000 of each it keeps its size. SC-005 therefore holds for ordinary code, not for modules made against it. It is bounded: 16 MB and 1.5 times the
size, held by a timing test, for packages of publishers whom the site trusts (TD-46).

**By hand**: every step of quickstart.md did what it says, with a site, keys, and packages made with the built program, Git, and `ssh-keygen`. The module was translated by hand, as no translator was installed; the test `the_documented_example_says_hello` runs the documentation's text form.
