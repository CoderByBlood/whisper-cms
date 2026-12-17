# Feature Specification: Commit Signer Verification

**Feature Branch**: `008-commit-signer-verification`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "Feature 08. Commit signer verification — Verify that every commit a
server would serve is validly signed by a signer that policy authorizes for the paths it changes.
An unauthorized commit is refused and reported, and the last verified commit is checked out
instead. This applies at startup and to every later pull. *(IX, X)*"

## Clarifications

### Session 2026-12-17

- Q: What does a brand-new instance trust before it has verified anything itself? → A: A pinned
  commit: the operator names a trusted commit in the instance settings, and every commit after it
  is verified, starting with the policy at that commit. The setting is required before the first
  clone; existing unsigned history before it is never checked.
- Q: Which commit signature formats are accepted? → A: SSH signatures only (Git's SSH signing).
  OpenPGP may be added later.
- Q: How does the policy say which admins may change which paths? → A: A new `signers` policy kind
  (reserved by feature 05) grants path patterns to roles or admins, deny by default; `whisper init`
  writes one letting the first admin change everything.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Serve only commits made by people the site's policy trusts (Priority: P1)

A site owner runs `whisper pull` on an instance. Every commit the pull would bring into an
environment branch is checked: it must be signed, the signature must be valid, the signing key must
belong to an enabled admin in the site's policy, and that admin must be allowed to change every path
the commit changes. Commits that pass are taken; the first commit that fails stops that branch at
the last commit that passed, and the failure is reported with the commit, the signer if one could
be identified, and the reason. The working copy shows only verified commits.

**Why this priority**: Constitution X.7 and IX.9 require it before any commit is served: without
it, anyone who can push to the remote, or who steals the remote's token, can change what a site
serves, and roles in policy can be bypassed by pushing directly. Every server feature from 18 on
depends on it.

**Independent Test**: Create a site whose policy gives one admin a signing key. Push a commit that
admin signed, then an unsigned commit, then one signed by an unknown key, then one signed by an
admin not allowed to change the path it changes. Pull after each: the first is taken; each of the
others is refused with its own reason, and the branch and working copy stay at the last verified
commit.

**Acceptance Scenarios**:

1. **Given** an instance at a verified commit, **When** the remote branch gains commits each signed
   by an admin the policy allows to change what it changes, **Then** `whisper pull` takes them all,
   reports them as verified, and exits 0.
2. **Given** an instance at a verified commit, **When** the remote branch gains an unsigned commit,
   **Then** `whisper pull` refuses it with reason "unsigned", leaves that branch and the working
   copy at the last verified commit, still updates the other environment branches, and exits 65.
3. **Given** a remote commit whose signature does not match its content, or was made by a key no
   admin in the policy holds, or by a disabled admin, **When** the instance pulls, **Then** the
   commit is refused with the matching reason ("bad signature", "unknown signer", "disabled
   signer").
4. **Given** an admin whose roles allow content changes only, **When** that admin signs a commit
   that changes the site configuration or the policy, **Then** the commit is refused as "not
   authorized", naming the first path the admin may not change.
5. **Given** the remote branch has verified commit B, then a refused commit C, then commit D signed
   by an authorized admin, **When** the instance pulls, **Then** the branch stops at B and D is not
   taken, because every commit before it must be verified too.
6. **Given** a branch stopped at B because C was refused, **When** an admin replaces the remote
   history after B (removing C) and the instance pulls, **Then** the new commits are verified and
   taken as a normal update.

---

### User Story 2 - Policy governs its own changes (Priority: P1)

An administrator adds a new editor and gives them a signing key, in one commit. Another admin
changes the policy so they may change more paths. The instance must judge each commit by the policy
that was in force before it, so nobody can authorize themselves in the same commit that uses the
authority.

**Why this priority**: Without it a single unauthorized commit that rewrites `policy/` could grant
itself every right, and verification would mean nothing.

**Independent Test**: In one commit, an admin without `policy.change` adds their own key to a role
that may change everything. The commit is refused. An administrator with `policy.change` then makes
the same change; it is accepted, and a later commit by the newly authorized admin is accepted too.

**Acceptance Scenarios**:

1. **Given** a commit that changes `policy/`, **When** it is verified, **Then** its signer must be
   authorized by the policy of its parent commit, not by the policy it introduces.
2. **Given** a verified commit that adds an admin's key, **When** that admin signs the next commit,
   **Then** the next commit is judged by the policy that includes the key, and is accepted if the
   admin is allowed to change what it changes.
3. **Given** a verified commit that removes an admin's key or disables the admin, **When** that admin
   signs a later commit, **Then** the later commit is refused, while the admin's earlier commits stay
   verified.
4. **Given** a commit whose policy files are invalid, **When** it is verified, **Then** it is refused
   as "invalid policy", with the problems reported as `whisper policy validate` reports them,
   because no later commit could be judged by it.

---

### User Story 3 - Start trusting a site from a known commit (Priority: P1)

An operator sets up a new instance. Before anything has been verified on this machine, the instance
needs a commit it trusts, from which every later commit is verified.

That is a commit the operator names in the instance settings (the trusted commit). It is
trusted as-is, with the policy it holds; every commit after it is verified. Commits before it are
never checked, so a site with older unsigned history can still be served from a chosen point.

**Why this priority**: Every verification chain needs a start. If it is wrong, an attacker who can
replace the remote's whole history before the first clone controls the site.

**Independent Test**: Point a new instance at a remote, with the trusted commit configured, and pull:
the instance accepts the history only if it starts from the trusted commit. Point it at a remote
whose history does not include that point: nothing is checked out, and the pull exits 65.

**Acceptance Scenarios**:

1. **Given** a new instance with a trusted commit configured, **When** it clones a remote whose
   environment branches descend from that point, **Then** every commit after the point is verified
   before anything is checked out.
2. **Given** a remote whose history does not contain the trusted commit, **When** the instance clones
   it, **Then** no environment branch is taken, nothing is checked out, the reason is reported, and
   the command exits 65.
3. **Given** an instance that has already verified commits, **When** it pulls again, **Then** only
   the commits after each branch's last verified commit are verified.

---

### User Story 4 - Know what is verified, at startup and on demand (Priority: P2)

An operator, or the server when it starts (feature 18), needs to know that every environment
branch on disk is at a verified commit, without the network.

**Why this priority**: The constitution applies verification at startup as well as on pull. A
branch moved by hand, or a record of verified commits that no longer matches the repository, must
be caught before serving.

**Independent Test**: Verify a site, then move a branch by hand to an unverified commit. `whisper
integrity` reports that branch as not verified and exits 65; the startup check refuses it the same
way. Restore the branch: both report the repository sound.

**Acceptance Scenarios**:

1. **Given** every environment branch is at its last verified commit, **When** `whisper integrity`
   runs, **Then** it reports each environment's verified commit and the repository as sound.
2. **Given** an environment branch that points at a commit that was not verified on this instance,
   **When** `whisper integrity` runs, **Then** it reports the branch as "unverified", naming the
   branch and commit, and exits 65, writing nothing.
3. **Given** the startup check (the use case feature 18 calls), **When** a branch is unverified,
   **Then** the check verifies the commits between the branch's last verified commit and its head
   without the network, and serves the last verified commit if any of them is refused.

---

### Edge Cases

- **A commit with several parents (a merge)**: it is verified like any other: its signer must be
  authorized for every path it changes compared with its first parent, by the policy of its first
  parent. Every commit it brings in from its other parents is verified on its own.
- **A merge made the wrong way round** (the branch's verified history is only its second parent, as
  plain `git pull` makes on a diverged clone): the branch stays where it is and the merge is refused
  as "reversed merge". Its first parent may predate a policy change, so accepting it would let a
  removed admin sign under the old policy, or undo later changes unseen. Admins rebase, or merge
  into the branch.
- **Commits only on branches that are not environments**: never verified, because they are never
  served.
- **The same commit reached through two environment branches**: verified once; the result is reused.
- **A commit that changes no files** (an empty commit): still needs a valid signature by an enabled
  admin in the policy; no path rule applies.
- **A signature made with a key that has expired or been revoked elsewhere**: only the site's policy
  says which keys count. Signature timestamps are not trusted, because the signer chooses them.
- **A commit signed by a hosting service** (for example a pull request merged in a web interface,
  signed with the service's key): refused as "unknown signer", like any key no admin holds. Admins
  merge and sign locally, or rebase, instead.
- **Authors and committers named in a commit**: they are not evidence of who made it; only the
  signature is. A report shows the identity the key belongs to.
- **The remote rewrites history before the last verified commit**: refused as a rewrite, as in
  feature 07; verification never accepts a branch that does not descend from its last verified
  commit.
- **The working copy has local changes when an update is refused**: the working copy rules of
  feature 07 apply unchanged.
- **The record of verified commits is missing or damaged**: each branch is treated as having no
  verified commit after the trusted commit, and its whole history after that point is verified
  again; nothing is served from a record that cannot be read.
- **A very large first verification** (thousands of commits): it completes within SC-002, and
  progress is observable through telemetry.
- **A policy that gives no one the right to change some path**: commits changing that path are
  always refused; `whisper policy validate` does not warn, because this can be intended.
- **A commit that does not descend from the trusted commit or a verified commit** (a separate
  root, or history that never joins it): refused as "unrelated history", since no policy can judge
  it.
- **A commit that changes a path that could never be part of a site** (such as a name the working
  copy refuses): refused as "refused path".
- **Several reasons apply to one commit**: the first in the order reversed merge, unrelated
  history, unsigned, unsupported signature, bad signature, unknown signer, disabled signer, invalid policy of the
  trusted commit, refused path, not authorized, invalid policy of the commit itself is reported.

## Requirements *(mandatory)*

### Functional Requirements

**Signers and keys**

- **FR-001**: The policy MUST be able to give each admin identity zero or more public signing keys.
  A key MUST belong to at most one admin; a key given to two admins is a policy problem reported at
  its position.
- **FR-002**: Commits MUST be accepted only when they carry an SSH signature (Git's SSH signing
  format). A commit signed in any other format (such as OpenPGP or X.509) MUST be refused as
  "unsupported signature".
- **FR-003**: Keys MUST be written in the policy in the one-line OpenSSH public-key form (for
  example `ssh-ed25519 AAAA… comment`), and validated with the rest of the policy; a key that cannot be read is a problem at its
  position.
- **FR-004**: Only admin identities sign commits that environments serve in this feature. System
  identities (such as `system:server` applying approved change proposals, feature 58) are given
  signing keys by the features that need them.

**Signer rules**

- **FR-005**: The policy MUST say which admins may change which paths of the site repository in a
  new policy kind, `signers`, reserved by feature 05: each rule grants one or more path patterns
  (such as `content/**` or `site.toml`) to roles, to admins, or both. Signer rules MAY be split
  across several files, like roles and identities.
- **FR-006**: A path no rule allows an admin to change MUST be denied to that admin (deny by
  default), and the rules MUST be decided by the policy engine of feature 05, so every decision is
  explainable and named in reports.
- **FR-007**: `whisper init` MUST write signer rules that let the admin it names change every path,
  and give that admin a place for their key, with comments explaining both.
- **FR-008**: `whisper policy validate` MUST check signer rules and keys with the rest of the policy,
  reporting each problem with its file, line, and column.

**Verification**

- **FR-009**: A commit MUST be verified only when it is about to be taken into an environment branch
  or checked out, and only once per instance; the result MUST be recorded, so later pulls verify
  only new commits.
- **FR-010**: A commit MUST be accepted only if all of these hold, judged by the policy of its first
  parent (or, for the first commit after the trusted commit, the policy at the trusted commit): it is
  signed; the signature is valid for the commit's content; the key belongs to an admin in that
  policy; the admin is enabled; and the admin may change every path the commit changes compared with
  its first parent.
- **FR-011**: A commit whose own policy files are invalid MUST be refused as "invalid policy",
  because the commits after it could not be judged.
- **FR-012**: An environment branch MUST move only to the last commit before the first refused
  commit on its way to the remote head. Every commit between the branch's last verified commit and
  the new position MUST be verified, including those brought in through merges. The branch's last
  verified commit MUST be on the first-parent line of the new position; otherwise the branch MUST
  NOT move, and the merge that left the line MUST be refused as "reversed merge".
- **FR-013**: The working copy MUST only ever be updated to a verified commit.
- **FR-014**: Verification MUST happen at the first clone, on every pull, and in the startup check
  (FR-020), so no path to serving skips it.
- **FR-015**: Verification MUST need no network and no secret: only the repository and public keys.

**Trust anchor**

- **FR-016**: The instance settings MUST hold a trusted commit, the full id of a commit in the
  site's history. It MUST be set before the first clone: a pull without it, or with a value that is
  not a full commit id, exits 78 before contacting the remote. A remote whose environment branches
  do not descend from it is refused (exit 65), and nothing is checked out.
- **FR-016a**: The trusted commit is trusted as-is, with the policy it holds; it MUST still be
  checked by feature 07's integrity rules. Changing the setting later trusts the new commit as
  well; commits already verified stay verified.

**Reporting**

- **FR-017**: `whisper pull` MUST report, for each environment, the commits verified and, when a
  commit is refused, its id, the admin its key belongs to (if any), and the reason (reversed merge,
  unrelated history, unsigned, unsupported signature, bad signature, unknown signer, disabled signer, invalid policy
  of the trusted commit, refused path, not authorized with the first path denied, or invalid
  policy of the commit itself), in text and in JSON. A refusal MUST make the command exit 65 after every other branch is
  updated.
- **FR-018**: Each refusal MUST also be recorded as a warning event with the commit, the identity
  (if any), and the reason, so a running server reports it through telemetry.
- **FR-019**: `whisper integrity` MUST report an environment branch whose head was not verified on
  this instance as a problem ("unverified"), with its branch and commit, and MUST still write
  nothing.

**Startup check**

- **FR-020**: The application MUST provide a startup check for feature 18: without the network, it
  verifies every environment branch from its last verified commit to its head, moves a branch back
  to its last verified commit if a commit is refused, and reports what it refused.

**Security and observability**

- **FR-021**: Reports, logs, metrics, and traces MUST name commits, identities, key fingerprints,
  paths, and reasons only: never signatures, key material beyond fingerprints, display names, or
  file contents.
- **FR-022**: Each verification MUST record a span and metrics: the commits verified and refused, by
  reason, and the time taken.

### Key Entities *(include if feature involves data)*

- **Signing key**: a public key in the policy, belonging to one admin identity; known by its
  fingerprint.
- **Signer rule**: part of the policy saying which admins (directly or through roles) may change
  which paths.
- **Commit verdict**: the result of verifying one commit: accepted with its signer, or refused with
  the reason, the signer if known, and the first denied path.
- **Verified commit record**: for each environment branch on an instance, the last commit verified
  there; kept with the repository, outside the working copy and out of Git history.
- **Trusted commit**: the commit an operator names in the instance settings as the start of trust
  for an instance; trusted with the policy it holds.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In tests, 100 % of unsigned, unsupported, wrongly signed, unknown-signer, disabled-signer, and
  unauthorized commits are refused, and no refused commit, and no commit after one, ever reaches the
  working copy or an environment branch.
- **SC-002**: Verifying 1,000 new commits that each change up to 10 files takes under 10 seconds on
  the reference machine, and a pull with nothing new adds under 100 milliseconds for verification.
- **SC-003**: Every refusal names the commit, the reason, and (when known) the signer, so an operator
  can find and fix the cause without reading logs in 100 % of the refusal tests.
- **SC-004**: A commit that changes the policy can never authorize itself: in tests, every commit is
  judged by its parent's policy.
- **SC-005**: Recovery after a refusal needs no manual change on the instance: once the remote
  history no longer contains the refused commit after the last verified one, the next pull takes the
  new commits.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety — signed, attributable commits authorized by policy before serving
  (X.2, X.7, IX.9); performance is protected by verifying each commit once (SC-002).
- **Platforms**: Server (macOS, Windows, Linux). Admin clients sign commits in feature 45; they
  verify the same way when they pull, through the same use case.
- **Core or extension**: Core primitive: commit verification is the trust boundary of the Git
  channel and must not depend on untrusted code.
- **Offline behavior**: Verification needs no network (FR-015); only fetching does.
- **Extensions, agents, and models**: N/A — extensions cannot sign commits or change signer rules;
  no model is involved.
- **Quality targets affected**: Pull time and startup time (SC-002).

## Assumptions

- Creating signed commits (the admin client, and `system:server` applying change proposals) belongs
  to features 45 and 58; tests here create signed commits with standard tools.
- The policy engine, identity model, and policy files of feature 05 are extended, not replaced; a
  new policy kind or new identity fields follow its schema-version rules.
- The review branch is never served, so it is not verified here; who may commit decisions to it is
  feature 59.
- The verified commit record is local state of an instance, like feature 07's working-copy record;
  anyone who can change it can change the repository itself.
- Feature 07's pull, integrity check, and exit statuses are reused: a refusal exits 65 like a
  refused rewrite.
