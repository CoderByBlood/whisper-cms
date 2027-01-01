# Feature Specification: One key file for secrets

**Feature Branch**: `088-one-key-file`

**Created**: 2027-01-01

**Status**: Draft

**Input**: User description: "Feature 88. One key file for secrets" (`docs/features.md`), and two security advisories of 2026-12-31 that stop every pull request.

## Clarifications

### Session 2027-01-01

- Q: The command that moves existing stores out of the systems' key stores would need the libraries that this feature removes. Is it left out? → A: Yes. Nothing was released, so nobody is known to have such a store. All three key stores go at once, and whoever has an old store is told to enter the secrets again.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The first secret makes its key (Priority: P1)

An operator stores the first secret of a site, without having set anything up. WhisperCMS makes a protection key, puts it into a file outside the site's folder that only this user can read, and says where that file is and that nothing opens the store without it. This is the same on macOS, Windows, and Linux, on a desktop as on a server without one.

**Why this priority**: Today a server without a desktop has no key store, so the default fails there, and each system behaves differently. Everything else here builds on this file.

**Independent Test**: On each system, store a secret in a new site with default settings, read the message, look at the file, start the server, and see that it uses the secret.

**Acceptance Scenarios**:

1. **Given** a new site with default settings, **When** the operator stores the first secret, **Then** a key file is made outside the site's folder, only its owner can read it, and the output names its path and says that it has to be backed up.
2. **Given** that store, **When** a second secret is stored, **Then** the same key is used and nothing is said about it again.
3. **Given** a server without a desktop session, **When** the operator stores a secret and starts the server as the same user, **Then** both work without any setting.
4. **Given** a store whose key file is gone, **When** any command needs the key, **Then** it fails, names the path where the key was expected, and makes no new key.
5. **Given** two sites of the same user, **When** each stores a secret, **Then** each has a key file of its own.

---

### User Story 2 - The site's folder can move (Priority: P1)

An operator renames or moves the site's folder. The store still opens, as its key is found by the store's own permanent ID and not by the folder's path.

**Why this priority**: Today the key is filed under the folder's path, so a move loses it, and with it every secret.

**Independent Test**: Store a secret, move the folder, and read the list of secrets and start the server from the new place.

**Acceptance Scenarios**:

1. **Given** a store with a key file, **When** the site's folder is moved or renamed, **Then** every command works as before.
2. **Given** another site made later at the old path, **When** it stores a secret, **Then** it gets an ID and a key of its own, and the moved site keeps its key.
3. **Given** a store and its key file brought to another computer, each to its place, **When** a command runs there, **Then** the store opens.

---

### User Story 3 - The operator supplies the key (Priority: P2)

An operator of containers supplies the key, as a mounted file or in the variable. A file that belongs to `root` and that the server's group may only read, as Kubernetes provides it, is accepted. A file that everybody can read is refused.

**Why this priority**: Servers in containers need it, and the present rule refuses what Kubernetes mounts for a server that does not run as `root`.

**Independent Test**: Offer key files with each combination of owner and rights, and see which are accepted, warned about, and refused.

**Acceptance Scenarios**:

1. **Given** a key file that only its owner, this user, can read, **When** it is used, **Then** it is accepted without a word.
2. **Given** a key file that belongs to `root`, and that its group may read but not write, and others not at all, **When** it is used, **Then** it is accepted.
3. **Given** a key file that others can read or write, or that its group can write, or that belongs to another user than this one and `root`, **When** it is used, **Then** it is refused with what is wrong and how to repair it.
4. **Given** the key in `WHISPER_SECRETS_KEY` and the setting for it, **When** a command runs, **Then** it works as before.
5. **Given** a key file that the settings name and that does not exist, **When** the first secret is stored, **Then** the command fails and names the command that makes such a file; WhisperCMS makes only the file in its own place by itself.

---

### User Story 4 - A change of the key survives a crash (Priority: P2)

An operator replaces the key. Whatever moment the computer fails at, the store opens afterwards, with the old key or the new one. Two commands at the same moment never make two keys.

**Why this priority**: A lost key means that every secret is lost. Today choosing and making the key happens before the store is locked, so two first commands could each make one.

**Independent Test**: Stop a re-key after each of its steps, and run many first commands at once; then open the store each time.

**Acceptance Scenarios**:

1. **Given** a re-key that stopped after any of its steps, **When** the next command runs, **Then** it opens the store and finishes the re-key, also if only the pending key is left.
2. **Given** a site without a store, **When** ten commands store ten different secrets at the same moment, **Then** there is one key and the store holds all ten.
3. **Given** a finished re-key, **When** the old key is tried, **Then** it does not open the store.

---

### User Story 5 - Clear words for whoever has an old store (Priority: P3)

Somebody tried an early build, whose key is in the Keychain, the Credential Manager, or the Secret Service. They are told what changed and what to do.

**Why this priority**: Nobody is known to be in this position, but a store that stops opening without an explanation would be wrong.

**Independent Test**: Use the setting `"platform"`, and a store made by an earlier build, and read the messages.

**Acceptance Scenarios**:

1. **Given** settings with `secrets.key = "platform"`, **When** any command loads them, **Then** it refuses them, says that this choice no longer exists, and names the line to remove.
2. **Given** a store of an earlier build and no key for it, **When** a command needs the key, **Then** it says that the key may be in the system's key store, that this version does not read it, and how to begin anew.
3. **Given** a store of an earlier build whose key came from a file or the variable, **When** any command runs, **Then** it works, and the store gets its ID with the next change.

---

### User Story 6 - Two known weaknesses are closed (Priority: P1)

An author writes a `style` with many brackets within each other, by mistake or on purpose, on a site that permits `style`. The page is cleaned and shown; nothing ends. A contributor opens a pull request, and no known weakness of a library stops it.

**Why this priority**: `main` and every pull request are red until both advisories are settled.

**Independent Test**: Clean content with 1,000 brackets within each other in a `style`, and run the checks for known weaknesses.

**Acceptance Scenarios**:

1. **Given** a site that permits `style`, **When** content has a `style` with any number of brackets within each other, **Then** it is cleaned without a crash.
2. **Given** ordinary styles with colours, calculations, and gradients, **When** they are cleaned, **Then** they stay as they were.
3. **Given** the libraries of this version, **When** they are compared with the lists of known weaknesses, **Then** none is found, and none is exempted.

### Edge Cases

- The user has no home folder, as some accounts of services: the command says that it has no place for a key, and names the two settings that give one.
- Somebody stores secrets as another user than the server runs as: the server names the path where it looked and the user it runs as.
- The standard place lies within the site's folder, for example because the home folder is the site's folder, or through a link: it is used with a warning that a copy of the folder carries the key too.
- A copy of the site's folder on the same computer has the same ID, and so the same key. A re-key of one leaves the other without its key, and the command says so.
- A file is already in the key's place but holds no key: it is an error and the file is never overwritten.
- The disk is full, or the key's folder cannot be written: no store is made, and no secret is taken as stored.
- The folder of the keys is readable by others: WhisperCMS makes it for its owner only, and the rights of the file decide.
- On Windows the rights of a key file cannot be read, such as on a network drive: a warning, and the key is used.

## Requirements *(mandatory)*

### Functional Requirements

**Where the key is**

- **FR-001**: Without any setting, the protection key MUST be kept in a file outside the site's folder, at a place that depends only on the user and the store's ID, by the same rules on every system.
- **FR-002**: That file MUST be made with the first secret, hold a new random key, and be readable and writable by its owner only, on Windows too.
- **FR-003**: When it makes a key, WhisperCMS MUST say where the file is, and that nothing opens the store without it. The key itself MUST NOT appear in any output, log, or error.
- **FR-004**: WhisperCMS MUST NOT make a new key while a store exists, and MUST NOT overwrite any file that it did not make as a key for this store.
- **FR-005**: Each store MUST have a permanent random ID, which finds its key after the site's folder was moved. The ID is no secret. An altered ID MUST NOT open a store with another key.
- **FR-006**: The settings MUST still accept a key file by its path, and the key in the variable. WhisperCMS makes or changes neither of them by itself.
- **FR-007**: The key stores of the systems MUST NOT be used any more. Their setting MUST be refused with what to do instead.

**Rights**

- **FR-008**: On macOS and Linux, a key file MUST be accepted if it belongs to this user and only they can read or write it, or if it belongs to `root`, its group can at most read it, and others can do nothing. Any other MUST be refused.
- **FR-009**: On Windows, WhisperCMS MUST make the key file readable by its owner only, and MUST warn if others can read a key file that it uses.
- **FR-010**: A key file that lies within the site's folder MUST give a warning where WhisperCMS finds it there; a path in the settings that says so plainly stays refused, as today.

**Making and changing**

- **FR-011**: Choosing, making, and changing the key MUST happen under the lock under which the store is written.
- **FR-012**: After a crash at any step, the next command MUST open the store with the current or the pending key, and finish what was begun, also when only the pending one is left.
- **FR-013**: Without a file by path, a re-key MUST make the new key by itself, and remove the old one once the store is sealed with the new one.
- **FR-014**: The encryption and every rule about who reads a secret MUST stay as they are. Stores of earlier builds MUST open with a key from a file or the variable.

**Words**

- **FR-015**: Every failure to find a key MUST name the place that was looked at, and what to do.
- **FR-016**: The guide MUST say where the key is on each system, that a backup with both the store and its key is as secret as what is in the store, that a device's own backup may hold both, and that the key does not protect a server that was taken over.

**Known weaknesses**

- **FR-017**: Cleaning a permitted `style` MUST end without a crash, whatever it holds.
- **FR-018**: This version MUST NOT contain a library with a known weakness, and none may be exempted.
- **FR-019**: The guide MUST name what cleaning a `style` now leaves out, such as `var()`.

### Key Entities

- **Protection key**: The random key that the store is sealed with. One is current; during a change, one is pending.
- **Key file**: Holds one key as text. It is WhisperCMS's own, in the standard place, or the operator's, at a path in the settings.
- **Store ID**: A random name of a store, made with it and never changed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On macOS, Windows, and Linux, a new user stores a first secret and starts the server with one command each, and no setting.
- **SC-002**: After a move of the site's folder, 100 % of the secrets open.
- **SC-003**: For a stop after each step of making and of changing a key, the store opens afterwards in 100 % of the cases.
- **SC-004**: Ten first commands at the same moment leave one key and ten secrets, in 100 of 100 tries.
- **SC-005**: The same tests of keys run on all three systems, and none needs a desktop session or a service of the system. Only the rights of files differ.
- **SC-006**: No known weakness is in the libraries of this version, with no exemption, and nothing that existed only for the systems' key stores is left, in the program, its libraries, or its checks.
- **SC-007**: A `style` with 1,000 brackets within each other is cleaned without a crash.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety (VII), as no key is lost by a move, a crash, or two commands at once. On a desktop a key file is protected by the user's account and the disk's encryption instead of the system's key store; the user decided this on 2026-12-29. DX gains too, as contributors on Linux need no key service any more.
- **Platforms**: Both. Servers and authors on macOS, Windows, and Linux. Android, iOS, and iPadOS use the same file once the admin client exists (41), in the app's own folder.
- **Core or extension**: Core primitive. Secrets are the core's (IX.4).
- **Offline behavior**: All of it works without a network.
- **Extensions, agents, and models**: Extensions get no way to the store or its key. No agent or model is involved.
- **Quality targets affected**: None. The key is read once at a start.

## Assumptions

- The standard place is the folder that each system intends for a program's own data of one user. The plan names it.
- The store's ID is kept with the store, so a backup of the store has it.
- The store is authoritative data of one server (IV). Its key file is the only other file that a backup must hold.
- Anybody who can act as the same user can read the key. That is the protection that was chosen for desktops; a passphrase was decided against.
- `whisper health` and the hardening guide (85, 87) warn of more later, such as a server that runs as `root`.
- The advisories are RUSTSEC-2026-0752 (`zbus`), which goes with the Secret Service, and RUSTSEC-2026-0756 (`ammonia`), which was tried in our own code and is real there.
