# Feature Specification: Extension Packages and Manifests

**Feature Branch**: `020-extension-packages`

**Created**: 2026-12-20

**Status**: Draft

**Input**: User description: "Feature 20. Extension packages and manifests — Define the extension package: a manifest, a
WebAssembly module, and, for themes, templates and assets. Validate manifests, check semver compatibility, and verify the
publisher's signature on install and on every load. Adds `whisper extension validate` and `whisper extension install`.
*(IX)*"

**Terms**: An *extension* is a plugin or a theme. Its *package* is a folder with everything it consists of. A *publisher* is
who makes and signs extensions. The *host interface* is everything that WhisperCMS offers to extensions; it has a version of
its own. An extension is *installed* when its package is in the site repository, and *loaded* when a starting server has
accepted it.

## Clarifications

### Session 2026-12-20

- Q: How does a site come to trust a publisher? → A: An administrator adds the publisher's key to the site's policy before
  the install. The install never changes the policy; it refuses an unknown publisher and shows what to add.
- Q: How do publishers sign a package? → A: A new command, `whisper extension seal`, checks the package and writes the list of
  its files. The publisher signs that list with the standard `ssh-keygen`, so WhisperCMS never handles a private key.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Install only what a trusted publisher made (Priority: P1)

An administrator has the folder of a plugin from a publisher their site trusts. They run `whisper extension install` with
it. Everything about the package is checked first: that it is complete and unchanged, that the publisher signed it, that this
version of WhisperCMS can run it. Only then is it copied into the site repository's working copy, for the administrator to
review and commit like any other change. Nothing in the package is run.

**Why this priority**: Third-party code is how most content management systems are broken into. An altered or foreign package
must never get into a site.

**Independent Test**: With a site whose policy trusts a publisher, install a package that this publisher signed; it is in the
working copy, byte for byte. Change one byte of the package, remove the signature, or sign with another key: each install is
refused with its own reason, and the working copy is as before.

**Acceptance Scenarios**:

1. **Given** a site that trusts the publisher `acme`, **When** the administrator installs the signed package `acme/gallery`,
   **Then** it is copied to its place in the working copy, the report gives its name, version, kind, publisher, and key, says
   that it takes effect once committed, and the command exits 0.
2. **Given** a package with a file that was changed, added, or removed after it was signed, **When** it is installed, **Then**
   it is refused, naming the file, and nothing is written.
3. **Given** a package without a signature, or with one that is not valid, **When** it is installed, **Then** it is refused as
   unsigned or as badly signed, and nothing is written.
4. **Given** a package that says it is from `acme` but is signed with a key that is not one of `acme`'s, **When** it is
   installed, **Then** it is refused, and the report gives the fingerprint of the key that signed it.
5. **Given** a package of a publisher that the policy does not name, **When** it is installed, **Then** it is refused, and the
   report gives the fingerprint of the key and the lines that would trust it, and says to compare the fingerprint with one
   from the publisher first. The policy is not changed.
6. **Given** `acme/gallery` 1.2.0 is installed, **When** version 1.3.0 is installed, **Then** it is refused, naming both
   versions, unless the administrator says that the installed one is to be replaced; no file of the old one remains then.

---

### User Story 2 - Never load what does not pass, every time (Priority: P1)

A server starts on a commit that has extensions in it. It checks each package again, from what is in the commit, as strictly
as when it was installed. What passes is loaded. What does not is left out and reported, and the site is served without it.

**Why this priority**: A package can be altered after it was installed, or its publisher's key withdrawn. Constitution IX.10
requires the check on every load.

**Independent Test**: Commit two good packages, and one with a byte changed. Start the server: it serves, reports two loaded
extensions, and reports the third as refused with the reason. Remove the publisher's key from the policy, commit, and start
again: none is loaded.

**Acceptance Scenarios**:

1. **Given** a commit with valid packages, **When** the server starts, **Then** its report lists each with name, version, and
   kind.
2. **Given** a commit with a package that fails any check, **When** the server starts, **Then** this package is not loaded, a
   warning gives its name and the reason, and everything else is served.
3. **Given** a publisher whose key was removed from the policy, **When** the server starts on that commit, **Then** no package
   signed with that key is loaded, although it was when it was installed.
4. **Given** installed packages, **When** `whisper validate` runs, **Then** every problem of every package is reported, so
   the administrator learns of them before the commit is pushed.

---

### User Story 3 - Know whether a package is good before anyone installs it (Priority: P2)

A developer, or a careful administrator, runs `whisper extension validate` on a package folder, with no site at hand. Every
problem is listed with its file, its line where it has one, and how to fix it.

**Why this priority**: Good messages decide whether people can write extensions at all, but the check of story 1 protects
sites without them.

**Independent Test**: Validate a package with several mistakes of different kinds: all are reported at once, each at its
place. Correct them: the command exits 0 and describes the package.

**Acceptance Scenarios**:

1. **Given** a correct and signed package, **When** it is validated, **Then** the report gives its name, version, kind, the
   host interface it requires, its files' number and size, and the fingerprint of the key that signed it; the command exits 0.
2. **Given** a manifest with an unknown setting, a wrong version, and a missing name, **When** the package is validated,
   **Then** all three problems are reported with line and column, and a close name is suggested for the unknown one.
3. **Given** a module file that is no valid WebAssembly, **When** the package is validated, **Then** that is reported, and
   nothing of it was run.
4. **Given** the command is run with a site named by `--site`, **When** the signing key is not one that the site trusts, **Then** that is
   reported too. Without a site, the report says that trust was not checked.

---

### User Story 4 - Refuse what this version cannot run (Priority: P2)

An extension's manifest says which versions of the host interface it works with. WhisperCMS installs and loads it only if its
own is one of them.

**Why this priority**: An extension that meets an interface it was not made for fails in ways nobody can foresee. It matters
once there are several versions.

**Independent Test**: Package the same plugin with requirements that include, precede, and follow this version's interface.
Only the first is installed and loaded; the others are refused with both versions named.

**Acceptance Scenarios**:

1. **Given** a package that requires a range which contains the host interface of this version, **When** it is installed or
   loaded, **Then** it is accepted.
2. **Given** a package that requires a newer or an older interface, **When** it is installed or loaded, **Then** it is refused,
   and the report says what it requires, what this version offers, and whether WhisperCMS or the extension must be updated.

---

### User Story 5 - Sign a package as its publisher (Priority: P2)

A developer has finished an extension and makes it a package that others can install.

**Why this priority**: Without a way to sign there are no packages, but publishers are few, and tests can sign on their own.

**Independent Test**: From an unsigned folder, follow the documented steps with a new key. `whisper extension validate`
accepts the result, and a site that trusts the key installs it.

**Acceptance Scenarios**:

1. **Given** an unsigned, otherwise correct package, **When** the publisher runs `whisper extension seal` and then the line
   that it shows, **Then** the package is signed, and WhisperCMS has not seen their private key.
2. **Given** a package with problems, **When** the publisher seals it, **Then** the problems are reported and nothing is written.
3. **Given** a signed package in which a file was changed since, **When** it is sealed again, **Then** the list is renewed, the
   old signature is removed, and the report says that it must be signed again.

---

### Edge Cases

- **A link, a device, or any other thing that is neither file nor folder in a package**: refused; a link could lead out of it.
- **File names that not every platform can hold, or two that differ only in capitals**: refused, so a package is the same on
  every platform.
- **A package that is too large, or has too many files**: refused at the limit, before the rest is read.
- **A signature that was made for something else**, such as a commit, with a key the site trusts: refused. A signature counts
  only for extension packages.
- **Files that Git would change on their way into a commit**, such as line endings on Windows: the installed package stays byte
  for byte as it was signed, whatever the administrator's Git settings are.
- **Files that Git would leave out** by the administrator's own settings: the install adds rules that make Git take them. If one is
  missing in the commit all the same, the package is refused on load, naming the file.
- **A module that is small enough but made to take very long, or very much memory, to check**: refused as too complex.
- **The folder in the repository does not match the name in the manifest**: refused on load. A package cannot pose as another.
- **A plugin with templates or assets**: refused; only themes have a presentation.
- **An installed version that is older than one installed before**: can be installed only by replacing, like any other version;
  the report names both.
- **Installing the very same package again**: nothing changes, and the command exits 0.
- **The disk is full or the program is stopped during an install**: either the old package or the new one is there, whole. Only if
  the program is stopped in the instant in which a package is *replaced* is neither at its place: the old one is then kept whole
  outside the working copy, the next install puts it back first, and `whisper validate` reports it.
- **The folder to install from is the installed one itself, or lies in it**: refused.
- **An extension in the working copy that was edited by hand**: `whisper validate` reports the file that was changed.
- **A commit that adds a publisher's key and a package of theirs together**: accepted. The commit's signer had to be allowed
  to change both.
- **A site without extensions**: starts as fast as before, and the folder need not exist.
- **Anything in the folder of extensions that is no package**: reported by `whisper validate`, and a warning on start.

## Requirements *(mandatory)*

### Functional Requirements

**The package**

- **FR-001**: A package MUST be a folder that contains a manifest, one WebAssembly module, a list of its files with the digest
  of each, and the publisher's signature over that list. The package of a child theme MUST NOT contain a module, as the code of
  its parent runs (changed on 2026-12-25 by feature 33, AD-136). A theme's MAY contain templates and assets, each in a folder of their
  own. Anything else MUST be refused. The module MUST be a core module of WebAssembly 2.0; components and later proposals are
  refused for now. (Feature 21 also refuses vector instructions and modules that run code by being loaded.)
- **FR-002**: Every file except the list and the signature MUST be in the list, and every file in the list MUST exist with that
  digest. So the signature covers the whole package, and each refusal can name the file.
- **FR-003**: Packages MUST contain only regular files with names that every supported platform can hold, no two of which
  differ only in capitals. Names MUST consist of ASCII letters, digits, `.`, `-`, and `_`, MUST NOT begin or end with `.`, and a path
  MUST have at most 200 bytes and 8 levels.
- **FR-004**: A module MUST be at most 16 MB, any other file at most 8 MB, a manifest at most 256 KB, and a package at most
  64 MB and 2,000 files. Nothing beyond a limit MUST be read. A module MUST also have at most 10,000 types and 50,000 of anything
  else in a section, and the work of checking it MUST be limited; both are counted, so that every machine decides alike.

**The manifest**

- **FR-005**: The manifest MUST be in a format that people can read and edit, with a schema version. It MUST give the
  extension's publisher and name, written as policy writes them (`publisher/name`), its version, whether it is a plugin or a
  theme, and the host interface versions it works with. It MAY give a display name, a description, a licence, and a home page.
- **FR-006**: The extension's version MUST be a semantic version, and what it requires a range of semantic versions.
- **FR-007**: A setting the schema does not know MUST be a problem, with a suggestion where one is close. Agents are reserved for
  the feature that brings them (67): a manifest that has `agents` MUST be refused, saying that this version of WhisperCMS does not
  support it yet. (Changed from 2026-12-20 to 2026-12-24 by features 21, 22, 25, 27, and 29, which brought `capabilities`,
  `events`, `routes`, `endpoints`, and `settings`; before, these were reserved too.)
- **FR-008**: A published JSON Schema or reference document MUST describe every setting of the manifest, and a test MUST keep it
  in step with what is checked.

**Compatibility**

- **FR-009**: The host interface MUST have a semantic version of its own, which `whisper extension validate` reports. A package
  MUST be accepted only if that version is in the range it requires.

**Publishers and signatures**

- **FR-010**: Packages MUST be signed with SSH keys of the types that commits are signed with, and the signature MUST count for
  extension packages only.
- **FR-011**: The publishers a site trusts MUST be in its policy, each with a name and one or more public keys, so that keys are
  replaced and withdrawn by a reviewed, signed commit. A key MUST belong to at most one publisher.
- **FR-012**: A package MUST be accepted only if the key that signed it belongs to the publisher its manifest names. An
  administrator MUST have added that key to the policy before. No command of this feature MUST change the policy. Where the
  policy lacks the publisher or the key, the refusal MUST give the key's fingerprint and the exact lines to add.
- **FR-013**: A signature says who made a package, not that it is safe. Reports MUST NOT call a package safe, and nothing MUST
  trust an extension more for being signed.
- **FR-014**: `whisper extension seal` MUST check an unsigned package as `validate` does, report every problem, and only if there
  is none write the list of its files. It MUST remove a signature that no longer fits the list, and leave one that does.
- **FR-030**: The publisher signs the list with `ssh-keygen`. The command and the documentation MUST give the exact line to run.
  Keys that an agent or a security key holds MUST work. WhisperCMS MUST NOT read, ask for, or store a publisher's private key.

**`whisper extension validate`**

- **FR-015**: The command MUST check a package folder completely without a site, a network, or running anything of it, and MUST
  report every problem that can be found, with file, line and column where there are some, and a way to fix it.
- **FR-016**: With a site named by `--site`, it MUST check the signing key against the site's policy too. Without one, it MUST say that it
  did not.

**`whisper extension install`**

- **FR-017**: The command MUST install from a folder on the same machine, and MUST NOT use the network. Other sources come with
  features 52 and 79.
- **FR-018**: It MUST make every check of FR-001 to FR-012 before it writes anything. If any fails it MUST change nothing.
- **FR-019**: It MUST write the package byte for byte to the place in the working copy that belongs to its publisher and name,
  as one step that is done wholly or not at all, and change nothing else that is versioned except the rules in
  `extensions/.gitattributes` and `extensions/.gitignore` that keep Git from altering its files or leaving them out.
- **FR-020**: It MUST NOT commit. The administrator reviews and signs the commit, and the rules about who may change which paths
  decide, as for every other change.
- **FR-021**: An installed extension MUST be replaced only when the command is told to, and the report MUST name both versions.

**On every load**

- **FR-022**: `whisper serve` MUST check every installed package in the commit it serves, by the policy of that commit, with
  the same checks as an install, before it listens. What it uses later MUST be exactly the bytes it checked.
- **FR-023**: A package that fails MUST NOT be loaded. It MUST be reported with its name and reason, in the log and in the
  report, and the server MUST serve without it.
- **FR-024**: Loaded and refused extensions MUST be part of the fingerprint that says whether two servers give the same answers.
- **FR-025**: `whisper validate` MUST report every problem of every installed package in the working copy.
- **FR-026**: No code of any extension MUST run in this feature.

**Reports**

- **FR-027**: The three commands MUST report for people and as JSON, with a published JSON Schema, and with exit statuses like those
  of the existing commands: one for a package that is refused, others for wrong use and for a folder that cannot be read.
- **FR-028**: Checks MUST be counted with their outcome and reason, and traced, without file contents.
- **FR-029**: Text that comes from a package MUST NOT be able to control the terminal or the log it is shown in.

### Key Entities

- **Package**: the files of one version of an extension, with their list and its signature.
- **Manifest**: who and what the extension is, its version, and what it requires.
- **Module**: the WebAssembly code of the extension; one for each package, but none for a child theme (feature 33).
- **Publisher**: a name and its public keys; part of the site's policy.
- **Host interface version**: what this version of WhisperCMS offers to extensions.
- **Installed extension**: a package at its place in the site repository; loaded or refused at each start.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: No package with a single byte changed, a file added, removed, or renamed, or a signature missing, altered, or made
  with a foreign key is ever installed or loaded. Tests do each of these to every file of a package.
- **SC-002**: After every refused, failed, or interrupted install, the working copy is exactly as before, in every test. The exceptions
  are the instant of a replacement, described under Edge Cases, and the two files with rules for Git, which may remain.
- **SC-003**: An administrator installs an extension of a publisher their site trusts with one command and one commit.
- **SC-004**: Every way in which a package can be refused has its own reason, and a message that says what to do.
- **SC-005**: 20 installed extensions with 1 MB each lengthen the start of a server by less than 200 milliseconds, and a site
  with none starts as fast as before. The start stays within the 1 second for 1,000 posts of feature 18.
- **SC-006**: A package at the size limits is validated in under 2 seconds.
- **SC-007**: A package made and signed on one supported platform is valid, and has the same fingerprint, on every other.
- **SC-008**: Validating a million damaged or random packages never ends the program, hangs it, or takes more than 128 MB of
  memory. Checking all extensions at a start adds at most 128 MB too, however many there are, and an idle server with 20
  extensions stays under 50 MB. (The last is replaced by SC-005 of feature 21, where modules stay loaded.)

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: only whole, unaltered packages of trusted publishers are accepted, every time (IX.7, IX.10). The
  cost to startup is bounded by SC-005.
- **Platforms**: the commands and the server on macOS, Windows, and Linux. The checks themselves work the same on every platform,
  as admin clients will use them (52, 78).
- **Core or extension**: core. What decides which extensions are accepted cannot itself be one.
- **Offline behavior**: everything works without a network.
- **Extensions, agents, and models**: no extension runs yet; the sandbox (21) is next. No extension can install or change one,
  and no model is involved.
- **Determinism (XI)**: which extensions are loaded depends only on the commit and the version of WhisperCMS.
- **Quality targets affected**: startup, determinism, error transparency, and arc42 scenarios S-11 and D-01.

## Assumptions

- Packages are folders, not archives. They are kept in Git as folders, where changes to templates can be reviewed, and
  unpacking archives from strangers is a risk of its own. A single file for delivery may come with the marketplace (79).
- A site has at most one version of an extension.
- Every installed plugin is loaded, and of the themes only the one that shows the site, or its parent for a child theme (changed on
  2026-12-22 and 2026-12-25 by features 25 and 33). Turning a plugin off without removing it comes with extension management (52).
  What a plugin or theme requires must be granted (21).
- Until then an extension is removed by deleting its folder and committing that.
- Dependencies of one extension on another are left out; the architecture's glossary is corrected accordingly.
- Templates and assets are only checked as files here. The template engine (23) and the theme runtime (25) check what is in them.
- A module is checked for being a valid core module of WebAssembly 2.0. Whether it asks for more than it was granted is checked by the sandbox (21).
- Getting a publisher's key from a source that can be relied on is up to the administrator, as with third-party package
  sources on servers. A marketplace (79) may later vouch for publishers' keys, so that a site can trust one marketplace instead
  of each publisher. The package and its signature stay as they are then.
- Trust in a publisher has no expiry date, like that in an admin's key; it ends when the policy says so.
- The host interface starts at version 0.1.0, as it offers nothing yet. Version 1.0.0 comes when its parts are complete.
