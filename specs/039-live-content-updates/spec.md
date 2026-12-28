# Feature Specification: Live Content Updates

**Feature Branch**: `039-live-content-updates`

**Created**: 2026-12-27

**Status**: Approved

**Input**: User description: "Feature 39. Live content updates — Keep a running server's content in step with its repository. The server pulls on a schedule or when notified, verifies each new commit's signers (08), and re-ingests a commit that changes only content into the running index incrementally, without a restart."

**Terms**: *Visible* and *moment* are those of feature 11; *listing*, *archive*, and *address* are those of feature 14; an *environment* is that of feature 04; a commit is *verified* or *refused* as in feature 08; the *served commit* and the *fingerprint* are those of feature 18; *phase*, *event*, and *plugin* are those of features 22 and 26. The *remote* is the repository that a server gets its site from. To *look* is to compare the server's own copy of the repository with the served commit; it needs no network. To *fetch* is to get from the remote what is new there. To *take up* a commit is to serve the site as it is in that commit, without a restart. *Content* is what is in the folders `content/` and `media/`. *Configuration* is everything else that decides how a site is served: `site.toml`, the policy, the extensions, and their settings. A *notice* is a message over the web by which the host of the remote tells the server that somebody pushed, often called a webhook.

## Clarifications

### Session 2026-12-27

- Q: How does a server learn that there is something new? → A: It never asks the remote by itself. It looks at its own copy of the repository once a minute, in case somebody pulled on the machine. If the operator sets it up, the host of the remote can also send a notice, secured as is needed; the server then fetches.
- Q: Do plugins also hear of what changed while the server was stopped? → A: Yes. A start tells them what changed since they were last told.
- Q: What happens to a change that a running server cannot apply? → A: Changes are applied uniformly, never in part. A change of configuration makes the server restart by itself; that is feature 40. Until then all that is new waits for a restart by the operator.

### Changes after the first review, 2026-12-27

- Q: Does a start still pull? → A: No. It asks the remote whether there is something new and notes it, and serves what is on the machine.
- Q: What needs a restart? → A: Only a change of configuration. A change of content never does.
- Q: How fast is a change visible? → A: Within 5 seconds after the server has seen it on its disk, however it came there.
- Q: How often does the server try again after a failed fetch? → A: At most six times within an hour, each pause twice as long as the one before.

### Approved with the plan, 2026-12-27

- What a plugin can do at a start, at a stop, and when content changed is the same, and includes reading published content (FR-027).
- Tidying the index may depend on the size of the site, as nobody waits for it (FR-016).
- A refused commit is taken off the server's own branch within a minute, not only at a start (FR-009).
- "Changed" means what visitors see (FR-024), and changes in short order may be told as one (FR-029).
- Bounds for the secret, a notice, and a fetch (FR-004, FR-006, FR-008).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - New content appears without a restart (Priority: P1)

An author corrects a post and pushes it. The Git host tells the server, or somebody runs `whisper pull` or `git pull` on its machine. Visitors read the corrected post, and nobody restarted anything.

**Why this priority**: This is the feature. Today each change of a word needs somebody who restarts the server.

**Independent Test**: Start a server, bring commits to its repository that add, change, move, and remove posts, pages, terms, patterns, and media, and compare every answer with that of a server started on the same commit.

**Acceptance Scenarios**:

1. **Given** a running server, **When** a verified commit that changes only content is brought to its repository on the machine, **Then** it is taken up within a minute and a few seconds, without a restart.
2. **Given** a commit taken up, **When** any address is asked for, **Then** the answer is the one that a server started on that commit gives: pages, listings, archives, menus, widgets, search, feeds, the sitemap, media, and what themes and plugins read.
3. **Given** a post whose address changed in the commit, **When** the former address is asked for, **Then** the visitor is led to the new one.
4. **Given** a post that was removed or made a draft again, **When** it is asked for after the commit is taken up, **Then** it is not found, and nothing on the site shows it.
5. **Given** a page that others are below, **When** it becomes a draft, **Then** those below it disappear with it.
6. **Given** nothing new in the repository, **When** the server looks, **Then** nothing is written, nothing is made again, and nobody is contacted.

---

### User Story 2 - Visitors notice nothing but the new content (Priority: P1)

Fifty visitors read the site while an author publishes ten posts in an hour. None gets an error, a slow page, or a page that is half old and half new.

**Why this priority**: Taking up changes must not cost what serving well has gained.

**Independent Test**: Ask for pages, feeds, and media without a pause while many commits are taken up, and compare each answer with those of the commit before and the commit after.

**Acceptance Scenarios**:

1. **Given** a request that began before a commit is taken up, **When** it is answered, **Then** everything in the answer is from the commit before.
2. **Given** a download that is under way, **When** the file is changed by a commit, **Then** the download ends with the file it began with.
3. **Given** a commit that changes one post, **When** it is taken up, **Then** the prepared HTML of posts that it does not affect is used on.
4. **Given** a server that ends in the middle of taking up a commit, as in a power failure, **When** it starts again, **Then** it serves a whole commit, as after any other end.

---

### User Story 3 - Nothing unverified and nothing broken is ever taken up (Priority: P1)

Somebody who is not allowed to change the site pushes a commit, or an author pushes a post with a mistake in its front matter. Visitors see neither. The operator learns why.

**Why this priority**: A server that takes up changes by itself needs the check at least as much as one that a person restarts.

**Independent Test**: Bring commits that are unsigned, signed by somebody without the right, invalid in each way that `whisper validate` reports, and that rewrite the branch's history; see that the served commit stays and what is reported.

**Acceptance Scenarios**:

1. **Given** a commit that the policy refuses, **When** the server looks, **Then** it stays at the last commit before it and reports the commit, the signer if known, and the reason.
2. **Given** a verified commit whose content is invalid, **When** the server looks, **Then** it goes on with what it serves and reports each problem with its file, line, and fix.
3. **Given** several new commits of which the last is invalid, **When** the server looks, **Then** it takes up none of them: a state in between is not what anybody wanted to publish.
4. **Given** a refused or invalid commit, **When** the repaired state arrives, **Then** the server takes it up without a restart.
5. **Given** a branch whose history was rewritten, **When** the server looks, **Then** it is refused, as `whisper pull` does.
6. **Given** an unsigned commit that a plain `git pull` brought to the server's repository, **When** the server looks, **Then** it is refused like any other.
7. **Given** the same problem at each look, **When** an hour passes, **Then** the log has it once, not sixty times.

---

### User Story 4 - A change of configuration waits, and says so (Priority: P1)

An owner changes the title of the site or installs a plugin. That cannot be applied to a running server. The server goes on as it is, applies nothing of what is new, and says that it must be restarted. (Changed by feature 40: it makes a second instance on the commit and serves that.)

**Why this priority**: Configuration and content arrive through the same branch, so this happens at every site. Silence would look like a fault, and half of a change could show a site that nobody intended.

**Independent Test**: Bring a commit that changes each sort of configuration, with content before it, in it, and after it.

**Acceptance Scenarios**:

1. **Given** a commit that changes configuration, **When** the server looks, **Then** it takes up nothing, and reports that a restart is needed, for which commit, and what sort of configuration changed.
2. **Given** commits that change content, before and after one that changes configuration, **When** they arrive, **Then** all of them wait together, and the report says so.
3. **Given** a waiting change of configuration, **When** a later commit takes it back, **Then** the server takes up the newest state by itself.
4. **Given** a waiting change, **When** the server is restarted, **Then** it serves the newest verified commit of its own repository.
5. **Given** new commits that change only content, **When** the server looks, **Then** no restart is needed or asked for.

---

### User Story 5 - A push is enough (Priority: P2)

An operator sets up a webhook at the Git host once. From then on a push is all an author does, and the change is there within seconds.

**Why this priority**: Without it somebody has to pull on the server's machine. It is optional, because it opens an address to strangers.

**Independent Test**: Push, send a notice, and measure how long it takes; then send notices that are wrong, too many, too large, repeated, or forged.

**Acceptance Scenarios**:

1. **Given** a server that was not set up for notices, **When** one arrives, **Then** it is answered like any address that does not exist, and nothing happens.
2. **Given** a server that was set up, **When** a notice with the right proof arrives, **Then** the server fetches at once, and a change of one post is visible within seconds.
3. **Given** a notice, **When** it says anything about what is new, **Then** the server does not believe it: it fetches from its own remote and verifies as always.
4. **Given** a sender without the right proof, **When** it sends a notice, **Then** nothing is fetched, and the answer tells nothing about the site.
5. **Given** a hundred notices at once, **When** they arrive, **Then** the server fetches at most once more after the fetch that is under way.
6. **Given** no notice, **When** time passes, **Then** a running server never contacts the remote.

---

### User Story 6 - Plugins learn what was published (Priority: P2)

A plugin tells a search engine about each new post, empties a cache in front of the site, or announces a post in a chat. It is told what was published, changed, or taken away once visitors can see it.

**Why this priority**: These are among the most used plugins of WordPress. Feature 22 left the events about changed content to this feature, and feature 38 leaves reports to search engines to plugins.

**Independent Test**: With a plugin that writes down what it is told, publish, change, move, hide, and remove items, let the moment of a scheduled one come, and compare.

**Acceptance Scenarios**:

1. **Given** a plugin that asked for it and is granted it, **When** a change is in force, **Then** it is told of each item that visitors can see now and could not before, each visible one that changed, and each that they cannot see any more, with its address, and the former one if it changed.
2. **Given** a scheduled post, **When** its moment comes, **Then** the plugin is told as for any other new post.
3. **Given** drafts and posts whose moment has not come, **When** they are added, changed, or removed, **Then** no plugin learns of it.
4. **Given** a plugin that is told, **When** it asks for the address, **Then** visitors get the new state there already.
5. **Given** a plugin that is slow or fails, **When** it is told, **Then** neither visitors nor the taking up of further commits wait for it.
6. **Given** content that comes into force with a restart, **When** the server has started, **Then** the plugin is told what changed since it was last told.
7. **Given** the very first start of a server, **When** it has started, **Then** no plugin is told of all that is there as if it were new.
8. **Given** a plugin, **When** it wants to change content because of what it is told, **Then** it cannot, as before.

---

### User Story 7 - The remote is away when it is needed (Priority: P3)

A notice arrives, but the Git host has a fault and the server cannot fetch. The site is served as ever. The server tries a few times more and then leaves it at that.

**Why this priority**: A notice is sent once. Without a second try a short fault would lose a change until the next push.

**Independent Test**: After a notice, take the remote away, refuse the credentials, let it answer without end, and bring it back.

**Acceptance Scenarios**:

1. **Given** a notice and a remote that cannot be reached, **When** the server fetches, **Then** the site is served unchanged, and the server tries again with growing pauses.
2. **Given** a remote that stays away, **When** six further tries have failed within about an hour, **Then** the server stops trying, reports it, and waits for the next notice.
3. **Given** a remote that sends nothing or without end, **When** the server fetches, **Then** it gives up after a fixed time, and nothing on the site waits for it.
4. **Given** a remote that refuses the credentials, **When** they are replaced in the secrets store, **Then** the next fetch uses the new ones.
5. **Given** a server that is told to stop while it fetches, **When** it stops, **Then** it does not wait for the remote.
6. **Given** a remote with commits that the server does not have, **When** the server starts, **Then** it serves what it has, fetches nothing, and notes that there is something new and how to get it.
7. **Given** a remote that is away, **When** the server starts, **Then** the start takes no longer, and a warning says that the remote could not be asked.

---

### User Story 8 - An operator sees where a server stands (Priority: P3)

An operator wonders why a post is not there yet. The log and the metrics say which commit is served since when, and what it waits for.

**Why this priority**: Something that works by itself is trusted only if it can be looked at.

**Independent Test**: For each way a commit can fail to appear, find the reason from the log alone and from the metrics alone.

**Acceptance Scenarios**:

1. **Given** a commit that was taken up, **When** the operator reads the log, **Then** it names the commit, how much changed, how long it took, and the new fingerprint.
2. **Given** new commits that are not served, **When** the operator reads the metrics, **Then** they show that something waits, since when, and why: refused, invalid, waiting for a restart, or remote not reached after a notice.
3. **Given** a server for which something waits, **When** its health is asked for, **Then** it is healthy: it serves the site.

### Edge Cases

- **Several commits at once**: the server goes to the newest one. The states in between are never shown.
- **A refused commit among several**: it and all after it do not count as new, as with `whisper pull` and at a start. The verified ones before it do.
- **A commit that changes files that are neither content nor configuration**, such as a README: it is taken up, and nothing is made again.
- **A commit that changes content and configuration together** is a change of configuration as a whole. Half a commit is never served.
- **An author's name and other data of authors** are in the policy, so a change of them needs a restart. The guide says so. (changed by feature 40: it makes a new instance)
- **A medium that content uses is removed**: checked as when the site is validated, against the whole new state, not only against the changed files.
- **A changed post with an address that an unchanged one has**: the problem is found although only one of them changed.
- **A pattern or a term that a thousand posts use** changes: all of them are made anew.
- **A very large commit**, such as an import of 10,000 posts: visitors are served as before until all of it is ready. If starting from the beginning is faster than changing what is there, the server may do so; the result is the same.
- **A scheduled post becomes visible while a commit is taken up**: each answer is right for its own moment.
- **`git pull` or `whisper pull` still at work** when the server looks: the server finds the state before or the one after, never one in between.
- **A site without a remote**: commits that are made on the machine or pushed to it are taken up all the same. Notices have nothing to fetch and are refused when the server starts, as a mistake in its settings.
- **Files changed by hand in the working copy of a server**: reported as by `whisper pull`, and nothing is overwritten.
- **Other environments' branches** move on too, as with `whisper pull`; a problem in one of them does not hold back the served one.
- **An environment whose branch disappears** from the remote: the server goes on with what it has and reports it.
- **The disk is full** while a commit is taken up: the server goes on with the commit before, reports it, and tries again later.
- **Taking up a commit takes longer than a minute**: there are never two at once.
- **`--development`**: a server that shows its author's own machine takes up commits by the same rules. Showing files that are not committed is feature 48.

## Requirements *(mandatory)*

### Functional Requirements

**Learning of something new**

- **FR-001**: A running server MUST look at its own copy of the repository once a minute and see what any command brought there: `whisper pull`, `git pull`, or another. A look MUST NOT contact anybody.
- **FR-002**: A running server MUST NOT contact the remote by itself. It MUST fetch only after a notice.
- **FR-003**: It MUST be possible to set a server up for notices from the host of its remote. This MUST be off until the operator turns it on, in settings that are local to the server. GitHub, GitLab, and Forgejo MUST be able to send notices without a program in between.
- **FR-004**: A notice MUST prove that its sender knows a secret that the operator chose for this purpose and keeps in the secrets store. The server MUST refuse to be set up without one or with one that is easily guessed: it has at least 32 characters, 10 of them different. How long checking takes MUST NOT help to guess it. The guide MUST tell operators to let notices come over an encrypted connection only, and a server that itself has a certificate MUST accept them only so.
- **FR-005**: A notice MUST only make the server fetch from its own remote. What it says about addresses, branches, or commits MUST NOT decide what is fetched or served, and a repeated one MUST do no harm.
- **FR-006**: The answer to a notice MUST NOT say anything about the site, its commit, or whether anything was new. Notices MUST be bounded in size, to 25 MB, and in number like other requests. Those that are refused MUST be reported without letting strangers fill the log.
- **FR-007**: Only one fetch MUST run at a time, and notices during it MUST lead to at most one more. Notices MUST NOT make a server fetch more often than once in five seconds.
- **FR-008**: A fetch MUST have a time limit of 10 minutes. After a failure the server MUST try again at most six times, each pause twice as long as the one before, within about an hour, and then wait for the next notice. A notice during a pause MAY bring the next try forward, but not to less than a minute after a failure.
- **FR-034**: When a server starts, it MUST ask its remote once whether it has commits that the server's repository does not have, and MUST note the answer in the log and the metrics, with the command that gets them. It MUST NOT fetch them, and the start MUST NOT wait for the answer. A remote that cannot be asked MUST be a warning. Only a server that has no repository yet MUST get it from the remote, as before.
- **FR-035**: After a fetch that brought something, the server MUST look at once.

**What may be taken up**

- **FR-009**: Every new commit MUST be verified as `whisper pull` verifies it (feature 08) before anything of it is used, however it came to the repository. A refused commit and all after it MUST NOT be used, and the branch in the server's repository MUST go back to the last verified commit, as at a start.
- **FR-010**: The server MUST take up the newest verified state as a whole, or nothing. It MUST NOT take up a state in between because the newest one cannot be applied.
- **FR-011**: If the configuration of that state differs from that of the server's start, the server MUST take up nothing and MUST report that a restart is needed. A change of content alone MUST NOT need one. (changed by feature 40: the server serves it from a second instance by itself, and reports a failure of that; a restart is needed only for settings of the machine, secrets, and a new version)
- **FR-012**: If the content of that state is invalid by the rules of `whisper validate`, including those between files that did not change, the server MUST take up nothing and MUST report the problems as that command does. The server MUST never go back to an earlier commit by itself.
- **FR-013**: The configuration, the policy, the extensions, and what they are granted MUST NOT change while the server runs.

**The same as after a start**

- **FR-014**: After a commit is taken up, every answer, at every moment, MUST be the same as that of a server started on that commit, and the fingerprint MUST be the same.
- **FR-015**: The content index after a change MUST be equal to one that is built from the beginning. This MUST hold for the visibility of pages below a changed page, for the terms above and below a changed term, for all addresses and the redirects from former ones, for search, and for whatever else is stored.
- **FR-016**: The work for a commit MUST depend on what it changes and on what depends on that, not on the size of the site or the length of its history, but for checks that take less than a second on a site of 10,000 items, and for tidying the index afterwards, for which visitors do not wait.
- **FR-017**: What is prepared and kept, such as the HTML of posts and menus, MUST be used on if the commit cannot have changed it, and MUST NOT be used if it can.
- **FR-018**: The sitemap MUST be written anew for a change as feature 38 says (its FR-030).
- **FR-019**: Caches of browsers and proxies MUST learn of the change: an answer that changed MUST NOT be confirmed as unchanged.

**Visitors meanwhile**

- **FR-020**: Each request MUST be answered from one commit, the one that was served when it began.
- **FR-021**: Taking up a commit MUST NOT refuse, end, or hold up any request.
- **FR-022**: If a server ends at any point, the next start MUST find a whole state and MUST NOT need help.
- **FR-023**: Memory and disk space MUST NOT grow with the number of commits that a server has taken up, but for the repository's history itself.

**Plugins**

- **FR-024**: A plugin MUST be able to subscribe to an event about changed content. It needs a capability of its own, which the administrator grants. The event MUST name each item that was published, changed, or taken away for visitors, with its kind, its address, and its former address if it changed. An item is changed if visitors see something else at it, also if a link in it begins to lead somewhere.
- **FR-025**: The event MUST come after visitors can see the change, and also when the moment of a scheduled item comes, within a minute. Many changes at once MAY be told in several parts.
- **FR-026**: The event MUST NOT say anything about items that visitors can see neither before nor after, and MUST NOT let a plugin conclude that there are any.
- **FR-027**: Within the event a plugin MUST be able to do what it can do in the events of a server's start and stop, which this feature extends: read published content and call services, if granted. It MUST NOT be able to change content. It has the ordinary limits, and MUST NOT delay visitors or later commits.
- **FR-028**: A server MUST remember, on its own machine, up to which state its plugins were told. When it starts, it MUST tell them what changed since then, also what changed because of the configuration, such as addresses. Without that note, as at the very first start, it MUST tell nothing and begin from there.
- **FR-029**: Each change MUST be told once to each plugin, and MUST NOT be lost if a server ends in between; in that case it MAY be told again. Several commits in short order MAY be told as one, without what appeared and disappeared in between. A plugin that fails is not told again. The guide MUST say so, and that each server of a site tells for itself.

**Seeing what happens**

- **FR-030**: The log MUST have each commit taken up, with the number of changed items, the time it took, and the fingerprint; each commit refused or invalid; each wait for a restart; and each fetch that failed. The same problem MUST be logged once, and again after a day.
- **FR-031**: Metrics MUST show whether something waits, since when, and why, and the number, duration, and outcome of notices, fetches, and updates. They and the log MUST NOT hold secrets, a sender's address, or text of the site.
- **FR-032**: The health address MUST NOT depend on the remote or on whether something waits.
- **FR-033**: The guides MUST explain the settings, setting up notices, what needs a restart, what an operator does for each report, and the event for authors of plugins in both languages, with a whole example plugin.

### Key Entities

- **Look**: One comparison of the server's copy of the repository with the served commit.
- **Fetch**: One contact with the remote after a notice, with its moment and outcome.
- **Served state**: The commit that answers come from, with everything prepared from it. A request keeps the one it began with.
- **Waiting change**: A verified state that the server cannot take up, with the reason: configuration, or invalid content.
- **Notice**: A message that only says "fetch now", with a proof that its sender may send it.
- **Note of what was told**: Up to which state plugins were told of changes, kept on the server's machine.
- **Published change**: An item that appeared, changed, or disappeared for visitors, as plugins are told.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 10,000 random sequences of commits, the index and the fingerprint after each one are the same as those of a server started on that commit, and in 1,000 of them every answer is.
- **SC-002**: On a site with 10,000 posts, a change of one post or page is visible within 5 seconds after the server has seen it on its disk. How it came there does not matter.
- **SC-003**: While a commit is taken up each second on a site with 10,000 posts, 95 % of 50 visitors' requests are answered in under 50 milliseconds, and none fails.
- **SC-004**: In 100,000 requests during updates, no answer mixes two commits.
- **SC-005**: 100 % of the commits that are unsigned, wrongly signed, not allowed, invalid, or that change configuration are not taken up, in each of their kinds, and each is named in the log with its reason.
- **SC-006**: A server that is ended at any of 100 points of taking up a commit starts normally afterwards and serves a whole commit.
- **SC-007**: After 1,000 commits taken up, the memory of the server is within 10 % of that after 10.
- **SC-008**: An idle server with nothing new uses less than 0.5 % of a processor, stays within the memory limit of feature 18, and does not contact its remote once in a day without a notice.
- **SC-009**: A page costs no more than before this feature, within the tolerance of the benchmarks.
- **SC-010**: In 1,000 random sequences of commits and moments, with restarts among them, a plugin is told of exactly the changes that a visitor who compares the whole site could find, and nothing it is told differs when hidden items are added.
- **SC-011**: Of 10,000 notices that are forged, changed on the way, without proof, or too large, none leads to a fetch, and all get an answer that says nothing about the site.
- **SC-012**: For each reason that a commit does not appear, somebody who knows only the guide names the reason and what to do from the log in under two minutes.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: publishing needs no restart, and with a webhook nothing but a push. Safety comes first: nothing unverified or invalid is served, a notice can only make the server fetch from its own remote, and hidden content is never revealed to plugins. Performance has targets of its own (SC-002, SC-003, SC-009).
- **Platforms**: the server on macOS, Windows, and Linux.
- **Core or extension**: core. Serving a verified commit is a primitive that no extension may own. What is done about a change, such as reports to search engines, is left to plugins.
- **Offline behavior**: looking needs no network. A server whose remote is away serves the site as it is.
- **Extensions, agents, and models**: plugins hear of changes through a typed event, with a capability, in the sandbox and within budgets (IX). They write nothing (V). No model.
- **Data stores (IV)**: the content index stays derived: changing it gives the same as building it. The note of what plugins were told is not in Git; the plan classifies it. If it is lost, only announcements are missed.
- **Git and startup (X.7, XI.2)**: every new commit is verified before it is served. A running server applies content only, never configuration.
- **External calls (XIII.3)**: the remote is contacted repeatedly from now on, though only after notices, so with a limit of time, growing pauses, and an end after repeated failures.
- **Local-first administration (XII)**: a notice carries no change and no command but "fetch", so it is no remote administration.
- **Quality targets affected**: request latency, idle footprint, determinism, index equivalence, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| A saved post is there at once | A pushed post is there seconds later with a webhook, or within a minute of a pull on the server's machine |
| A mistake in a post is live | Content is checked before visitors see it |
| `save_post`, `publish_post`, `transition_post_status`, `trashed_post` | One event with what was published, changed, or taken away (User Story 6). It comes after the change; a plugin cannot stop or change it. |
| `future_to_publish`, by a visit to the site after the moment | The same event, within a minute of the moment, also without visitors |
| Purging caches after a change | WhisperCMS renews its own; plugins can empty others |
| Settings take effect at once | With a restart, by itself from feature 40 on. Content needs none. |

## Assumptions

- Feature 40 makes a server restart by itself, without a pause for visitors, when a change of configuration arrives. This feature only recognises and reports it.
- Feature 18 pulls at each start (its FR-002 and FR-003). This feature changes that: a start only asks. Its spec and the guides are changed with it. An operator who wants the newest state at a start runs `whisper pull` before.
- The pauses after a failed fetch are 1, 2, 4, 8, 16, and 32 minutes, together about an hour.
- One minute between looks is fixed. A look costs next to nothing, so there is no setting for it.
- The settings of this feature are local to the server and not in Git, as the remote is.
- A notice can be lost on its way. The next one or a pull on the machine brings the change, and a start notes that there is one.
- What an extension keeps in its memory is not kept today between calls, so extensions have nothing that a commit could make wrong.
- Several servers of one site each follow the remote for themselves. Taking up a commit at the same moment everywhere is feature 65.
- Pushing from a server, such as proposals for review, is feature 59.
- Events that come from time alone are feature 66; the moment of a scheduled post is a change of content.
- The tests of CI and the open warning about an unmaintained library that the user wants handled with this feature change nothing that users see. They belong to the plan, not to this specification.
