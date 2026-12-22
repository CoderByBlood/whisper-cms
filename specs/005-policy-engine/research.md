# Research: Identities, Roles, and Policy Engine

Decisions taken while planning feature 05. Each lists the decision, why, and what else was
considered. Probes were run on macOS with the pinned toolchain on 2026-12-17.

## R1. Cedar is the evaluator; TOML is translated into it

- **Decision:** A new adapter crate, `adapter-policy`, implements a `PolicyEngine` port with
  `cedar-policy` 4.16 (default features off). It translates the validated TOML policy set into
  Cedar policies and entities, parses and validates the owner's `.cedar` files against a Cedar
  schema generated from the action catalogue, and evaluates every question with Cedar's
  `Authorizer` over both sets of policies together (spec Clarifications).
- **Probe:** with 1,000 admin identities in one role and resource attributes passed as request
  context, one decision took 1.2 µs on average in a release build and 6.8 µs in a debug build (SC-003 asks under 10 µs, for release builds; tests in debug and coverage builds allow ten times the bound).
  Parse and validation errors carry byte offsets; the response names the policies that decided.
- **Implementation note:** Cedar's cost grows with the policies it evaluates, about 0.4–1 µs per
  policy in release, so evaluating every policy for every question was too slow (55 µs in release
  for 150 policies). The compiled form therefore prepares, once, the generated policies for each
  held role set (admins and system identities) and each action, and the owner's Cedar policies
  for each action; a question evaluates only those. Entity type names are parsed once. The timing
  test (`crates/adapter-policy/tests/timing.rs`) uses a representative shape, 1,000 identities and
  50 roles in chains of 5 with 3 grants each: compile 19 ms, average 2.45 µs, 99th percentile
  5.7 µs in release; 92 ms, 18.5 µs, and 45 µs in debug. An adversarial chain of 49 roles that all
  grant `content.edit` takes about 24 µs in release; feature 10's benchmarks take this over.
- **Rationale:** Cedar is designed for exactly this (role hierarchies, `permit` and `forbid`,
  conditions on attributes), is analysable, written in Rust, Apache-2.0, and maintained by the
  Cedar project. Keeping it in an adapter follows arc42 (the policy engine is an outbound adapter)
  and keeps `domain` and `application` free of it.
- **Alternatives:** evaluating TOML grants ourselves (simpler, but the user chose Cedar as the
  authority, and Cedar files need a Cedar evaluator anyway); OPA/Rego (Go, needs a sidecar or a
  WebAssembly build of the evaluator); Casbin (string-typed models, no schema validation).

## R2. Cedar does not build for mobile targets without the platform SDKs

- **Finding:** `cedar-policy-core` depends unconditionally (except on `wasm32`) on `stacker`,
  whose `psm` dependency compiles assembly for the target with a C compiler. Building for
  `aarch64-apple-ios` fails without Xcode's iOS SDK, and the Android targets need the NDK. The
  `mobile` guardrail is designed to need neither (docs/contributing/engineering-standards.md), and this
  machine has only the Command Line Tools.
- **Decision (proposed, needs the user's approval with the plan):** `adapter-policy` is built and
  tested on macOS, Windows, and Linux now and is **not** added to `admin-client-crates`. Everything
  that decides what policy means apart from evaluation stays in `domain` and `application`, which
  keep building for every mobile target: the catalogue, identities, the TOML schema and
  validation, the constitution invariants (R5), and the fingerprint. `adapter-policy` joins
  `admin-client-crates` in the first admin-client feature that sets up mobile CI with the
  platform SDKs (41), which Principle XVIII.5 already ties mobile testing to. Recorded in
  Complexity Tracking and as technical debt TD-15.
- **Rationale:** No admin client exists before feature 41, so nothing on a mobile platform uses
  the engine yet; `psm` supports the mobile architectures once an SDK is present, so the gap is the
  CI environment, not the platform. Installing Xcode and the NDK in every local check would break
  the guardrail's promise that it runs anywhere.
- **Alternatives:** install the iOS SDK and Android NDK in CI now and make the `mobile` guardrail
  require them (works on CI runners, fails on machines without Xcode or the NDK, including this
  one); patch `stacker` out of Cedar (a fork to maintain); evaluate TOML grants without Cedar on
  mobile (two evaluators that could disagree, against "the Cedar runtime is the authority").

## R3. Where policy files live and how they are found

- **Decision:** A `policy/` directory at the root of the site repository. Every `*.toml` file in it
  is a policy file with `schema` and `kind` (`roles` or `identities` in this release); every
  `*.cedar` file is a Cedar policy file. Any other entry (another extension, a subdirectory, a
  link) is a problem. Files are read in byte order of their names, but nothing depends on that
  order (FR-013). `whisper init` writes `policy/roles.toml` and `policy/identities.toml`.
- **Rationale:** One directory keeps policy reviewable as a unit and lets later kinds (signers in
  08, approvals in 58) add files without new locations. Kinds in the files, not in their names,
  let owners split roles across files.
- **Alternatives:** policy sections inside `site.toml` (mixes who-may-do-what with site settings,
  and policy changes deserve their own signer rules in 08); fixed file names only (no room for
  later kinds or split files).

## R4. The TOML form

```toml
# policy/roles.toml
schema = 1
kind = "roles"

[roles.author]
description = "Writes and publishes their own posts."
includes = ["contributor"]
grants = [
  { action = "content.publish", own = true, kinds = ["post"] },
  { action = "media.upload" },
]
```

```toml
# policy/identities.toml
schema = 1
kind = "identities"

[admins.ana]
name = "Ana Example"
roles = ["administrator"]
# disabled = true

[systems.server]
roles = ["server"]

[extensions."*"]
roles = ["extension"]
```

- **Decision:** A grant names one `action` and may limit it with `own` (the item's owner is the
  acting identity), `kinds` (item kinds), and `statuses` (publication statuses). Conditions apply
  only to item actions; on a site action they are a problem. `includes` lists other roles.
  Identities are grouped by kind; the key is the name (`ana` is `admin:ana`). Extension keys are
  extension identifiers (`publisher/name`) or `"*"` for every extension. System keys must be one of
  the fixed system identities (`server` in this release). The schema is data in `application`,
  validated with the same walker, problem codes style, positions, and suggestions as feature 04.
- **Rationale:** Mirrors how site owners think about WordPress roles; every field maps one-to-one
  onto a Cedar `permit` (R6), so the translation is mechanical and testable.

## R5. Constitution invariants are enforced in `application`, before Cedar

- **Decision:** Each action in the catalogue lists the identity kinds that may ever perform it:
  `policy.change`, `proposal.decide`, and `identity.manage` are admin only; `proposal.submit` is
  the only action extensions may perform (Constitution V.2, V.4, V.5); `proposal.record` and
  `proposal.apply` are system only (X.2). The `authorize` use case denies with reason
  `Forbidden` before asking the engine when the identity's kind is not allowed, and also denies
  unknown and disabled identities itself. Validation reports TOML grants that would break these
  at the assignment that gives the role to the wrong kind, and Cedar `permit` rules whose
  principal scope is an extension or system type and whose action is outside that kind's list
  (FR-007, SC-005).
- **Rationale:** The guarantee holds whatever the policy files or the evaluator say, is pure and
  testable without Cedar, and builds for mobile. Cedar remains the authority for everything
  policy can decide.
- **Alternatives:** built-in Cedar `forbid` policies only (correct, but the guarantee would then
  depend on the adapter, and cannot be checked on mobile until R2 is resolved).

## R6. Translating TOML into Cedar

- **Decision:** Entity types in namespace `Whisper`: `Role` (parents: included roles), `Admin`,
  `System`, `Extension` (parents: assigned roles), and `Site`. Every action has resource type
  `Site`; item actions carry the item in the request context as
  `context.item = { kind: String, owner: <identity>, status: String }`, so the entity store is
  built once per policy set and each request adds no entities (R1 probe). Each grant becomes one
  `permit`, named `policy/roles.toml#author:content.publish[own,kinds=post]`, with `principal in
  Whisper::Role::"author"`, `action == Whisper::Action::"content.publish"`, and `when` clauses for
  `own`, `kinds`, and `statuses`. The `"*"` extension entry becomes a role parent of every
  extension identity when one is asked about (extension entities are created per request, the one
  exception). Cedar policies from `.cedar` files keep their own `@id` or are named
  `policy/<file>.cedar#<n>`.
- **Determining rule:** an allow names the lowest of Cedar's determining `permit` ids in byte
  order; a deny caused by a `forbid` names the lowest determining `forbid` id. Sorting makes the
  reason deterministic (FR-013).
- **Rule ids (implementation):** a generated rule id is `<source>#<role>:<action>` followed by its
  condition in brackets (`own`, `kinds=…`, `statuses=…`), for example
  `policy/roles.toml#author:content.publish[own,kinds=post]`. It names the grant by its content
  rather than its index, so reordering grants does not change it (SC-004). Generated policies carry
  no `@id`, because Cedar keeps `@id` values with their escapes still in them; the adapter assigns
  their ids in order and maps them back. Policy ids are read through `AsRef<str>`, not `Display`,
  which quotes them.
- **Slicing (implementation):** see the R1 implementation note. An owner `forbid` is evaluated
  first, with the owner's policies for the action; otherwise the lowest determining `permit` id
  across both sets decides.
- **Rationale:** Context avoids rebuilding the entity store per request; rule ids map every
  decision back to a grant an owner wrote.

## R7. Checking Cedar files

- **Decision:** `.cedar` files are parsed with `PolicySet::from_str` and validated in strict mode
  against the generated Cedar schema (R6). Parse and validation errors become problems with codes
  `cedar-syntax` and `cedar-invalid`, positioned by converting Cedar's byte offsets to line and
  column with a new pure helper, `application::configuration::Position::at(text, offset)`, which
  `adapter-config` can share later. Cedar files may use `forbid` (spec FR-009). Extension
  functions (`ip`, `decimal`, `datetime`, `duration`) are off; a file that uses them is invalid.
- **Implementation note:** Cedar's parser and validator accept calls to the extension functions
  even with their features off, so the adapter walks each policy's JSON form and refuses any
  extension call (`cedar-invalid`); keys of record literals are not mistaken for calls. Two
  policies with the same `@id`, in one file or across files, are `cedar-invalid`. A `permit` whose
  principal is an `Admin`, `System`, or `Extension` type and whose action is outside that kind's
  allowed set is `cedar-invalid` too (FR-007).
- **Rationale:** Strict validation catches unknown actions, attributes, and type errors before a
  policy is served (FR-014a).

## R8. The action catalogue and the default role matrix

| Action | Kind | Item action | Contributor | Author | Editor | Administrator |
|--------|------|-------------|-------------|--------|--------|---------------|
| `content.create` | admin | yes (posts; pages for Editor+) | own posts | own posts | any | any |
| `content.edit` | admin | yes | own posts, draft | own posts | any | any |
| `content.publish` | admin | yes | — | own posts | any | any |
| `content.unpublish` | admin | yes | — | own posts | any | any |
| `content.delete` | admin | yes | own posts, draft | own posts | any | any |
| `media.upload` | admin | no | — | yes | yes | yes |
| `media.delete` | admin | yes | — | own | any | any |
| `taxonomy.manage` | admin | no | — | — | yes | yes |
| `proposal.decide` | admin only | no | — | — | yes | yes |
| `configuration.change` | admin | no | — | — | — | yes |
| `extension.manage` | admin | no | — | — | — | yes |
| `identity.manage` | admin only | no | — | — | — | yes |
| `policy.change` | admin only | no | — | — | — | yes |
| `proposal.submit` | extension only | no | — | — | — | — |
| `proposal.record` | system only | no | — | — | — | — |
| `proposal.apply` | system only | no | — | — | — | — |

- **Implementation note:** item kinds are `post`, `page`, and `media`, because `media.delete` is an
  item action and its item is a media file. The role matrix test (SC-001) showed that the Editor's
  content grants with any kind allowed `content.create` on media; the Editor's and
  Administrator's content grants are therefore limited to `kinds = ["post", "page"]`, and the
  Author's `media.delete` is `own` with `kinds = ["media"]`.
- Item kinds are `post` and `page` (feature 09); statuses `draft`, `scheduled`, `published`,
  `private` (features 09, 11). WordPress Contributors and Authors work on posts only, and
  Contributors cannot upload media; Editors moderate (here: decide change proposals) and manage
  categories and tags.
- The default `server` role grants `proposal.record` and `proposal.apply`; the default
  `extension` role, assigned to `"*"`, grants `proposal.submit`.

## R9. Policy fingerprint

- **Decision:** SHA-256 over a canonical encoding: the roles, grants, and identities of the
  validated domain policy set in sorted order, then each Cedar file policy as Cedar's JSON form
  (`Policy::to_json`, whose objects serialize with sorted keys), sorted. Written
  `sha256:<hex>` like the configuration fingerprint. Comments, formatting, and order never change
  it; property tests check this (SC-004).

## R10. Loading and the file port

- **Decision:** `ConfigurationFiles` gains `list(directory) -> Result<Vec<PathBuf>, ReadError>`
  (names only, sorted, links reported) and `read_text(path, Links) -> Result<String, ReadError>`
  with the same size, UTF-8, byte-order-mark, and link rules as `read`. Both conformance suite and
  fake grow accordingly. `load_policy(files, engine, metrics, repository)` reads `policy/`,
  validates the TOML files into a domain `PolicySet`, compiles it with the Cedar files through the
  engine, and returns a `LoadedPolicy` (set, compiled policies, fingerprint, files) or `Invalid`.
  `whisper validate` calls it after loading the configuration.

## R11. `whisper init --admin`

- **Decision:** `--admin <NAME>` is required (clap reports its absence as a usage error, exit 2,
  before anything is created); `--admin-name <TEXT>` sets the display name, defaulting to
  `<NAME>`. The name follows the identity-name rule (lowercase letters, digits, `-`, `_`, `.`,
  starting with a letter or digit, at most 64 characters). `init` writes `policy/roles.toml`
  (the four roles, `server`, and `extension`, each with a comment) and `policy/identities.toml`
  (the one administrator, `systems.server`, `extensions."*"`) after `site.toml`, and removes them
  with everything else if a later step fails.

## R12. Observability

- **Decision:** span `whisper.policy.load` (`outcome`), histogram `whisper.policy.load.duration`
  (`outcome` = `valid` or `invalid`), and counter `whisper.policy.decisions` (`outcome` = `allow`
  or `deny`, `reason` = `granted`, `not-granted`, `forbidden-by-policy`, `forbidden`, `disabled`,
  `unknown-identity`). A `debug` event per decision carries the identity identifier, action,
  outcome, deciding rule, and policy fingerprint; display names never appear (FR-012).
