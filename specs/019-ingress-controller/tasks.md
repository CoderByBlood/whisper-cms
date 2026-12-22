---

description: "Tasks for feature 019: Ingress controller with HTTPS and HTTP/2"
---

# Tasks: Ingress Controller with HTTPS and HTTP/2

**Input**: Design documents from `/specs/019-ingress-controller/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. P1: US1, US2, US3, US6, US7; P2: US8, US4; P3: US5.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US8)

## Path Conventions

- **Restored work:** "restore" takes the named files from the stash of the first version (commit `3996fd6d`; new files are
  in its third parent), and reviews them against the contracts of this version. The stash is never dropped by a task. Restored tests are
  run against code without the behaviour they check where the two can be told apart.
- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests;
  no `#[cfg(test)]` in `src/`. Tests that capture telemetry with `testkit::telemetry::capture` are
  in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included. Paths in messages are compared
  with `\` written as `/`.
- **Visitors in tests:** tests connect from `127.0.0.1`. Tests of an untrusted machine trust nobody; tests of several
  visitors send `X-Forwarded-For`. No test asks an authority or a host outside this machine.
- **Time in tests:** laws of time are tested with times as values. Tests over HTTP never assert that something took
  less than a machine under load may need.
- **Coverage:** every platform reaches 100 % on its own; error paths have fixed tests, not only
  generated ones; run `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Restore the benchmark `serving/request` in `crates/whisper/tests/benchmarks/serving.rs` against today's `Server`, and record its count before this feature in `specs/019-ingress-controller/research.md` (SC-005).
- [X] T002 Add the dependencies of the plan's register to `Cargo.toml`, and create `crates/adapter-acme/` (`Cargo.toml`, `src/lib.rs`, `tests/it/main.rs`); three reviewed skips in `deny.toml`; `instant-acme`, `rustls`, and `tokio-rustls` in `crates/xtask/banned-core-crates.toml`, with its test; `cargo deny check` passes.

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules as pure types, the ports, and one way in with no rule applied yet.

- [X] T003 [P] Restore `crates/domain/tests/it/{visitor_address,rate_limit,cors_rules}.rs`, then `crates/domain/src/ingress.rs` and `crates/domain/src/ingress/{rate,visitor,cors}.rs`, with what they need in `crates/domain/src/{redirect,configuration/invalid}.rs`: `data-model.md` `RateLimit.requests_per_minute`, `RateLimit.burst`, `TrustedProxies.networks`, `CorsRule.path`, `CorsRule.origins`, `CorsRules.rules`, `VisitorAddress`, `Origin` (SC-002).
- [X] T004 [P] Write `crates/domain/tests/it/serving_way.rs`: `HostName::parse` with each error; `SiteHosts::role`; and `ServingWay::of` for every combination of `listen`, `http_listen`, certificate, `behind_proxy`, additional hosts, and base address, against the table of contracts/configuration.md written out in the test (SC-008, first half); every problem at once.
- [X] T005 Extend `crates/domain/tests/it/configuration.rs`, and implement T004 in `crates/domain/src/serving_way.rs` (new) and `crates/domain/src/configuration/{site,settings,fingerprint}.rs`: `data-model.md` `ServerSettings.listen`, `ServerSettings.http_listen`, `ServerSettings.certificate`, `ServerSettings.behind_proxy`, `ServerSettings.additional_hosts`, `CertificateSource::Own.chain`, `CertificateSource::Own.key`, `CertificateSource::Automatic.contact`, `CertificateSource::Automatic.authority`, `CertificateSource::Automatic.authority_root`, `HostName.text`; and the site's `rate_limit` and `cors` with the contract's fingerprint rule (FR-021, FR-024, FR-029).
- [X] T006 [P] Write `crates/domain/tests/it/certificate.rs`: `CertificateFacts::renew_from` and `state` on both sides of each limit; `CertificatePair`'s `Debug`; `Attempts::due` and `failed`, with the four laws of `data-model.md` `Attempts` as properties and the schedules of research R19 as fixed cases.
- [X] T007 Implement T006 in `crates/domain/src/certificate.rs` (new): `data-model.md` `CertificateFacts.names`, `CertificateFacts.issuer`, `CertificateFacts.not_before`, `CertificateFacts.not_after`, `CertificatePair`, `Attempts.failures`, `Attempts.not_before`.
- [X] T008 Define the ports `CertificateUse`, `CertificateFiles`, and `CertificateAuthority` with their errors in `crates/application/src/certificates/{ports,error}.rs` (new; contracts/library-api.md); write a conformance suite for each in `crates/testkit/src/conformance/certificate_{use,files,authority}.rs` and a fake in `crates/testkit/src/fakes/certificate_{use,files,authority}.rs`, and run the suites against the fakes in `crates/testkit/tests/`.
- [X] T009 Add `IngressRules`, `Listening`, and the new fields of `Limits`, and change `Server::{bind,on,run}` in `crates/adapter-http/src/server.rs`; restore `Admitted` in `crates/adapter-http/src/ingress.rs`, which only that module can make, with the checks of feature 18 (FR-001); adapt `crates/adapter-http/tests/it/support.rs`, `crates/whisper/src/serve.rs`, and the benchmark. Every other test of feature 18 passes unchanged (SC-006).

**Checkpoint**: The server answers as before, through the ingress controller.

---

## Phase 3: User Story 1 — Bad requests never reach the site (Priority: P1) 🎯 MVP

**Goal**: Invalid requests are refused in one fixed order.

**Independent Test**: quickstart 2.

- [X] T010 [US1] Restore `crates/adapter-http/tests/it/ingress.rs` (contracts/http.md rows 2 and 4 to 9, without 421 and CORS): every refusal with its status, headers, and body; the fake site is asked for nothing (SC-001); both sides of each limit; several faults in the order of research R3 (FR-006).
- [X] T011 [US1] Restore what makes T010 pass in `crates/adapter-http/src/ingress/check.rs`, `crates/adapter-http/src/pages.rs`, and `crates/adapter-http/src/connection.rs` (FR-002 to FR-007).

---

## Phase 4: User Story 2 — One visitor cannot use the site up (Priority: P1)

**Goal**: Each visitor address has an allowance, at most 100 connections, and a share of the workers.

**Independent Test**: quickstart 3.

- [X] T012 [P] [US2] Restore the `[rate_limit]` part of `crates/application/tests/it/ingress_config.rs`, then of `crates/application/src/configuration/{ingress,schema,validate}.rs`, the starter file in `crates/adapter-config/src/render.rs` with its test, and `docs/guide/configuration.md`; `data-model.md` `RateLimit.requests_per_minute`, `RateLimit.burst` (FR-010, FR-020).
- [X] T013 [P] [US2] Restore `crates/adapter-http/tests/it/rate_limit.rs` (FR-008 to FR-012), and add FR-042: one visitor with more slow answers than `Limits::visitor_answers` while another is answered at once; unfinished answers above `Limits::visitor_unfinished` wait and are then answered; visitors named by a proxy each have their own.
- [X] T014 [US2] Restore `crates/adapter-http/src/ingress/visitors.rs`, and implement T013 there and in `crates/adapter-http/src/{respond,stream}.rs` (research R4, R5, R7, R16).

---

## Phase 5: User Story 3 — Limits hold for visitors, not for the proxy (Priority: P1)

**Goal**: The visitor address comes from trusted proxies and from nobody else.

**Independent Test**: quickstart 4.

- [X] T015 [US3] Restore the `server.trusted_proxies` part of `crates/application/tests/it/server_settings.rs`, then of `crates/application/src/configuration/{schema,validate}.rs`, the starter settings in `crates/adapter-config/src/render.rs` with its test, and `docs/guide/configuration.md`; `data-model.md` `TrustedProxies.networks` (FR-014).
- [X] T016 [US3] Restore `crates/adapter-http/tests/it/proxies.rs`, `crates/whisper/tests/it/serve_ingress.rs`, and the warning's test in `crates/adapter-http/tests/telemetry_refusals.rs` (FR-013, FR-015, SC-007), then what makes them pass in `crates/adapter-http/src/ingress.rs` and `crates/whisper/src/serve.rs` (research R6).

---

## Phase 6: User Story 6 — Visitors are protected without a proxy (Priority: P1)

**Goal**: HTTPS with one's own certificate, and no way to serve others unencrypted.

**Independent Test**: quickstart 8 to 10 and 12.

- [X] T017 [P] [US6] Extend `crates/application/tests/it/server_settings.rs` for `http_listen`, `additional_hosts`, `behind_proxy`, `[server.certificate]`, and `[server.automatic_certificate]` (contracts/configuration.md): defaults, every problem with its place, refused terms with their address, both certificates, paths relative to the settings file.
- [X] T018 [US6] Implement T017 in `crates/application/src/configuration/serving.rs` (new) and `crates/application/src/configuration/{schema,validate}.rs`, reading the fields of `data-model.md` `ServerSettings` and `CertificateSource`; the starter settings in `crates/adapter-config/src/render.rs` with its test; `docs/guide/configuration.md` (FR-030, FR-033, FR-036). `whisper validate` also reports the problems of `ServingWay::of`.
- [X] T019 [P] [US6] Write `crates/adapter-secrets/tests/it/pem_files.rs`: the conformance suite of `CertificateFiles`, and a key file that others may read, for each of its rights; implement it in `crates/adapter-secrets/src/pem.rs` (new), with the rule of `keys.rs` in one place (FR-030).
- [X] T020 [P] [US6] Write `crates/adapter-http/tests/it/certificates.rs`: the conformance suite of `CertificateUse` against `ServingCertificates`, with certificates made by `rcgen` for each error of FR-031, a wildcard, a private authority, RSA and ECDSA keys; a new pair is used by the next connection while an open one goes on.
- [X] T021 [US6] Implement T020 in `crates/adapter-http/src/tls.rs` and `crates/adapter-http/src/tls/certificate.rs` (new; research R17).
- [X] T022 [US6] Write `crates/adapter-http/tests/it/https.rs` (contracts/http.md, Connections; FR-023, FR-025, FR-027 to FR-029, FR-043): each row, with greetings for TLS 1.0, 1.1, and weak suites written byte by byte; early data not offered; 421, additional hosts, and the health address; HSTS on every answer and absent where the contract says; every row of T010 again over HTTPS; behind a proxy, another machine, as research R13 stands in for one, is closed with nothing sent.
- [X] T023 [US6] Implement T022 in `crates/adapter-http/src/tls/handshake.rs` (new) and `crates/adapter-http/src/{server,connection,respond}.rs` and `crates/adapter-http/src/ingress/check.rs` (research R14).
- [X] T024 [P] [US6] Write `crates/adapter-http/tests/it/plain_port.rs` (contracts/http.md, The plain port; FR-026): the redirect for any host, path, and query, never to the host asked for; a base address with a port; every check before it; a token waited for, and one that is not; stopping both ports.
- [X] T025 [US6] Implement T024 in `crates/adapter-http/src/plain.rs` (new) and `crates/adapter-http/src/server.rs`.
- [X] T026 [US6] Write `crates/application/tests/it/keep_certificate.rs` for one's own certificate, with fakes and a clock as a value (FR-031, FR-032, FR-038): start with each error; replaced files; half-replaced ones; unusable ones told once and the old kept; the daily warning and the error of the last seven days.
- [X] T027 [US6] Implement T026 in `crates/application/src/certificates/keep.rs` (new; research R21).
- [X] T028 [US6] Write `crates/whisper/tests/it/serve_https.rs`: `whisper serve` with one's own certificate, its output in both formats, each reason of `refused`, files replaced while it runs, and the second half of SC-008: every combination is started, and those that start are asked through a network address of this machine, as research R13 says.
- [X] T029 [US6] Implement T028 in `crates/whisper/src/serve.rs` and `crates/whisper/src/certificate.rs` (new), with the thread of research R21; extend `docs/schemas/serve.schema.json`.

**Checkpoint**: A server open to others is encrypted, or does not start.

---

## Phase 7: User Story 7 — Certificates take care of themselves (Priority: P1)

**Goal**: Certificates are obtained and renewed with no one's help.

**Independent Test**: quickstart 11.

- [X] T030 [US7] Write the test authority in `crates/testkit/src/acme.rs` (new), over HTTPS on a loopback port, with both proofs, renewal information, short lifetimes, refusals, rate limits, and slow or wrong answers; where it looks for each host name is told to it, as no name leads to a test. With it, a small answerer that shows the proofs given to the fake `CertificateUse`, so that `adapter-acme` is tested without `adapter-http`; its own contract tests in `crates/testkit/tests/`.
- [X] T031 [US7] Run the conformance suite of `CertificateAuthority` in `crates/adapter-acme/tests/it/authority.rs` against T030: each error of contracts/library-api.md, both proofs by turns, a private root, a renewal that names what it replaces, `withdraw` on every way out, time limits; and that no error, log line, or span holds a key or the account (FR-037).
- [X] T032 [US7] Implement T031 in `crates/adapter-acme/src/{lib,order,proof}.rs` (research R18; FR-033, FR-034).
- [X] T033 [US7] Extend `crates/application/tests/it/keep_certificate.rs` for automatic certificates (FR-035, FR-037, research R19, R20): first one, stored one used without asking, renewal from a third or by advice, each failure, an attempt stored before it is made, restarts at any moment, changed names and authority, a store that cannot be opened, a newer `Kept.format`.
- [X] T034 [US7] Implement T033 in `crates/application/src/certificates/keep.rs` and `crates/application/src/secrets/use_cases.rs` (`CertificateKeeper`), with `data-model.md` `Kept.format`, `Kept.authority`, `Kept.names`, `Kept.account`, `Kept.pair`, `Kept.attempts`; `SecretName::automatic_certificate` in `crates/domain/src/secrets/name.rs`; `whisper secret set` refuses it in `crates/whisper/src/secret.rs`, with tests; `docs/guide/secrets.md`.
- [X] T035 [US7] Answer the authority's `acme-tls/1` greeting in `crates/adapter-http/src/tls/handshake.rs`, with tests in `crates/adapter-http/tests/it/https.rs`: only while a proof waits, only for its name, and no request is taken on that connection (FR-034).
- [X] T036 [US7] Write `crates/whisper/tests/it/serve_automatic.rs` and implement it in `crates/whisper/src/{serve,certificate}.rs`: from a local site to HTTPS by three settings and one start (SC-009); a second start without asking; no authority at the first start, where nothing is served and the reason is told; a stop during an attempt.

---

## Phase 8: User Story 8 — Pages load over one connection (Priority: P2)

**Goal**: HTTP/2 over HTTPS, with every check and against every known attack.

**Independent Test**: quickstart 9; spec, User Story 8.

- [X] T037 [US8] Write `crates/adapter-http/tests/it/http2.rs` (FR-039, FR-040, contracts/http.md, HTTP/2): the protocol chosen from what the client offers; no HTTP/2 in plain text; 50 files over one connection; the tables of T010 and T022 again, with equal answers; `:authority` and `Host`; a body ends its request only; allowances over one connection; stopping with requests in progress.
- [X] T038 [US8] Implement T037 in `crates/adapter-http/src/{connection,respond}.rs` and `crates/adapter-http/src/ingress/check.rs` (research R15).
- [X] T039 [US8] Write in `crates/adapter-http/tests/it/http2_limits.rs` (new) one test for each row of research R15 (FR-041), with a client that writes frames itself: the connection is closed, others are answered; and one for what must not be closed: a long download, a browser that leaves a page, a quiet connection within its time.
- [X] T040 [US8] Implement T039 in `crates/adapter-http/src/budget.rs` (new) and `crates/adapter-http/src/{connection,stream}.rs`.

---

## Phase 9: User Story 4 — Let another website use this one's content (Priority: P2)

**Goal**: CORS rules from `site.toml`.

**Independent Test**: quickstart 5 and 6.

- [X] T041 [P] [US4] Restore the `[[cors]]` part of `crates/application/tests/it/ingress_config.rs`, then of `crates/application/src/configuration/{ingress,schema,validate}.rs`, the starter file in `crates/adapter-config/src/render.rs` with its test, and `docs/guide/configuration.md`; `data-model.md` `CorsRule.path`, `CorsRule.origins`, `CorsRules.rules` (FR-016).
- [X] T042 [US4] Restore `crates/adapter-http/tests/it/cors.rs`, adding HTTPS with both protocols and 421, then `crates/adapter-http/src/ingress/cors.rs`, and the rule end to end in `crates/whisper/tests/it/serve_ingress.rs` (FR-016 to FR-019; research R8).

---

## Phase 10: User Story 5 — See what is refused (Priority: P3)

**Goal**: Every refusal, handshake, and attempt is counted under its own reason, and no visitor is named.

**Independent Test**: spec, User Story 5.

- [X] T043 [US5] Restore `crates/adapter-http/tests/telemetry_refusals.rs`, and extend it for research R11 and R22: each outcome of a request, with `protocol`; each `reason` of a refused connection; each `outcome` of a handshake; and that no address, host, origin, or name asked for is in anything recorded (FR-022, FR-044). Write `crates/application/tests/certificate_telemetry.rs` for the certificate's gauge, attempts, warnings, and errors (FR-038).
- [X] T044 [US5] Implement T043 in `crates/application/src/telemetry/catalogue.rs`, `crates/application/src/certificates/keep.rs`, and `crates/adapter-http/src/{respond,connection,server}.rs`, `crates/adapter-http/src/tls/handshake.rs`; update `docs/contributing/observability.md`.

---

## Phase 11: Polish & Verification

- [X] T045 Restore and extend `crates/whisper/tests/it/serve_timing.rs`: SC-003; SC-004, also over HTTPS; SC-010 with three renewals under load; SC-011 for both protocols and the idle server; SC-013 for each attack. Record the values in research.md.
- [X] T046 Run `serving/request` again in the Linux container and compare it with T001 (SC-005); record it in research.md, and correct the code if it costs 5 % or more.
- [X] T047 Run `testssl.sh`, `h2spec`, and Pebble in the Linux container (SC-012, quickstart 11 and 13); correct what they find, and record versions and results in research.md.
- [X] T048 [P] Write `docs/guide/https.md` (the four ways; opening a server step by step; certificates; ports below 1024; the key file's rights on Windows; what the operator takes on with a proxy), and restore and update `docs/guide/usage.md`, `docs/changelog.md` (first, that a server open to others in plain text no longer starts), and `docs/contributing/engineering-standards.md`, with the tests that check these documents.
- [X] T049 [P] Restore and update `docs/arc42/` sections 03 and 05 to 12 as row 22 of the plan says, with the debts it lists; `docs/arc42/workspace.dsl`, `docs/flows/WhisperCMS-Flow-Server-Delivery.puml`, and a new flow for certificates; `cargo make generate-diagrams`, then `cargo make check-diagrams`.
- [X] T050 Go through `specs/019-ingress-controller/quickstart.md` by hand with a release build, and correct what differs.
- [X] T051 Run the gates from a clean coverage state: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS, the full gate in the Linux container, and clippy for Windows; fix what fails.

---

## Dependencies & Execution Order

- Setup → Foundational → US1 → US2 → US3 → US6 → US7 → US8 → US4 → US5 → Verification.
- In Foundational: T005 after T003 and T004; T007 after T006; T008 after T005 and T007; T009 after T005.
- US6 needs US1 to US3, whose checks and trusted proxies it uses. US7 needs US6's ports and certificates in use. US8 needs US6's
  encryption. US4 could follow US1; it comes later by priority. US5 needs the refusals of all.
- Within a story, each test comes before the code it covers.

### Parallel Opportunities

- Foundational: T003, T004, and T006. US2: T012 and T013. US6: T017, T019, and T020, later T024.
- Verification: T048 and T049. Timing tests and benchmarks run alone.

## Implementation Strategy

1. **MVP**: Setup, Foundational, and US1: nothing unchecked reaches the site.
2. US2 and US3: limits that hold for visitors, also behind a proxy.
3. US6 and US7: nobody is served unencrypted, and certificates take care of themselves. From here the safety goal is met.
4. US8, US4, and US5 add speed, other origins, and sight of refusals.
5. Nothing is released before Phase 11 passes.
