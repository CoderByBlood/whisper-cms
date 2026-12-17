# Feature Specification: Identities, Roles, and Policy Engine

**Feature Branch**: `005-policy-engine`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "Feature 05. Identities, roles, and policy engine — Model system,
admin, and extension identities, and implement the declarative policy engine that authorizes every
privileged action. Policies are versioned in Git and attribute every action to an identity. Ship
default admin roles equivalent to WordPress's Administrator, Editor, Author, and Contributor,
expressed as policies. Adds `whisper policy validate`. Signer rules (08) and approval policies (58)
are later policy kinds evaluated by this engine. (V, IX, X)"

## Clarifications

### Session 2026-12-17

- Q: In what form do site owners write policy? → A: Roles, grants, and identity assignments are
  written in TOML, like the site configuration, and WhisperCMS translates them into the Cedar
  policy language. Owners who need more expressive rules may also supply Cedar policy files
  directly. The Cedar evaluator is the authority for every decision; TOML is the simpler way to
  author policy.
- Q: Besides grants, may policy state explicit denials that override grants? → A: Grants only in
  the TOML form: permissions are the union of an identity's roles' grants, and anything not granted
  is denied. Cedar files supplied directly keep Cedar's own meaning (see FR-009).
- Q: How does `whisper init` identify the first administrator? → A: With a required `--admin`
  option naming the administrator's identifier; `init` refuses to run without it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Decide whether an identity may perform an action (Priority: P1)

Whenever anything privileged is about to happen (publishing a post, changing site configuration,
changing the policies themselves, an extension submitting a change proposal), the core asks the
policy engine whether the acting identity may perform that action on that resource. The engine
answers allow or deny, says which rule decided, and the answer is recorded with the identity, so
every action can be traced to who did it and which policy permitted it.

**Why this priority**: Constitution IX.9 requires every privileged action to be authorized by the
policy engine before it runs. Every later feature that changes anything (content editing,
publishing, extension management, change proposals, signer verification) calls this engine, so it
must exist and be correct first.

**Independent Test**: Load a policy set with a few identities and roles, ask the engine a table of
questions (identity, action, resource), and compare each answer and its deciding rule with the
expected one. No other feature is needed.

**Acceptance Scenarios**:

1. **Given** a policy set where identity `admin:ana` has a role that grants publishing any post,
   **When** the engine is asked whether `admin:ana` may publish post X, **Then** it allows, naming
   the role and rule that granted it.
2. **Given** a policy set where nothing grants identity `admin:ben` the right to change site
   configuration, **When** the engine is asked, **Then** it denies, saying that no rule allows it.
3. **Given** an identity that is marked disabled, **When** the engine is asked about any action,
   **Then** it denies, saying the identity is disabled, whatever its roles grant.
4. **Given** any policy set, **When** an extension identity asks to perform anything other than
   submitting a change proposal (for example, writing content or changing policy), **Then** the
   engine denies it, whatever the policy says (Constitution V.2, V.5).
5. **Given** the same policy set and the same question, **When** the engine is asked repeatedly,
   on any platform, **Then** it gives the same answer and the same deciding rule every time.

---

### User Story 2 - Start with WordPress-equivalent roles (Priority: P1)

A site owner who knows WordPress creates a site and finds four familiar roles already defined as
policy files in the site repository: Administrator, Editor, Author, and Contributor. They assign
people to these roles, and each role allows the same things its WordPress namesake does.

**Why this priority**: Without default roles, every site owner would have to write policy from
scratch before anyone could do anything, and the default would be that nobody can act. Familiar
roles make WhisperCMS usable by the people it targets.

**Independent Test**: Load the default policy set, assign one identity to each role, and check a
matrix of actions (create, edit own, edit others', publish, delete, change configuration, change
policy, manage extensions, decide change proposals) against the expected WordPress-equivalent
answer for each role.

**Acceptance Scenarios**:

1. **Given** the default roles, **When** a Contributor asks to edit their own draft post, **Then**
   it is allowed; **When** they ask to publish it, or to edit it once it is published, **Then** it
   is denied.
2. **Given** the default roles, **When** an Author asks to publish or edit their own post, **Then**
   it is allowed; **When** they ask to edit another person's post, **Then** it is denied.
3. **Given** the default roles, **When** an Editor asks to edit, publish, or delete anyone's posts
   or pages, or to decide a change proposal, **Then** it is allowed; **When** they ask to change
   site configuration, policy, or extensions, **Then** it is denied.
4. **Given** the default roles, **When** an Administrator asks to perform any action in the
   catalogue, **Then** it is allowed.
5. **Given** a new site created with `whisper init`, **When** its repository is inspected, **Then**
   the default role policies are present as readable files the owner can change, and the identity
   named by `--admin` is the only admin identity, with the Administrator role.

---

### User Story 3 - Validate policies before they take effect (Priority: P2)

A site owner, or the site's CI, runs `whisper policy validate` after changing policy files. It
checks every policy file and either confirms the policy set is valid or lists every problem with
its file, line, column, and a suggested fix, in the same style as `whisper validate`. Invalid
policy stops startup the same way invalid configuration does.

**Why this priority**: A mistake in policy either locks people out or lets the wrong people in.
Catching it before the policy is committed or served protects the site, but the engine (US1) and
roles (US2) must exist first.

**Independent Test**: Run `whisper policy validate` against the default policy set, then against
copies with one defect each (an unknown action, a role that names an unknown role, an identity with
an unknown role, a cycle between roles, a grant to an extension beyond submitting change proposals,
a duplicate identity). The valid set passes with exit status 0; each defective copy fails with the
configuration exit status and a message naming the defect and its location.

**Acceptance Scenarios**:

1. **Given** a valid policy set, **When** `whisper policy validate` runs, **Then** it lists the
   files checked, says the policy is valid, prints the policy fingerprint, and exits with status 0.
2. **Given** a policy file with three independent problems, **When** it runs, **Then** all three
   are reported in one run, each with its position and a suggestion where one exists, and the exit
   status is the configuration status (78).
3. **Given** a policy that would grant an extension identity anything other than submitting change
   proposals, or grant any identity the right to change policy without it being an admin identity,
   **When** it runs, **Then** the grant is reported as forbidden by the constitution, not just
   unusual.
4. **Given** the same site, **When** `whisper validate` runs, **Then** it also loads and validates
   the policy set, so an invalid policy fails the same check that startup uses.
5. **Given** `--format json`, **When** it runs, **Then** the problems are reported in the same
   machine-readable shape as `whisper validate`.

---

### User Story 4 - Define custom roles and conditions (Priority: P3)

A site owner adds a role of their own, for example "Reviewer", who may decide change proposals but
not edit content, or "Docs editor", who may edit and publish pages but not posts. They write it in
the same form as the default roles, assign it, and validate it.

**Why this priority**: The defaults cover most sites; custom roles cover the rest without code
changes. It builds on the same engine and validation as US1–US3.

**Independent Test**: Add a custom role to the default policy set, assign it, validate it, and
check that the engine answers questions about it exactly as its rules say.

**Acceptance Scenarios**:

1. **Given** a custom role that includes another role and adds one more action, **When** an
   identity with it asks for either role's actions, **Then** both are allowed.
2. **Given** a custom role limited to one content kind (pages), **When** its holder asks to edit a
   post, **Then** it is denied.
3. **Given** two roles that include each other, **When** the policy is validated, **Then** the
   cycle is reported with both role names.
4. **Given** a Cedar policy file with a condition the TOML form cannot express (for example, only
   pages under a given parent), **When** the policy is validated and the engine is asked about it,
   **Then** it is checked against the same catalogue of identities, actions, and resources, and
   the engine answers as the Cedar rule says.
5. **Given** a Cedar policy file that permits an extension to change policy, **When** the engine is
   asked, **Then** it denies, because the constitution's rules hold whatever any policy file says.

---

### Edge Cases

- No policy files at all: the policy set is empty, every request is denied, and validation reports
  that no identity can change policy, so the site could never be administered.
- A policy set in which no active admin identity holds the right to change policy: validation
  reports it, because it would lock every human out of administering the site.
- An identity listed twice, a role defined twice, or two files defining the same role: reported as
  a duplicate at the second definition.
- An action name that is not in the catalogue, misspelled: reported with a "did you mean"
  suggestion, as for configuration settings.
- A role that includes a role that does not exist, or includes itself directly or through others:
  reported, naming the roles involved.
- A question about an identity the policy does not know: denied, saying the identity is unknown.
- A question about an action not in the catalogue cannot be expressed: callers choose from the
  closed catalogue, so no unknown action can be silently allowed.
- An extension identity named in a role assignment for admin roles: refused by validation; an
  extension cannot hold admin roles.
- A policy file with a schema version this release does not support, or a policy kind this release
  does not know (for example an approval policy before feature 58): reported as unsupported, naming
  the file, rather than ignored.
- Policy files that are links, too large, not UTF-8, or start with a byte-order mark: refused with
  the same rules as configuration files.
- Display names and descriptions in policy files that look like credentials: never echoed in
  problems (FR-009 of feature 04).

## Requirements *(mandatory)*

### Functional Requirements

**Identities**

- **FR-001**: The system MUST distinguish three kinds of identity that can act: **admin** (a person
  who administers or authors the site), **system** (a WhisperCMS process acting on its own, such as
  the server or the command-line tool), and **extension** (an installed extension, including its
  agents). Each identity has a stable, unique identifier that names its kind, such as `admin:ana`,
  `system:server`, or `extension:acme/seo`.
- **FR-002**: Admin identities MUST be declared in the site's policy files with an identifier, a
  display name, their roles, and whether they are disabled. A disabled identity is denied
  everything. Credentials that prove an identity (such as commit signing keys) are not part of
  this feature (see Assumptions).
- **FR-003**: System identities MUST be a fixed set defined by WhisperCMS, not declared by the site;
  the policy grants them actions like any other identity.
- **FR-004**: Extension identities MUST be derived from the extension's identifier; the policy may
  grant an extension only the right to submit change proposals, and the engine MUST deny an
  extension identity every other action whatever the policy says (Constitution V.2, V.5).

**Actions and resources**

- **FR-005**: The system MUST define a catalogue of privileged actions, each with a stable name and
  a description, covering at least: creating, editing, publishing, unpublishing, and deleting
  content; uploading and deleting media; managing taxonomies; changing site configuration;
  changing policy; managing extensions; managing admin identities; submitting change proposals;
  and deciding change proposals. Later features add actions to this catalogue.
- **FR-006**: An action MUST be asked about a resource, described by the attributes rules may test:
  its kind (for example post or page), its owner (the identity that authored it), and its
  publication status. Actions that do not concern a particular item (such as changing
  configuration) are asked about the site.
- **FR-007**: Changing policy and deciding change proposals MUST be allowed only to admin
  identities, and extension identities MUST be allowed nothing but submitting change proposals
  (Constitution V.2, V.4, V.5). These rules MUST hold for every decision whatever any policy file
  says, and validation MUST refuse any TOML grant, and any Cedar rule it can recognize without
  evaluation, that would break them.

**Roles and rules**

- **FR-008**: In the TOML form, a role MUST be a named set of grants. A grant allows an action, optionally limited by
  conditions on the resource: its kind, whether the acting identity owns it, and its publication
  status. A role MAY include other roles, gaining their grants; cycles are invalid.
- **FR-009**: An identity's permissions MUST be the union of its roles' grants. Anything not
  granted is denied (default deny). The TOML form has grants only. Cedar policy files supplied
  directly keep Cedar's meaning, in which a `forbid` rule overrides any `permit`; the TOML form
  cannot express denials.
- **FR-010**: The default policy set MUST define Administrator, Editor, Author, and Contributor with
  the permissions of their WordPress namesakes, as tabulated in the role matrix the plan derives
  from WordPress's documented capabilities, and a role for each system identity with only the
  actions it needs.

**Decisions and attribution**

- **FR-011**: For every question (identity, action, resource), the engine MUST return allow or
  deny with the reason: the role and grant that allowed it, or why it was denied (no grant allows
  it, the identity is disabled, the identity is unknown, or the constitution forbids it).
- **FR-012**: Every decision MUST be attributable: it carries the identity, action, resource, the
  outcome, the deciding rule, and the fingerprint of the policy set that decided it. Decisions
  MUST be observable through the telemetry from feature 03 without exposing display names or other
  personal data beyond identifiers. Storing decisions in a durable audit log arrives with the
  operational store.
- **FR-013**: Decisions MUST be deterministic: the same policy set and question give the same
  answer and deciding rule on every platform and in every run, and the order of files, roles, or
  grants in the policy files MUST NOT change any answer.

**Policy files and validation**

- **FR-014**: Policies MUST live in human-readable files in the site repository, so they are
  versioned in Git and every change to them is a reviewed, attributable commit (Constitution X).
  Roles, grants, and identities are written in TOML; owners MAY add Cedar policy files for rules
  the TOML form cannot express. WhisperCMS translates the TOML into Cedar, and the Cedar evaluator
  makes every decision over the TOML-derived and directly supplied rules together. Each TOML file
  MUST carry a schema version and a policy kind; kinds other than roles and identities
  (signer rules in 08, approval policies in 58) are added by later features and are reported as
  unsupported until then.
- **FR-014a**: Cedar policy files MUST be checked against the same catalogue of identity kinds,
  actions, and resource attributes the TOML form uses, so a rule naming an unknown action or
  attribute is reported at its position, like any other problem.
- **FR-015**: The policy set MUST be loaded and validated once, all or nothing, with the site
  configuration; an invalid policy set MUST stop startup with an actionable error, exactly as
  invalid configuration does (feature 04, Constitution XI).
- **FR-016**: Validation MUST report every independent problem in one run, up to 50 per file, each
  with file, line, column, what was expected, and a suggestion for misspelled names, using the
  same problem format, codes style, and exit status (78) as `whisper validate`.
- **FR-017**: Validation MUST refuse a policy set in which no active admin identity may change
  policy, since nobody could ever administer the site.
- **FR-018**: The policy set MUST have a fingerprint, computed like the configuration fingerprint,
  that depends only on its meaning: formatting, comments, and the order of files, roles, grants,
  and identities MUST NOT change it.

**Commands**

- **FR-019**: `whisper policy validate` MUST check the policy files of a site found the same way
  `whisper validate` finds it (settings file, options, and variables, or `--site` for a repository
  alone), report problems in the human or JSON format, print the files checked and the policy
  fingerprint when valid, and exit with 0, 78 (invalid), or 2 (usage).
- **FR-020**: `whisper validate` MUST also validate the policy set and print its fingerprint, so
  that one command checks everything startup checks.
- **FR-021**: `whisper init` MUST require an `--admin` option naming the first administrator's
  identifier, refuse to run without it (usage error, exit status 2, nothing created), write the
  default policy files into the new repository with comments explaining each role, and assign that
  identity the Administrator role as the only admin identity. The files it writes MUST validate.

### Key Entities

- **Identity**: an actor that can perform actions; kind (admin, system, extension), stable
  identifier, and for admins a display name, roles, and a disabled flag.
- **Action**: a named privileged operation from the catalogue, with a description and whether it
  concerns an item or the whole site.
- **Resource**: what an action is performed on: the site, or an item with kind, owner, and
  publication status.
- **Role**: a named set of grants, possibly including other roles.
- **Grant**: permission for one action, optionally limited by conditions on the resource.
- **Cedar policy file**: a policy file in the Cedar language, supplied by the owner for rules the
  TOML form cannot express; evaluated together with the rules translated from TOML.
- **Policy set**: all policy files of a site at one commit, with its schema versions and its
  fingerprint.
- **Decision**: the answer to one question: identity, action, resource, outcome, reason, deciding
  rule, and policy fingerprint.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each default role, 100 % of the questions in the role matrix (every catalogue
  action, against own and others' items in each publication status) get the WordPress-equivalent
  answer, verified by a table-driven test.
- **SC-002**: For each defect in the policy defect catalogue (at least one per validation rule),
  validation reports the problem with its file and position, and 0 defective policy sets pass.
- **SC-003**: Deciding one question takes under 10 µs on average and under 100 µs at the 99th
  percentile for a policy set of 1,000 identities and 50 roles, so authorization never becomes a
  visible cost of an action; loading and validating such a set takes under 100 ms.
- **SC-004**: Shuffling the order of files, roles, grants, and identities, and changing formatting
  and comments, never changes any decision or the policy fingerprint, verified by property-based
  tests; the fingerprint is the same on macOS, Windows, and Linux.
- **SC-005**: 0 TOML policy sets that grant an extension anything beyond submitting change
  proposals, or grant policy changes or proposal decisions to a non-admin identity, pass
  validation, and 0 such questions are allowed by the engine for any policy set, including Cedar
  files that permit them and sets that never went through validation.
- **SC-006**: A new site from `whisper init --admin <id>` passes `whisper validate` and `whisper
  policy validate` with no edits.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety — every privileged action is authorized and attributed; default deny
  and constitution-level invariants that no policy can override. Performance is protected by
  SC-003.
- **Platforms**: both. The engine and validation run on servers (macOS, Windows, Linux) and in
  administration and authoring on every platform, including Android, iOS, and iPadOS.
- **Core or extension**: Core primitive. Authorization of privileged actions is required by
  Principle IX.9 and cannot be delegated to untrusted extensions.
- **Offline behavior**: Fully offline: policies are files in the local repository, and decisions
  need no network.
- **Extensions, agents, and models**: Extension identities may only submit change proposals; they
  cannot change policy, decide change proposals, or widen their permissions. The engine needs no
  model.
- **Quality targets affected**: Startup time (policy loading, SC-003) and the cost of each
  privileged action (SC-003).

## Assumptions

- Proving who an identity is (authentication) is out of scope: admin identities are proven by
  commit signing keys in feature 08 and by the admin client later. This feature decides what an
  already-identified identity may do.
- Signer rules (which signers may change which paths, feature 08) and approval policies (how
  change proposals are decided, feature 58) are later policy kinds; this feature gives them a
  schema version and kind to extend, and reports them as unsupported until then.
- Durable storage of decisions in an audit log arrives with the operational store; here decisions
  are returned to the caller and observable through telemetry.
- Managing identities and roles from the admin client is feature 56; here they are edited as
  files.
- Admin identifiers and display names in policy files are administrators' own details, not visitor
  personal data, so committing them to Git is consistent with Constitution X.6.
- This feature changes `whisper init` from feature 04: `--admin` becomes required and `init` also
  writes the policy files. Its output and next steps change accordingly
  (specs/004-site-configuration/contracts/whisper-cli.md is superseded for `init` by this
  feature's contract).
- No command performs a privileged action yet; the engine is a library the later features call.
  `whisper init` and `whisper validate` remain unprivileged local operations.
- The WordPress-equivalent role matrix is derived from WordPress's documented roles and
  capabilities, limited to actions WhisperCMS has; capabilities for features outside core scope
  (for example visitor accounts) are omitted.
