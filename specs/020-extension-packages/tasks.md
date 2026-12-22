---

description: "Tasks for feature 020: Extension packages and manifests"
---

# Tasks: Extension Packages and Manifests

**Input**: Design documents from `/specs/020-extension-packages/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. P1: US1, US2; P2: US3, US4, US5.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included. Paths in messages are compared with `\` written as `/`.
- **Coverage:** every platform reaches 100 % on its own; error paths have fixed tests, not only generated ones; run `cargo llvm-cov clean --workspace` before measuring.
- **Failure messages of tests** print no keys and no settings.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers; the rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Add `wasmparser` and `semver` to `Cargo.toml` with the features of the plan's register; create `crates/adapter-wasm/` (`Cargo.toml`, `src/lib.rs`, `tests/it/main.rs`); add it to `admin-client-crates`; add `wasmparser` to `crates/xtask/banned-core-crates.toml` as `wasm-runtime`; `cargo deny check` and the mobile builds pass.

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules as pure types, the ports with their adapters, and the one check that every story uses.

### Domain

- [X] T002 [P] Write `crates/domain/tests/it/extension_files.rs`: every rule for names, roles, and folded names; `FileList::new` with each error; `parse(text())` is the same list and every single-byte change of a text is refused or gives another list (property tests); the fingerprint equals that of `shasum` for a fixed example.
- [X] T003 Implement T002 in `crates/domain/src/extension.rs` and `crates/domain/src/extension/{path,list}.rs`: `data-model.md` `PackagePath.text`, `FileList.entries`, `PackageLimits`, `ModuleLimits`; new `InvalidValue` variants in `crates/domain/src/configuration/invalid.rs`.
- [X] T004 [P] Write `crates/domain/tests/it/extension_manifest.rs`: versions and ranges, also too long ones and pre-releases; `HostRequirement::check` for ranges that include, precede, and follow the host interface, with `WhisperTooOld` and `ExtensionTooOld`; texts with control and direction characters; addresses with credentials; `installed_at`, and ids whose parts no folder can be named.
- [X] T005 Implement T004 in `crates/domain/src/extension/{version,manifest}.rs`: `data-model.md` `Manifest.id`, `Manifest.version`, `Manifest.kind`, `Manifest.host`, `Manifest.name`, `Manifest.description`, `Manifest.license`, `Manifest.homepage`, `HostInterface`.
- [X] T006 [P] Extend `crates/domain/tests/it/policy.rs`, then implement `crates/domain/src/policy/publisher.rs`, and `with_publishers`, `publishers`, and `publisher` in `crates/domain/src/policy/set.rs`, and their lines in `crates/domain/src/policy/fingerprint.rs`: `data-model.md` `Publisher.name`, `Publisher.keys`; an admin's key may be a publisher's; the fingerprint without publishers is the one of before, as a fixed value (research R5).

### Policy file

- [X] T007 Extend `crates/application/tests/it/` policy tests with every problem of contracts/manifest.md *policy/publishers.toml*, each with its position, then implement `kind = "publishers"` in `crates/application/src/policy/{schema,validate}.rs` and `crates/application/src/policy.rs`; table in `docs/guide/policy.md`, which the existing test compares.

### Ports, fakes, adapters

- [X] T008 Define `PackageFiles`, `ModuleReader`, `PackageSeal`, `PackagePlace`, and their errors in `crates/application/src/extensions.rs` and `crates/application/src/extensions/ports.rs`, as contracts/library-api.md; fakes in `crates/testkit/src/fakes/`, conformance suites in `crates/testkit/src/conformance/{package_files,module_reader,package_seal,package_place}.rs`, and the fakes run through them in `crates/testkit/tests/it/`.
- [X] T009 Change `SignatureVerifier::verify` to take `SignedContent` in `crates/application/src/repository/{ports,verify}.rs`, with its fake and its suite `crates/testkit/src/conformance/signature_verifier.rs`: a commit's signature is none for a package and the reverse; each byte of a package's signature changed is refused; then `crates/adapter-signing/src/lib.rs` (research R3, R4).
- [X] T010 [P] Test signatures by the real `ssh-keygen` for each key type that needs no device in `crates/adapter-signing/tests/it/`, on every desktop platform; a security key's signature as a fixed example, made in software by `testkit`.
- [X] T011 [P] Write `crates/testkit/src/packages.rs`: builds and signs packages in memory and on disk, and modules of any shape, the hostile ones of research R7 and R18 among them.
- [X] T012 Run `crates/adapter-wasm/tests/it/` against the suite, with: each version-2 feature accepted and each later proposal refused; components; each limit of `data-model.md` `ModuleLimits.TYPES`, `ModuleLimits.ITEMS`, `ModuleLimits.WORK` at and one beyond; both ways of `work`, counted and not, giving one verdict; results in order. Then implement `crates/adapter-wasm/src/{lib,work}.rs`, with `ModuleLimits.AT_ONCE`.
- [X] T013 [P] Run the suite `package_files` on `PackageFolder` in `crates/adapter-config/tests/it/`, with links, and on Unix pipes, then implement the reading half of `crates/adapter-config/src/package.rs`: stops at the number of files and of folders; never follows a link.
- [X] T014 [P] Run the suite `package_files` on `CommitPackages` in `crates/application/tests/it/`, then implement `crates/application/src/extensions/commit.rs` over `SiteRepository`; share the walk with `crates/application/src/index/commit_content.rs` where that stays simple.

### The check

- [X] T015 Add the new `ProblemCode`s of `data-model.md` *Reasons* to `crates/application/src/configuration/problem.rs`; write `crates/application/tests/it/extension_manifest.rs` for every setting, reserved setting, and several problems at once with positions and suggestions; implement the manifest's schema, `data-model.md` `Manifest.schema` included, and its reading in `crates/application/src/extensions/manifest.rs` with `crates/application/src/configuration/walk.rs`.
- [X] T016 Write `crates/application/tests/it/extension_check.rs`: each reason of `data-model.md` *Reasons* that a package can have, alone and with others, in the *Order of the checks*; `PackageLimits.MODULE`, `.FILE`, `.MANIFEST`, `.SIGNATURE`, `.PACKAGE`, `.FILES` at and one beyond, with nothing read beyond (the fake records what is read); names that control a terminal are shown escaped; `CheckedPackage::read` after a change; trust with, without, and with the wrong publisher, and the lines that the help gives, which are then parsed as policy and accepted.
- [X] T017 Implement T016 in `crates/application/src/extensions/{check,list,module}.rs`: `data-model.md` `PackageLimits.MODULE`, `PackageLimits.FILE`, `PackageLimits.MANIFEST`, `PackageLimits.SIGNATURE`, `PackageLimits.PACKAGE`, `PackageLimits.FILES`; `CheckedPackage.manifest`, `CheckedPackage.files`, `CheckedPackage.signer`, `CheckedPackage.trust`, `CheckedPackage.size`; only this makes a `CheckedPackage`.
- [X] T018 Add both metrics to `crates/application/src/telemetry/catalogue.rs` and `docs/contributing/observability.md`, and the span; test in `crates/application/tests/extension_telemetry.rs`, also that no id is a label and no content is in a log.

**Checkpoint**: a package can be checked completely; nothing uses it yet.

---

## Phase 3: User Story 1 - Install only what a trusted publisher made (P1) 🎯 MVP

**Goal**: `whisper extension install` places a checked package in the working copy, or changes nothing.

**Independent Test**: install a package signed by a trusted publisher; change a byte, remove the signature, or use a foreign key, and each install is refused with its own reason and an unchanged working copy.

- [X] T019 [P] [US1] Run the suite `package_place` on `GixRepository` in `crates/adapter-git/tests/it/`: exactly the files given; `Occupied`, `Busy`, `Source`, and `Io`; stopped after each step, then `recover`; the two files with rules missing, present, and present with the administrator's own lines; `git add` by the real Git with the settings of research R12.
- [X] T020 [US1] Implement T019 in `crates/adapter-git/src/package.rs` (research R11, R12).
- [X] T021 [P] [US1] Write `crates/application/tests/it/extension_install.rs`: each `InstallOutcome` and `InstallError`; an interrupted install is recovered first; nothing is placed after any failed check; an installed package that is damaged is replaced only when told, with its version unknown; an older version is installed like any other, only by replacing; a source that changes between check and copy.
- [X] T022 [US1] Implement T021 in `crates/application/src/extensions/install.rs`.
- [X] T023 [US1] Write `crates/whisper/tests/it/extension_install.rs`: both formats and every exit status of contracts/whisper-cli.md; every byte of every file of a small package changed, each file added, removed, and renamed (SC-001); the repository compared before and after each refusal, with the process killed at moments of the copy too (SC-002); one install and one commit (SC-003); `HEAD`, the branches, and Git's index are as before after an install (FR-020); a folder inside `extensions/`.
- [X] T024 [US1] Implement `whisper extension install` in `crates/whisper/src/{cli,extension}.rs` and `crates/whisper/src/extension/{install,report}.rs`, and its part of `docs/schemas/extension-report.schema.json`, against which the tests check every JSON report.

**Checkpoint**: US1 works on its own.

---

## Phase 4: User Story 2 - Never load what does not pass, every time (P1)

**Goal**: a server's start and `whisper validate` check every installed package.

**Independent Test**: commit two good packages and one with a changed byte: two are loaded, one is reported, and the site is served; without the publisher's key none is loaded.

- [X] T025 [P] [US2] Write `crates/application/tests/it/extension_installed.rs`: none, several, strangers under `extensions/`, `wrong-place`, names in order, modules handed over as `data-model.md` `ModuleLimits.TOGETHER` says, the same result from a folder and a commit; then implement `crates/application/src/extensions/installed.rs`: `InstalledExtensions.loaded`, `InstalledExtensions.refused`.
- [X] T026 [US2] Extend `crates/domain/tests/it/` and `crates/application/tests/it/` tests of the state and the start, then change `StateFingerprint::of` in `crates/domain/src/configuration/state.rs` and `crates/application/src/serving/start.rs`: the policy of the served commit decides; a refused package never stops a start; the fingerprint changes with a package, its refusal, and the reason (research R14).
- [X] T027 [US2] Write `crates/whisper/tests/it/extension_load.rs`: the output and JSON of `serve` and `validate` as contracts/whisper-cli.md; a changed byte, a withdrawn key, a file left out by Git, an unfinished install, and `--site` with a folder that is no repository; the working copy differing from the commit; then change `crates/whisper/src/{serve,validate}.rs` and `docs/schemas/serve.schema.json`.

**Checkpoint**: US1 and US2 work: the security of packages is complete.

---

## Phase 5: User Story 3 - Know whether a package is good before anyone installs it (P2)

**Goal**: `whisper extension validate`, with and without a site.

**Independent Test**: a package with several mistakes gives all of them at once, each at its place; corrected, it is described.

- [X] T028 [US3] Write `crates/whisper/tests/it/extension_validate.rs`: every line and field of contracts/whisper-cli.md; with `--site` and without; no network and no site needed; a folder that does not exist, a file instead of a folder, a root folder with very many files; names and texts that try to control the terminal (FR-029).
- [X] T029 [US3] Implement it in `crates/whisper/src/cli.rs` and `crates/whisper/src/extension/{validate,report}.rs`, with its part of `docs/schemas/extension-report.schema.json`.
- [X] T030 [P] [US3] Write `docs/guide/extensions.md`: the package, every setting of the manifest, limits, all problems with what to do, and what a signature does not say (FR-013); a test in `crates/application/tests/it/` compares its tables with the schema and the problem codes (FR-008, SC-004).

---

## Phase 6: User Story 4 - Refuse what this version cannot run (P2)

**Goal**: compatibility decides installs and loads alike.

**Independent Test**: three packages whose ranges include, precede, and follow this interface: only the first is installed and loaded.

- [X] T031 [US4] Write the three cases for `install`, `serve`, and `validate` in `crates/whisper/tests/it/extension_{install,load,validate}.rs`, with both versions and who has to be updated in each report; correct what they show in `crates/application/src/extensions/check.rs`.

---

## Phase 7: User Story 5 - Sign a package as its publisher (P2)

**Goal**: `whisper extension seal`, and signing with `ssh-keygen`.

**Independent Test**: from an unsigned folder and a new key, follow the documented steps; the result validates and installs.

- [X] T032 [P] [US5] Run the suite `package_seal` on `PackageFolder` in `crates/adapter-config/tests/it/`, stopped between removing the signature and writing the list as well; then implement the writing half of `crates/adapter-config/src/package.rs`.
- [X] T033 [US5] Write `crates/application/tests/it/extension_seal.rs` for each `SealOutcome` and error, nothing written with any problem; then implement `crates/application/src/extensions/seal.rs`.
- [X] T034 [US5] Write `crates/whisper/tests/it/extension_seal.rs`: the line that the command shows is run as shown, also for a folder with a space in its name, with the real `ssh-keygen`; then validate and install; no file but the list and the signature touched; then implement `crates/whisper/src/extension/seal.rs` with its part of the schema.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T035 Write `crates/whisper/tests/it/extension_timing.rs`: 20 extensions of 1 MB add under 200 ms, and a site of 1,000 posts starts within 1 s; a site without extensions starts as fast as with the commit before this feature, within the noise of the measurement; idle under 50 MB with them; a start with 20 hostile extensions adds at most 128 MB (SC-005, SC-008); the largest package validated in under 2 s and 128 MB (SC-006); a million damaged and random packages with the real adapters, without a crash or a case over a second (research R17). Property tests of 256 cases for each kind of damage among the ordinary tests. Record all numbers in `specs/020-extension-packages/research.md`; stop and ask the user if SC-005 is not met.
- [X] T036 [P] Add the benchmark `extensions/check` in `crates/whisper/tests/benchmarks/extensions.rs`; the existing `serving/request` is unchanged.
- [X] T037 [P] Test that one package with a fixed key and contents has the same text, signature check, and fingerprint on every platform, as fixed values, in `crates/whisper/tests/it/extension_validate.rs` (SC-007).
- [X] T038 [P] Update `docs/{usage,policy,configuration,observability,engineering-standards,changelog}.md` and `docs/features.md` where features 21 and 25 build on this: commands, statuses, a signer rule for `extensions/*` as an example, how the action `extension.manage` relates to an install (the signed commit is what the policy judges), dependencies, and that earlier versions refuse a policy with publishers.
- [X] T039 Update `docs/arc42/` sections 04 to 12 as row 22 of the plan says, with AD-073 to AD-076 and TD-41 to TD-43; `docs/arc42/workspace.dsl` and `docs/flows/WhisperCMS-Flow-Server-Startup.puml`; run `cargo make generate-diagrams` and `cargo make check-diagrams`.
- [X] T040 Go through `quickstart.md` by hand with a release build; correct what differs.
- [X] T041 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS, and the same in the Linux container with clippy for Windows; coverage 100 % on both.

---

## Dependencies & Execution Order

- T001 first. T002–T006 need only T001; T007 needs T006; T008 needs T003 and T005; T009 needs T008's module layout; T010 needs T009 and T011; T012–T014 need T008 and T011; T015–T018 need all of these in order.
- **US1** needs phase 2. **US2** needs phase 2, and T020 for `unfinished`. **US3** needs T024's report. **US4** needs US1 to US3, as it tests all three commands. **US5** needs phase 2; its test of installing needs US1.
- Phase 8 comes last; T036 to T038 can run side by side.

### Parallel examples

- Phase 2: T002, T004, T006 side by side; then T010 to T014 in different crates.
- US1: T019 and T021. US5: T032 beside T030.

## Implementation Strategy

1. **MVP**: phases 1 to 3. Packages can be installed safely, signed by `testkit` or by hand.
2. Phase 4 makes the check hold on every load; only with it is IX.10 fulfilled.
3. Phases 5 to 7 serve those who write extensions.
4. Timing (T035) is tried early, right after T027, as SC-005 is the goal at risk.
