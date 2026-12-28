# Implementation Plan: Blue-Green Configuration Swaps

**Branch**: `040-blue-green-swaps` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/040-blue-green-swaps/spec.md`

## Summary

When a look finds a verified commit with another configuration, the server makes a second instance of the site beside the present one, in the same process. It goes through the steps of a start, shows sample pages, and then takes the visitors by one exchange of a pointer. If anything fails before that, it is dropped, and the present instance goes on.

- **Instance**: site, plugins, and ingress rules become one value. Each request takes it once (research R1, R2).
- **Index**: each instance has a folder of its own. It begins as a copy when the settings that shape the index are the same, which pays TD-37 (R3, R4).
- **Sample pages**: front page, listing, one item of each type, an archive of each taxonomy, search, "not found" (R6).
- **End of the old one**: with its last request, or after 10 minutes (R7).
- **Failures**: those of the commit wait for another commit, others are tried again six times (R9).
- **Start**: if the newest commit cannot be served, the one served last is (R13).

The host interface stays 0.3.16. The index schema becomes 18.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: none new.

**Storage**: the content index (derived) gets one folder for each instance. The operational store (authoritative) gets a second note, `ops/served.toml`.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the known deviation of features 24 to 39 (Complexity Tracking).

| What | How |
| ---- | --- |
| Same as a restart (FR-001 to FR-008, SC-001) | `whisper`: each part of the configuration once, and with content. Release build: 1,000 random sequences, each compared with a server started on the commit |
| Nobody notices (FR-012, FR-013, SC-002) | `adapter-http`: old and new connections, both protocols, a request in each phase at the exchange. Release build: 100 swaps with 50 visitors, with and without HTTPS |
| Downloads and the end of the old one (FR-014, FR-017) | `adapter-http` and `whisper`: a slow download over a swap; `system.stopping` after the last request; the time limit, with a short one in the test |
| Each failure (FR-019, SC-005) | `application`: a table of all failures. `whisper`: one commit for each step; answers and fingerprint stay |
| Sample pages (FR-007, FR-026, SC-011) | `application`: which are chosen, and new against old, as a table. `whisper`: a theme that fails at each kind; no plugin hears of it |
| Start after a failure (FR-027, SC-012) | `application`: the table of R13, and which commits may be returned to. Suite `served_store`. `whisper`: each failure, then a new start; a repaired commit; no note, a damaged one, another environment, a rewritten history |
| Signers (FR-002, SC-006) | `whisper`: unsigned, wrong role, widening one's own rights, for each part |
| Tries (FR-020) | `application`: `Swaps` as a table and as properties |
| Index folders (FR-010, FR-022) | `adapter-index`, on each platform: copy, take, tidy beside readers, damaged or missing `present`, other processes. The present `IndexStore` suite in each folder |
| Index used on (FR-011) | The tests of update against rebuild, extended by changes of configuration, also removed authors |
| Told once (FR-016) | `whisper`: content and configuration in one commit; `content.changed` comes once, to the new plugin |
| Limits of visitors | `adapter-http`: a used-up allowance stays used up over a swap, with the same and with another limit |
| HTTPS (R10) | `whisper`: another host with and without a fitting certificate; the certificate stays in use |
| Stop and kill (FR-022, SC-007) | `whisper`: 100 points of a swap; a stop during each step |
| Speed and memory (SC-003, SC-004, SC-008) | Timing test `swap_timing` |
| Cost of a page (SC-009) | The present benchmarks, with their present limits |
| Reports, guide (FR-023 to FR-025) | `whisper`: each line and metric; no secret or text of the site; examples of the guide |
| People (SC-010) | By hand, [quickstart](quickstart.md) 8 |

**Target Platform**: server on macOS, Windows, and Linux. `application` and `adapter-index` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-index`, `adapter-http`, `adapter-ops`, `testkit`, `whisper`.

**Performance Goals**: SC-003, SC-004, SC-008, SC-009. Measured today: a whole start of 10,000 posts takes 0.28 s with a fitting index and 1.45 s without.

**Constraints**: model-free request path; no limit of a present test changes; CI keeps its jobs and parts; new tests are written so that CI does not take longer than needed: servers are shared between cases, and long sequences run in the release build only.

**Scale/Scope**: 10,000 posts for the targets; 100,000 work within the time limit of 30 minutes.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **Safety**: what cannot be loaded, shown, or was not allowed never reaches visitors. **UX**: owners change the site without somebody at the machine. **Performance**: a request takes one pointer more; a second instance exists only during a swap. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic, resolved when compiling. The benchmarks of serving keep their limits. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules and use cases in `application`; folders in `adapter-index`; the exchange for requests in `adapter-http`; making and threads in `whisper`. No new edge. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | See the register: the index has another layout and stays derived; the operational store gets a note that Git cannot give. IV.8: what has one writer passes over at the exchange, when the new instance is ready. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: none is involved, and no request waits for a swap. |
| 9 | Trust boundaries and capabilities | IX | Yes. Signers are checked before anything of a commit is used, under the policy before it. Extensions are loaded only when an instance is made, with all checks (IX.7); an instance's grants never change. Plugins cannot cause or see a swap. No new way in from outside. A start goes back only to a commit that is verified, in the history of the branch, and was served by this server. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: X.7 by the checks of a start. |
| 11 | Deterministic, no global mutable state | XI | Yes: this is what XI.2 demands. The present instance is one exchanged pointer behind `Shared`, as the site is today. The result is that of a start on the commit. |
| 12 | Administration local-first | XII | Yes: the signed commit is the confirmation. No remote command. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a span, metrics, and lines for each swap; typed failures with their step; a time limit; tries that end. A panic while an instance is made ends only that attempt. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `Swaps`, `samples`, `try_pages`, and `dropped` are functions of values. |
| 16 | Contracts and their tests | XVI | Below. New trait `Instances`, with a fake; new port `ServedStore`, with a fake and a suite; `IndexStore` keeps its suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The known deviation covers the SDK and the starters. |
| 18 | Platforms | XVIII | Server: all three, with the same code. On Windows, open files cannot be removed; folders in use stay until nobody has them open. |
| 19 | Within core scope | Scope | Yes: startup and delivery are primitives. |
| 20 | Quality targets | Targets | Startup, request latency, idle footprint, determinism, availability: tests above. |
| 21 | Merge gates | Gates | All present gates apply. The gate for "configuration is never applied to a running instance" (XI) gets its test. New in `timing`: `swap_timing`, `random_swaps_timing`. Accessibility: `docs` change only. |
| 22 | arc42 | Docs | 04, 05, 06, 07, 08, 09, 10, 11, 12, and the model `workspace.dsl`. |

## Contracts

Details: [library API](contracts/library-api.md), [operations](contracts/operations.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `live::{Swaps, Failure}` | application | types, new | When to try again |
| `live::Looks::look` | application | use case, changed | Gives the changed parts instead of only waiting |
| `serving::{samples, try_pages, dropped}` | application | use cases, new | Whether a new instance may have visitors |
| `serving::start`, `StartError::passing` | application | use case, changed | Uses a fitting index on |
| `serving::{start_at, may_return}`, port `ServedStore` | application | use cases and port trait, new | What a start serves |
| `ServedFile` | adapter-ops | public type, new | The former or the new note |
| `IndexBuild::authors`, schema 18 | application | stored record, changed | What the index was checked with |
| `SiteIndexes` | adapter-index | public type, new | Folders of instances |
| `Instances`, `Instance`, `Server::run`, `IngressRules` | adapter-http | trait and public types | One instance for each request |
| Log, metrics, layout of `index/` | whisper | operations | [operations](contracts/operations.md) |

## Dependency Register

None.

## Data Store Register

| Store | Class | Engine, and why | Owner | Backup or rebuild |
| ----- | ----- | --------------- | ----- | ----------------- |
| Content index (changed) | Derived | `tantivy`, as before; one folder for each instance, so that a new one never touches what the old one reads | `adapter-index` | `whisper rebuild-index`, or the next start |
| Operational store (one note more): the commit served last | Authoritative: not in Git | One TOML file with a schema version, as the note beside it; replaced whole and waited for. Feature 57 takes both over | `adapter-ops` | Copy `ops/`; restoring is tested. Lost, only the way back at a start is missed. Migrations go forward only |

## New decisions, risks, and debt (arc42 09 and 11)

- **AD-167**: Two instances live in one process, and a swap exchanges a pointer. Makes AD-027 concrete.
- **AD-168**: Each instance has an index folder of its own, and a lock says that it is in use.
- **AD-169**: The settings that shape the index decide whether it is used on, not the files of the configuration.
- **AD-170**: A new instance must show sample pages, which are made without plugins.
- **AD-171**: A new host name is applied by itself only if the certificate in use has it.
- **R-19** gets numbers: a second instance needs about 130 MB more memory for a moment on a site with 10,000 posts, and its index once more on the disk.
- **AD-173**: Withdrawing a right or the trust in a publisher always takes effect, also if an extension stops because of it (added during implementation).
- **AD-172**: A start whose newest commit cannot be served serves the one that was served last, which the operational store notes.
- **R-52**: *A site stays old without anybody noticing*, as neither a running server nor a start stops because of a broken commit. The log repeats it daily, the start says it, and a metric shows it. An extension that the broken commit was to remove stays in force.
- **R-53**: *A fault on one particular page goes live*, as sample pages find only faults of a whole kind. Taking the change back is one commit.
- **TD-37** and **TD-63** are paid.
- **TD-72**: *Another host name with automatic HTTPS needs a restart.* Getting the certificate before the exchange would need two certificates kept side by side.

## Project Structure

### Documentation (this feature)

```text
specs/040-blue-green-swaps/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  library-api, operations
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/       configuration/settings.rs
├── application/src/  live/{swaps (new),look,report}.rs, serving/{sample (new),served (new),start,ports}.rs,
│                     index/{ports,codec,rebuild,update}.rs, visibility/list.rs,
│                     certificates/, telemetry/catalogue.rs
├── adapter-index/src/  folders.rs (new), {store,sitemap}.rs
├── adapter-ops/src/    lib.rs, note.rs (new), served.rs (new)
├── adapter-http/src/   instance.rs (new), {server,respond,endpoint,notice,connection,ingress,stream,tls}.rs,
│                       ingress/visitors.rs
├── testkit/src/      fakes, conformance
└── whisper/  src/{make,announce,swap (new),serve,follow,tell,sitemap,outbound,certificate,fetch,
              rebuild_index,content_list}.rs,
              tests/it/swap*.rs, random_swaps_timing.rs (new), live_configuration.rs (changed)
docs/  features.md (40), guide/{live-content,configuration,extensions,https,secrets,usage}.md,
       changelog.md, arc42/
```

**Structure Decision**: no new crate. `serve.rs` is divided first, without a change of behavior: the command, making an instance (`make.rs`), and the texts (`announce.rs`).

**Order of the work**: divide `serve.rs`; index folders and the shaping settings; one instance for each request; samples and tries; the swap; the end of the old instance; reports and guide.

## Spec Changes (approved on 2026-12-28)

1. **Downloads are not cut** (FR-014): the spec ends all requests of the old instance after 10 minutes. A slow download may take longer, as today, since it only holds its file. Plugins are not told any more that it ended.
2. **A newer commit waits for a swap under way** (edge case, FR-003): the spec gives up the instance that is being made. Then a site with frequent commits might never change. Now the swap ends first, and the newer commit is taken up right after.
3. **Sample pages are made without plugins** (FR-026): the spec reports faults of plugins at sample pages. A failing plugin never keeps a page from being shown, and running plugins would count visits and could call services.
4. **Another host name with HTTPS** (edge case): the spec gets a new certificate "as after a restart", during which the site would not be reachable. Now such a change is applied only if the certificate in use has the name; otherwise the old site stays, and the operator restarts the server.
5. **Refused extensions** (US3): a start serves the site without an extension that is refused. A swap is given up instead, but only for one that the old instance does not already do without. So FR-008, "as after a restart", holds for swaps that succeed.

6. **A start after a failed change** (FR-027, SC-012): the server serves the commit that it served last instead of refusing to start. The operational store gets a note of that commit.

Approved during implementation, on 2026-12-28:

7. **Withdrawn rights always take effect** (FR-028): the 5th change would have kept a right in force whose withdrawal makes an extension fail. Now the swap goes ahead without that extension (research R15).

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | The starters' and the SDK's code runs inside WebAssembly, which `llvm-cov` cannot measure (TD-51, as in features 24 to 39) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |

## After Phase 1 Design

Checked again on 2026-12-28: every row is answered. VII and IX have no departure.

**Measured**, on the developer's Mac: starts with and without a fitting index, copying the index, the integrity check, and memory (research).

**Not yet measured**, and among the first tasks: what the additional pointer costs a request; a whole swap; memory during and after swaps, also on Linux; removing folders on Windows while somebody reads.

**Decided by the user on 2026-12-28**: a start falls back to the commit served last (research R13).
