# Feature Specification: Secrets Store

**Feature Branch**: `006-secrets-store`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "Feature 06. Secrets store — Provide encrypted, per-environment secret
storage for credentials such as Git remote credentials, signing keys, and model credentials. It is
reachable only by trusted components and never exposed to extensions. (IX)"

## Clarifications

### Session 2026-12-17

- Q: Where does the key that protects the store come from? → A: On desktops and admin clients, the
  platform's credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service, the
  iOS and Android keystores). On servers and in containers, a key file or an environment variable
  supplied by the operator. Both let an instance start unattended.
  *(Amended in analysis, 2026-12-17: the Android keystore follows with the admin client in
  feature 41; see FR-006.)*
- Q: What does "per-environment" mean for secrets? → A: The site's environments, as mapped in
  `site.toml` (production, staging, …). One store may hold several environments' secrets, and a
  component reads only those of the environment it runs for, with no fallback.
- Q: Who may add, rotate, remove, and read secrets? → A: Managing secrets is a local operator action
  of whoever runs `whisper secret` on the instance, like editing the settings file, since secrets
  never enter the site repository. Reading values is limited to a reviewed list of trusted core
  components.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Store a credential so the instance can use it (Priority: P1)

An operator setting up a WhisperCMS instance has credentials that must never be committed to the
site repository: the token that lets the server pull from a private Git remote, the key the admin
client signs commits with, the key for a model provider. The operator adds each one to the
instance's secrets store under a name, such as `git.remote.token`, typing or piping the value so it
never appears on the command line, in shell history, or in a file in the repository. The store keeps
it encrypted on disk. Later, a trusted part of WhisperCMS (the Git adapter, the commit signer, the
model gateway) asks the store for the credential by name and gets it.

**Why this priority**: Features 07 (private Git remotes), 45 (signed commits from admin clients),
and the agent features need credentials, and today the only place to put them would be the settings
file or the environment, in plain text. Nothing else in this feature matters without a store that
can hold and return a secret.

**Independent Test**: Add a secret by name, confirm the file on disk does not contain the value,
and read it back through the store's interface; restart and read it again.

**Acceptance Scenarios**:

1. **Given** an instance with no secrets, **When** the operator adds `git.remote.token` with a value
   given on standard input, **Then** the store holds it, the value appears nowhere in the store's
   files in readable form, and the command prints the name but never the value.
2. **Given** a stored secret, **When** a trusted component asks for it by name, **Then** it receives
   the value; **When** it asks for a name that is not stored, **Then** it is told the secret is
   missing, by name, and no value or partial value is revealed.
3. **Given** a stored secret, **When** the instance restarts, **Then** the secret is still
   available without being entered again, provided the store's protection key is available
   (see FR-006).
4. **Given** a value passed as a command-line argument, **When** the operator tries to add it,
   **Then** the command refuses, because the value would be visible to other processes and kept in
   shell history.

---

### User Story 2 - See and manage what is stored without revealing it (Priority: P2)

The operator lists the secrets an instance holds, sees each one's name, environment, and when it was
last changed, replaces one with a new value (rotation), and removes ones no longer needed. None of
these operations ever shows a value.

**Why this priority**: Credentials expire and leak; rotating and removing them is routine. Listing
without values lets an operator check what an instance has without exposing anything.

**Independent Test**: Add three secrets, list them (names and dates, no values), replace one, remove
one, and list again.

**Acceptance Scenarios**:

1. **Given** stored secrets, **When** the operator lists them, **Then** each is shown by name,
   environment, and time of last change, sorted by name, with no value and no length or hint of
   the value.
2. **Given** a stored secret, **When** the operator sets it again, **Then** the new value replaces
   the old one, and the old value can no longer be read.
3. **Given** a stored secret, **When** the operator removes it, **Then** it can no longer be read,
   and removing a name that is not stored is reported as such.
4. **Given** any of these commands, **When** it runs, **Then** its output, logs, metrics, and traces
   contain names only, never values.

---

### User Story 3 - Keep secrets apart by environment (Priority: P2)

A site has several environments (production, staging, previews), mapped to branches in the site
configuration. Staging must not be able to use production's credentials, and vice versa: a staging
server holding the production model key could spend production's budget or leak it to a less
guarded environment. Each secret therefore belongs to one environment, and a component running for
one environment can read only that environment's secrets.

**Why this priority**: Per-environment isolation is part of the feature's definition (arc42 8.2) and
limits the damage of a compromised or misconfigured lower environment.

**Independent Test**: Store `model.key` for production and for staging with different values; read
it as each environment and confirm each gets its own value and neither can read the other's.

**Acceptance Scenarios**:

1. **Given** secrets for production and staging, **When** a component running for staging asks for
   `model.key`, **Then** it gets staging's value, never production's.
2. **Given** a secret stored only for production, **When** a component running for staging asks for
   it, **Then** it is told the secret is missing for staging; it does not fall back to production.
3. **Given** an environment name that the site configuration does not define, **When** the operator
   adds a secret for it, **Then** the command refuses and names the environments that exist.
4. **Given** an instance that holds secrets for several environments, such as an admin client
   working with production and staging, **When** it runs for one of them, **Then** it reads only
   that environment's secrets.

---

### User Story 4 - Secrets never reach extensions or leave the trusted core (Priority: P1)

Extensions are untrusted (Principle IX). Whatever an extension asks for, whatever capability it is
granted, and whatever event it handles, it never receives a secret or anything derived from one
that would let it recover the value. Secrets also never appear in logs, metrics, traces, error
messages, change proposals, the operational store, or the site repository.

**Why this priority**: This is the constitutional guarantee the feature exists to provide (IX.4).
A store that leaks through a log line or an error message fails its purpose.

**Independent Test**: Exercise every path that touches a secret (add, list, read, rotate, remove,
missing name, wrong key, corrupt store) and search all output, logs, metrics, traces, and error
messages for the values; none may appear. Confirm that the interfaces offered to extensions (when
they exist) have no route to the store.

**Acceptance Scenarios**:

1. **Given** any operation on the store, including failing ones, **When** its output, logs,
   metrics, traces, and errors are captured, **Then** no stored value appears in any of them.
2. **Given** a secret value held in memory by a trusted component, **When** it is formatted for any
   kind of display or log, **Then** it shows as `[redacted]`.
3. **Given** the components that may read secrets, **Then** the store answers only components on
   that list (FR-012), and the extension host is not and cannot be added to it.
4. **Given** the operator of an instance, **When** they run `whisper secret` on it, **Then** they
   may add, rotate, list, and remove its secrets, as they may edit its settings file; no command
   lets them, or anyone else, read a value back (FR-013).

---

### User Story 5 - Know at once when the store cannot be opened (Priority: P3)

If the store's protection key is missing or wrong, or the store's file has been damaged or tampered
with, WhisperCMS says so clearly and stops before using any secret, instead of running with missing
credentials or, worse, with values silently altered.

**Why this priority**: Clear failures save operators time, and detecting tampering protects the
integrity of the credentials, but the store must exist first (US1).

**Independent Test**: Open the store with the wrong key, with no key, and after changing one byte
of the store file; each is refused with its own message and exit status, and no secret is returned.

**Acceptance Scenarios**:

1. **Given** a store and a wrong or missing protection key, **When** any command or component opens
   it, **Then** it is refused with a message saying the key is wrong or missing and how to provide
   it; no secret is returned.
2. **Given** a store whose file has been altered by anything other than WhisperCMS, **When** it is
   opened, **Then** the alteration is detected and reported, and no secret from it is used.
3. **Given** a store written by a newer release with an unsupported format version, **When** it is
   opened, **Then** it is refused with a message naming the version, as configuration files are.

---

### Edge Cases

- A secret name that is empty, too long, or has characters outside the allowed set is refused,
  naming the rule it breaks.
- A value that is empty, or larger than the size limit (FR-004), is refused.
- Two commands change the store at the same moment: neither change is lost or half-written; the
  store is always either the state before or after each change.
- The machine loses power while the store is being written: the previous store remains readable.
- The store does not exist yet: listing shows no secrets, and reading any name is "missing"; the
  store is created on the first add.
- The store file is readable by other users of the machine: WhisperCMS creates it readable by its
  owner only and warns, without refusing, if it later finds it readable by others (platforms
  without such permissions excepted).
- A value is entered interactively: it is not echoed to the terminal.
- A component asks for a secret that exists for another environment only: it is "missing", not
  "forbidden", so the answer reveals nothing about other environments.

## Requirements *(mandatory)*

### Functional Requirements

**Storage**

- **FR-001**: The system MUST store each secret encrypted at rest, with authenticated encryption
  so that any alteration of a stored secret is detected when it is read.
- **FR-002**: The system MUST keep secrets out of the site repository and out of the settings file;
  the store lives with the instance (in the site directory or another local location), not in Git.
- **FR-003**: Each secret MUST have a name of 1 to 128 characters: lowercase letters, digits, `.`,
  `-`, and `_`, starting with a letter. Names are not secret and MAY appear in output and logs.
- **FR-004**: A value MUST be 1 byte to 64 KiB, so that keys, tokens, and certificates fit.
- **FR-005**: Every change to the store (add, replace, remove) MUST be atomic and durable: after a
  crash, the store is in the state before or after the change, never between.
- **FR-006**: The store MUST be protected by a key that is not kept beside it in plain form.
  On desktops and admin clients it MUST be kept in the platform's credential store (macOS
  Keychain, Windows Credential Manager, Linux Secret Service, the iOS keystore, and the Android
  keystore once the admin client exists in feature 41; until then an Android client uses a key
  file). On
  servers and in containers it MUST come from a key file or an environment variable supplied by the
  operator; the key file MUST be outside the site directory and readable by its owner only. The
  source is chosen in the local instance settings, and either way the instance starts unattended.
- **FR-007**: The store MUST carry a format version; a version the release does not support MUST be
  refused with a message naming it.
- **FR-008**: The store MUST be created readable and writable by its owner only, where the platform
  supports file permissions.

**Environments**

- **FR-009**: Each secret MUST belong to exactly one environment, and a read MUST return only the
  value for the environment the reading component runs in, with no fallback to another environment.
  Environments are those of the site configuration; a secret for an environment it does not define
  MUST be refused when added.

**Access**

- **FR-010**: Managing secrets is a local action of the instance's operator, not a site-policy
  action: secrets never enter the site repository, so no site identity governs them. Operators MUST
  be able to add, replace, list, and remove secrets with `whisper secret`
  subcommands. A value MUST be read from standard input or from an interactive prompt that does not
  echo, and MUST NOT be accepted as a command-line argument.
- **FR-011**: Listing MUST show each secret's name, environment, and time of last change, and MUST
  NOT show its value, length, or any part or hash of it.
- **FR-012**: Reading a value MUST be possible only for trusted core components, through an
  interface the extension host does not have. The components that read secrets MUST be named in
  one reviewed place, so adding one is a visible change.
- **FR-013**: No `whisper` command MUST print a secret's value. Reading values is for components,
  not for people; an operator who needs a value back enters it again.
- **FR-014**: A read of a missing secret MUST report the name and environment and nothing else.

**Never exposed**

- **FR-015**: Secret values MUST never appear in standard output, standard error, logs, metrics,
  traces, error messages, change proposals, the operational store, or the site repository. Every
  value held in memory MUST be of a type whose every text form is `[redacted]`
  (`docs/contributing/observability.md`).
- **FR-016**: Secret values MUST never be passed to extensions, whatever capability they hold, and
  no host interface for extensions MUST have a route to the store (Principle IX.4).
- **FR-017**: The memory that held a value MUST be overwritten when the value is no longer needed,
  so it does not linger after use.

**Failures**

- **FR-018**: Opening the store with a missing or wrong key, or finding it altered or unreadable,
  MUST stop the operation before any secret is used, with a message naming the cause and an exit
  status distinct from invalid configuration.
- **FR-019**: Every operation on the store MUST be observable without revealing values: a span for
  each operation, with its kind and outcome, and a metric counting operations by kind and outcome.

**Key management**

- **FR-020**: Operators MUST be able to replace the protection key (re-key the store) in one
  command, without re-entering any secret; afterwards the old key no longer opens the store.

### Key Entities

- **Secret**: a named, environment-scoped credential. Its name and environment are not secret;
  its value is. It records when it was last changed.
- **Secret name**: the identifier components and operators use, such as `git.remote.token` or
  `model.openai.key`.
- **Environment**: one of the site's environments, as mapped in `site.toml`.
- **Secrets store**: the encrypted collection of an instance's secrets, with its format version.
- **Protection key**: what unlocks the store; never stored beside it in plain form.
- **Trusted component**: a core component on the reviewed list that may read secret values.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test that adds, lists, reads, rotates, and removes secrets, and triggers every
  failure (missing name, wrong key, missing key, altered store, unsupported version), none of the
  values appears in any captured output, log, metric, trace, or error, and none appears in readable
  form in any file the store writes.
- **SC-002**: Changing any single byte of a stored secret, or of the store file, causes the next
  read to be refused; 100 % of such changes are detected.
- **SC-003**: Reading a secret from an open store takes under 1 ms, and opening the store takes
  under 100 ms with 1,000 secrets, so credentials never slow startup noticeably.
- **SC-004**: An operator can add, rotate, and remove a credential in one command each, without the
  value ever being visible on screen or in shell history.
- **SC-005**: A component running for one environment can read none of another environment's
  secrets, in 100 % of attempts.
- **SC-006**: After a simulated crash at any point while the store is being written, the store opens
  and holds either the old or the new set of secrets.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety — the feature exists to keep credentials out of the repository,
  extensions, and telemetry. No effect on Performance (secrets are read when components start, not
  per request; SC-003).
- **Platforms**: both — servers (macOS, Windows, Linux) need credentials for Git remotes and model
  providers; admin clients on every platform need signing keys and Git credentials. The protection
  key's source differs by platform: the platform's credential store, or an operator-supplied key on
  servers (FR-006).
- **Core or extension**: Core primitive. Principle IX.4 requires that secrets never reach
  extensions, so the store cannot itself be an extension.
- **Offline behavior**: Fully offline; the store is local and needs no network.
- **Extensions, agents, and models**: Extensions and agents never receive secrets. Model
  credentials are read by the model gateway (a trusted core component) when it calls a model on an
  agent's behalf; no model is needed to serve requests.
- **Quality targets affected**: startup time (opening the store; SC-003). None on the request path.

## Assumptions

- This feature provides the store and its management commands. The components that read secrets
  (Git remotes in 07, commit signing in 45, the model gateway in the agent features) arrive with
  those features; until then the trusted-reader list is empty apart from tests.
- Secret values are opaque bytes: the store does not interpret keys, tokens, or certificates.
- Sharing secrets between instances (for example, syncing a store to a second server) is out of
  scope; each instance's store is set up by its operator.
- Hardware security modules and cloud key-management services are out of scope; FR-006 decides the
  key source for now, and others can be added behind the same interface later.
- Rotation means replacing a value; expiry dates and automatic rotation are out of scope.
- Changing the protection key itself (re-keying the store, FR-020) is included, since a leaked key
  must be replaceable without re-entering every secret.
