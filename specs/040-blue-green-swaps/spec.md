# Feature Specification: Blue-Green Configuration Swaps

**Feature Branch**: `040-blue-green-swaps`

**Created**: 2026-12-28

**Status**: Approved

**Input**: User description: "Feature 40. Blue-green configuration swaps — Apply a pulled commit that changes configuration, extensions, or policies by starting a new instance on that commit and switching traffic to it once it is ready. If the new instance fails to become ready, the old one keeps serving and the failure is reported. (XI)"

**Terms**: *Look*, *take up*, *content*, *configuration*, *notice*, and *waiting change* are those of feature 39: configuration is `site.toml` and what is in the folders `policy/`, `extensions/`, and `settings/`. *Served commit*, *fingerprint*, and *health address* are those of feature 18. An *instance* is a whole site in service: one commit with its configuration, policy, extensions, and content, made in the order of a start, none of which changes while it exists except its content. The *old* instance is the one that visitors get when a change arrives; the *new* one is made for the change. An instance is *ready* when it has done everything that a start does before it listens, and has shown its *sample pages* (FR-007). A *swap* is making a new instance and giving it the visitors. The *server* is what the operator started once and what goes on through all swaps.

## Clarifications

### Decided before, 2026-12-27 (feature 39)

- Q: What happens to a change that a running server cannot apply? → A: Once it is detected, a restart happens by itself, so that all changes are applied uniformly and never in part.
- Q: What needs that? → A: Only a change of configuration. A change of content never does.

### Session 2026-12-28

- Q: What must a new instance show before visitors get it? → A: Besides a completed start, it answers sample pages: the front page and one page of each kind. If one fails that the old instance can show, the swap is given up.
- Q: What about changes that are not in Git: the server's own settings, its secrets, and a new version of the program? → A: They need a restart by the operator, as today.
- Q: What does a server that is started serve, if the newest commit cannot be served? → A: The commit that it served last, with a clear warning (approved with the plan, with the five other changes that the plan names).
- Q: What if a commit withdraws a right that a plugin or the theme cannot be without? → A: It always takes effect: the swap goes ahead without that extension, with a warning. Without the theme, visitors see the built-in pages (found and approved during implementation; FR-028).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A change of configuration comes into force by itself (Priority: P1)

An owner changes the site's title, adds a menu entry, or installs a plugin, and pushes the commit. Shortly afterwards visitors have the changed site. Nobody restarted anything.

**Why this priority**: This is the feature. Until now each such change waits for a person at the server's machine, and holds back all content that comes after it.

**Independent Test**: Bring commits that change each sort of configuration to a running server, and compare every answer afterwards with that of a server started on the same commit.

**Acceptance Scenarios**:

1. **Given** a running server, **When** a verified commit that changes the configuration is in its repository, **Then** a swap begins at the next look, and visitors get the new state without anybody doing something.
2. **Given** a finished swap, **When** any address is asked for, **Then** the answer is the one that a server started on that commit gives, and the fingerprint is the same.
3. **Given** a commit that changes configuration and content, **When** it is applied, **Then** both come into force at the same moment.
4. **Given** several new commits, **When** one of them changes the configuration, **Then** the server goes to the newest one in a single swap, and no state in between is shown.
5. **Given** new commits that change only content, **When** the server looks, **Then** it takes them up as before, without a swap.
6. **Given** a commit that installs, updates, or removes a plugin or a theme, or changes what one is granted, **When** the swap is finished, **Then** exactly the extensions and rights of that commit are in force.

---

### User Story 2 - Visitors do not notice the swap (Priority: P1)

Fifty visitors read the site, one downloads a large file, and another has just sent a form to a plugin's endpoint while the owner's change comes into force. Nobody gets an error.

**Why this priority**: Without this a swap would be no better than the restart it replaces.

**Independent Test**: Ask for pages, files, feeds, and endpoints without a pause, over old and new connections, with and without HTTPS, while many swaps happen; no request fails, and each answer is that of one of the two states.

**Acceptance Scenarios**:

1. **Given** visitors who ask without a pause, **When** a swap happens, **Then** no connection is refused or cut and no request fails because of it.
2. **Given** a request that began before the swap, **When** it is answered, **Then** all of the answer is from the old instance.
3. **Given** a request that begins after the first one was answered by the new instance, **When** it is answered, **Then** the new instance answers it, also on a connection that was open before.
4. **Given** a download that is under way, **When** the swap happens, **Then** it goes on and ends with the file it began with.
5. **Given** a new instance that is being made, **When** visitors ask for pages, **Then** the old one answers them as quickly as the targets of the site demand.
6. **Given** something that watches the server, such as a service manager or a load balancer, **When** a swap happens, **Then** it sees one server that was healthy all the time and never ended.

---

### User Story 3 - A change that does not work changes nothing (Priority: P1)

An owner pushes a `site.toml` with a mistake, or a plugin that fails when it starts. Visitors go on reading the site as it was. The operator learns what is wrong.

**Why this priority**: A server that changes itself without a person beside it must not be able to put itself out of service.

**Independent Test**: For each way a start can fail, bring a commit that causes it; see that every answer stays that of the old instance, what is reported, and that a repaired commit is applied.

**Acceptance Scenarios**:

1. **Given** a commit whose configuration, policy, or content is invalid, **When** the server looks, **Then** the old instance goes on serving, and each problem is reported with its file, line, and fix, as `whisper validate` reports it.
2. **Given** an extension that is not signed as it must be, needs another version of the host, or fails when it starts, **When** the new instance is made, **Then** it is given up and the report names the extension and the reason.
3. **Given** a theme that starts but cannot show the front page or a page of some kind, **When** the new instance is tried, **Then** it is given up before any visitor gets it, and the report names the page and the reason.
4. **Given** a new instance that takes too long to become ready, **When** the time allowed has passed, **Then** it is given up, and the report says at which step it was.
5. **Given** a change that failed, **When** a repaired commit arrives, **Then** the server applies it by itself.
6. **Given** a change that failed because of its commit, **When** nothing new arrives, **Then** the server does not try the same again and again, and the log has the failure once a day.
7. **Given** a change that failed because of something passing, such as a full disk, **When** the cause is gone, **Then** the server applies the change by itself, or at the latest with the next commit.
8. **Given** a failed change, **When** later commits change only content, **Then** they wait with it: nothing is applied in part.
9. **Given** a failed change, **When** the server is started again, such as after a reboot, **Then** visitors get the site as it was before, and the operator is told at the start and in the log which commit is not in force and why.
10. **Given** a server that serves an earlier commit after such a start, **When** a repaired commit arrives, **Then** it is applied as by any other server.

---

### User Story 4 - An unauthorized change of configuration never takes effect (Priority: P1)

Somebody who may write posts pushes a commit that grants a plugin more rights, or changes the policy so that they may.

**Why this priority**: From now on a commit reaches the running configuration without a person in between, so the check of its signer is all that protects it.

**Independent Test**: Bring commits that change each sort of configuration, unsigned and signed by identities without the right, also ones that first widen their own rights; none leads to a new instance.

**Acceptance Scenarios**:

1. **Given** a commit whose signer may not change what it changes, **When** the server looks, **Then** no new instance is made, and it is reported as refused.
2. **Given** a commit that changes the policy, **When** it is checked, **Then** the policy before it decides, never the one that it brings.
3. **Given** a new policy in force, **When** later commits are checked, **Then** it decides about them, and about those before it nothing changes.

---

### User Story 5 - An operator sees what was applied and what was not (Priority: P2)

An owner says "I changed the menu an hour ago". The operator sees in the log or the metrics whether it was applied, when, and if not, why not.

**Why this priority**: Whoever does not start a server themself needs another way to learn how the start went.

**Independent Test**: For each outcome of a swap, find it and its reason from the log alone and from the metrics alone.

**Acceptance Scenarios**:

1. **Given** a finished swap, **When** the operator reads the log, **Then** it names both commits, what sort of configuration changed, how long it took, the new fingerprint, and what a start reports.
2. **Given** a swap that failed, **When** the operator reads the log and the metrics, **Then** they say which commit waits, since when, at which step it failed, and why.
3. **Given** a failed swap, **When** the health address is asked, **Then** the server is healthy: it serves the site.

---

### User Story 6 - Stopping during a swap (Priority: P3)

An operator stops the server, or the machine loses its power, while a new instance is being made or takes over.

**Why this priority**: It is rare, but it must not leave a state that needs help.

**Independent Test**: Stop and kill a server at many points of a swap, start it again, and compare with a normal start.

**Acceptance Scenarios**:

1. **Given** a swap under way, **When** the operator stops the server, **Then** it ends within the time that a stop may take, and requests in progress are finished as at any other stop.
2. **Given** a server that is ended at any point of a swap, **When** it is started again, **Then** it serves the newest verified commit as after any other end, and nothing that is left over does harm or stays.

### Edge Cases

- **A newer commit arrives while a new instance is being made**: the swap goes on to its end, and the newer state is taken up right after it. Otherwise a site with frequent commits might never change. There are never two new ones at once.
- **A commit takes the change back** before the swap: if the newest state has the configuration that is in force, it is taken up as content, without a swap.
- **A configuration that is written differently but means the same**, such as a changed comment: nothing visible changes; whether there is a swap is up to the server.
- **The base address, a redirect, or the permalinks change**: addresses, sitemap, and feeds are the new ones from the swap on, and former addresses lead to the new ones as after a restart.
- **The served environment is taken out of `site.toml`** or gets another branch: without it, the change is refused with this reason; with another branch, that branch is served after the swap if its commits are verified.
- **Automatic HTTPS** for another host name: the change is applied by itself only if the certificate in use has the name. Otherwise it fails with this reason, the old site stays, and a restart gets the certificate, as today. For names that stay, the present one is used on, without asking for another.
- **A browser with a page of the old state** asks for a style sheet or script of the old theme after the swap: it gets what a restart would give it, as assets are addressed by their version.
- **Limits per visitor**: a visitor cannot use a swap to get rid of a limit that both configurations have.
- **A plugin that is called when the server starts**: it is called for the new instance before that is ready, while the old one still serves. If the new instance is then given up, the plugin was told of a start that no visitor saw. The guide says so.
- **A plugin's call that is under way** in the old instance, such as a call to a service: it may finish within its limits.
- **An extension that a start would refuse and serve the site without**: a swap is given up instead, unless the old instance does without it too.
- **Nothing was served yet**, or the commit that was served last is not in the verified history of the branch, is of another environment, or cannot be served any more either: the start is refused with the reason for the newest commit, as today.
- **An extension that was in quarantine** in the old instance is not in the new one, as after a restart.
- **Too little memory or disk space for two instances**: the new one is given up and the old one goes on.
- **A site so large that building its index takes minutes**: visitors get the old state until then, however long it is within the time allowed.
- **A rewritten history** is refused as before and never swapped to; that still needs a person.
- **Two servers for two environments** of one site on the same machine: each swaps for itself.
- **Settings of the server's own machine** that were changed since its start stay without effect at a swap (FR-018). A changed secret alone has none until the next swap or restart.
- **A kind of page that is new or gone**, such as the first item of a new content type: the old instance cannot show it, so a failure there does not stop the swap, but is a warning.
- **A fault on one particular page** that is not among the samples is not found before the swap. Taking the change back is a commit (FR-021).
- **A site that no theme shows** in either state: the built-in pages are what both show, so they do not stop the swap.

## Requirements *(mandatory)*

### Functional Requirements

**When there is a swap**

- **FR-001**: When the newest verified state in the server's repository has another configuration than the one in force, the server MUST by itself make a new instance of that state and give it the visitors once it is ready. No person and no other program MUST be needed. It MUST NOT matter how the commit came there.
- **FR-002**: Commits MUST be verified as feature 39 says before anything of them is used, each under the policy that was in force before it. A refused commit and all after it MUST NOT lead to an instance.
- **FR-003**: An instance MUST be made of the newest verified state, as it is when the making begins, as a whole. No state in between and no part of a change MUST ever be visible, and all content that waited MUST come into force with it.
- **FR-004**: A change of content alone MUST NOT lead to a swap.
- **FR-005**: The configuration, policy, extensions, and rights of an instance MUST NOT change while it exists.

**The new instance**

- **FR-006**: A new instance MUST go through the same steps, checks, and order as a start (feature 18, FR-002), and MUST NOT get a visitor before all are done.
- **FR-007**: Before it gets visitors, a new instance MUST also answer sample pages, as a visitor would get them at that moment: the front page, and one of each kind that the site has, which are an item of each content type, a listing, an archive of each taxonomy, the search page, and the page for an address that does not exist. If the new instance cannot show one of a kind that the old one can show, it MUST be given up, and the report MUST name the address and the reason. A page that neither can show MUST NOT stop the swap. A page counts as shown if the theme made it; the built-in page that stands in for a failed theme does not count.
- **FR-026**: Sample pages MUST be made without plugins, as a fault of a plugin never keeps a page from being shown. They MUST NOT count as visits, and no plugin MUST hear of them.
- **FR-008**: After a successful swap every answer, the fingerprint, and what plugins are told of changed content MUST be the same as after a restart on that commit.
- **FR-009**: Making an instance MUST have a time limit, long enough for a site of 100,000 items. There MUST be at most one new instance at a time.
- **FR-010**: What the old instance needs MUST NOT be changed by making the new one, whether that succeeds or not: its content, its index, its media, and the certificate in use.
- **FR-011**: What did not change between the two states SHOULD be used on instead of being made again, if the result is the same.

**The change of visitors**

- **FR-012**: A swap MUST NOT refuse, cut, or fail any connection or request. Each request MUST be answered by one instance alone.
- **FR-013**: From one moment on, all new requests MUST go to the new instance, also those on connections that were open before. No later request MUST get the old one.
- **FR-014**: The old instance MUST finish the requests that it has, for at most 10 minutes, and then end and give back its memory and disk space. A download that takes longer MUST go on, holding only its file; plugins are then not told that it ended. If more than two old instances would remain, the oldest MUST end earlier in the same way. A next swap MUST NOT have to wait for that.
- **FR-015**: To whoever started the server it MUST stay the same running program through all swaps: it does not end, its log goes on, and the ways to stop it work as before. The health address MUST answer healthy throughout.
- **FR-016**: Data that only one instance may write MUST pass to the new instance only once it is ready, and MUST NOT be written by both. Nothing that plugins must be told once MUST be told by both.
- **FR-017**: The *stopping* event of plugins MUST come in the old instance after its last request, and the *started* event in the new one as at a start.

**What a swap covers**

- **FR-018**: The settings of the server's own machine, its secrets, and the version of the program are not in Git. A change of them MUST NOT lead to a swap; it needs a restart by the operator. A new instance MUST have the server's own settings as they were at the server's start. It MUST read the secrets that its extensions need when it is made, as a start does, so that a newly installed plugin finds the secret that was stored for it. The guide MUST say so.

**When it fails**

- **FR-019**: If a new instance cannot be made or does not become ready, the old one MUST go on serving unchanged, and everything new MUST wait.
- **FR-028**: An extension that is refused in the new instance, but not in the old one, MUST be a failure of the swap, such as a damaged package, wrong settings, or a new version that needs a right that was not granted. Withdrawing a right or a publisher's trust MUST always take effect, though: if an extension is refused because the commit takes away a right it had, or stops trusting its publisher, the swap MUST go ahead without that extension, also without what cannot be loaded without it, and the log MUST have a warning. If that extension is the theme, visitors see the built-in pages, and FR-007 compares no sample pages. The same holds for a start. *(changed on 2026-12-28, approved by the user)*
- **FR-020**: A failure that lies in the commit MUST NOT be tried again until there is another state or the server is restarted. After a failure that can pass, the server MUST try again at most six times, each pause twice as long as the one before, within about an hour, and then with the next new state.
- **FR-021**: A running server MUST NOT go back to an earlier commit by itself once a swap is finished. Going back is a commit that takes the change back, and is applied like any other.
- **FR-022**: If the server ends at any point of a swap, the next start MUST find a whole state, MUST NOT need help, and MUST remove what is left over.

- **FR-027**: If the newest verified commit cannot be served when the server starts, for a reason that lies in the commit, the server MUST serve the commit that it served last, if that is still in the verified history of the branch of the same environment. The newest one MUST then count as a failed swap: it waits, is reported at the start, in the log, and in the metrics, and is not tried again until there is another state or another start. A start MUST judge the newest commit as a swap does, with sample pages and refused extensions, unless it is the one served last. Without such a commit, or if the failure can pass, the start MUST be refused as before.

**Seeing what happens**

- **FR-023**: The log MUST have the beginning, the end, and the failure of each swap: both commits, what sort of configuration changed, the step and the reason of a failure, the time it took, the new fingerprint, and the warnings that a start reports. The same failure MUST be logged once, and again after a day.
- **FR-024**: Metrics MUST show the number, duration, and outcome of swaps, and whether something waits, since when, and why. They and the log MUST NOT hold secrets or text of the site.
- **FR-025**: The guides MUST say what comes into force by itself and what does not, what an operator does for each failure, how to take a change back, how much memory and disk space a swap needs, and what authors of plugins must know about two instances at once.

### Key Entities

- **Instance**: A whole site in service, made from one commit, with a configuration that does not change.
- **Swap**: From the detection of a changed configuration to the end of the old instance, with both commits, its step, and its outcome.
- **Waiting change**: As in feature 39; its reasons now include a failed swap instead of "waits for a restart".

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000 random sequences of commits that change content and configuration, every answer and the fingerprint after each are those of a server started on that commit.
- **SC-002**: In 100 swaps under the load of 50 visitors, over new and kept connections, with and without HTTPS, not one of the requests fails or is cut, and none mixes two states.
- **SC-003**: On a site with 10,000 posts, a change of configuration that does not concern the posts is in force within 10 seconds after the server has seen it on its disk, and one that concerns all of them within 60 seconds.
- **SC-004**: While a new instance is made on a site with 10,000 posts, 95 % of 50 visitors' requests are answered in under 50 milliseconds.
- **SC-005**: For each way a start can fail, a commit that causes it changes no answer of the running server, and the log names the commit, the step, and the reason.
- **SC-011**: A theme that fails at the front page, or at one kind of page, never gets a visitor, for each kind in FR-007.
- **SC-012**: For each way in which a commit can fail, a server that is started again after that failure gives the same answers as before it ended.
- **SC-006**: Of the commits that change configuration without a valid signature or the right to do so, 100 % lead to no instance.
- **SC-007**: A server that is ended at any of 100 points of a swap starts normally afterwards.
- **SC-008**: Ten minutes after the last of 100 swaps, the memory and the disk space of the server are within 10 % of those after the first.
- **SC-009**: A page costs no more than before this feature, within the tolerance of the benchmarks, and an idle server stays within the memory limit of feature 18.
- **SC-010**: Somebody who knows only the guide finds from the log, in under two minutes, why a change of configuration is not in force and what to do.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: a change that does not work, or that nobody was allowed to make, cannot reach visitors, and a configuration never changes under a running site. Then UX: owners change the site without somebody at the machine. Performance is kept by SC-003, SC-004, and SC-009; memory for two instances is needed for a short time only.
- **Platforms**: the server on macOS, Windows, and Linux, with the same behavior on each.
- **Core or extension**: core. Startup and delivery are primitives that no extension may own.
- **Offline behavior**: a swap needs no network, but for the certificate of a new host name and for services that a plugin calls.
- **Extensions, agents, and models**: extensions are loaded only when an instance is made (IX.7), with all checks of signature, version, and rights. They cannot cause, see, or stop a swap. No model.
- **Data stores (IV)**: no new store. The operational store gets a second small note, of the commit served last (FR-027), which cannot be derived from Git. What only one instance may write passes to the new one when it is ready (IV.8), which feature 57 builds on. The index stays derived.
- **Startup (XI.2)**: this feature is what the principle demands: a new instance on the commit, and visitors only when it is ready.
- **Local-first administration (XII)**: whoever signs and pushes the commit confirms the change. The server offers no remote way to change its configuration.
- **Quality targets affected**: availability, startup, request latency, memory, determinism, and platform support.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| A changed setting, an activated plugin, or another theme is in force at once | It is in force seconds after the push, for all of the site at the same moment |
| While a plugin is updated, visitors get "Briefly unavailable for scheduled maintenance" | The old state is served until the new one is ready |
| A plugin with a fatal error can take the site down; recovery mode is sent by mail | A plugin that cannot be started, or a theme that cannot show its pages, never reaches visitors; the old state stays |
| Some settings are changed in the database and others in files, each for itself | All changes of a commit come into force together or not at all |

## Assumptions

- Applying changes of configuration by itself has no switch: an operator who wants to choose the moment chooses when to pull, and does not set up notices.
- Ten minutes for requests in progress is longer than the 30 seconds of a stop, because nobody waits for the old instance to end.
- A change is seen at a look, once a minute, or at once after a notice, as in feature 39. The times in SC-003 begin there.
- Trying sample pages finds a theme that is broken as a whole or for a kind of page, not each possible fault. The server does not watch the new instance afterwards to go back by itself.
- An operator who changes settings, secrets, or the program restarts the server, with the short interruption that a restart has.
- The machine has memory and disk space for a second instance for a short time.
- The passing over of the operational store itself comes with that store (feature 57); this feature provides the moment and the rule.
- Swapping several servers of one site at the same moment is feature 65. Trying a change before it is pushed is `whisper validate` today, and previews are feature 48.
- TD-37 (a changed limit rebuilds the index) and TD-63 (a changed menu or widget needs a restart) are paid with this feature.
