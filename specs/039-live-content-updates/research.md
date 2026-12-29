# Research: Live Content Updates

Measured on 2026-12-27 on the developer's Mac (Apple silicon, release build), with a generated site of 10,000 posts of about 1.5 KB that link to each other; the longer posts of R1 have 10 KB. CI is slower, and the timing tests decide there.

| What | Time |
| ---- | ---- |
| Whole `whisper validate`, with starting the program and reading each file | 0.74 s |
| Whole `whisper rebuild-index` | 2.3 s |
| Changing 4 records of the index and committing, on the disk | 14 to 20 ms, worst 25 ms |
| Opening the index again, with every checksum | 1 to 14 ms |
| Reading a record: one segment, 39 segments, 100 deleted records | 2.2 µs, 2.2 µs, 2.3 µs |
| A page of a listing: one segment, 39 segments, any deleted record | 0.23 ms, 0.23 ms, 0.36 ms |
| Merging 38 small segments; merging all into one | 15 to 18 ms; 104 to 120 ms |

## R1. How a change gets into the index

**Decision** (changed on 2026-12-27, approved by the user): `application::index::update` checks the changed files and what depends on them, and then writes only the records that differ.

1. The content check of the new commit, which gets what is *known* of the former one:
   - Files that differ between the two commits are read and checked. So are those that asked for an item, a pattern, or a medium that is gone (R2). Term files, which are few, are always read.
   - Every other item comes from the index as it was read then. Its file has the same bytes, and the configuration is the same, so the check of that file alone would find what it found: nothing.
   - The rules between items, such as addresses, parents, and terms, look at all items, by the same code as at a start.
   - If a problem names a file that was not read, that file is read too, and the rules are applied again, until every file with a problem was read. So the report is that of a whole check, with each line and column.
   - A problem ends the update: nothing was written.
2. Everything that needs no HTML is computed for the whole site, as a rebuild does: visibility, terms, addresses, redirects.
3. Each record has a *state* in the index: its key, a digest of what it was made from, and a digest of what is stored. States are entries of a list, so all of them are read in one pass. Records whose state differs are written; those that are gone are deleted.
4. HTML and words are made again for an item if its file changed, or if something changed that its text *asked for* (R2).
5. One commit makes all of it visible to new readers, or none.

**Measured**, 10,000 posts of 10 KB with about 65 links each, from Git:

| What | Mac | Linux, 4 processors, on the same computer |
| ---- | --- | ----- |
| Whole check, the former decision | 3.3 s | 3.4 s |
| Of that, reading the files | 0.58 s | 0.51 s |
| Comparing two commits | under 0.2 ms | under 0.1 ms |
| All items from the index | 0.05 s | 0.04 s |
| All rules between items, with reading front matter, which an update does not do | 0.06 s | 0.06 s |
| Reading 40,000 record states (R3) | 0.04 s | not measured |

So what follows the size of the site is about 0.15 s for each commit. These are parts, measured one by one; the timing test of the real update decides.

**Rationale**: A whole check takes more than the second that FR-016 allows, and could not follow a commit each second (SC-003). Nearly all of it is reading files that did not change. The check still sees faults between files that did not change (FR-012), such as an address that is taken twice, as those rules look at every item and have one form only. What could be missed is a dependency; the 10,000 random histories of SC-001 compare each step with a rebuild, and each refusal with a whole check. HTML, words, and writing are most of the 2.3 s, and they are what follows the change. A rebuild and an update share every function that makes a record, so they cannot drift apart.

**Alternatives**:
- *Rebuild everything for each commit*: 2.3 s of work each time. It would meet SC-002 here, but not SC-003, and not FR-016.
- *Check all content for each commit*, the first decision: simplest, and too slow, as measured. The 0.7 s expected of it were for short posts.
- *Keep the parsed site in memory*: an idle server would exceed the memory limit of feature 18.

If more than half of the items must be made again, such as after an import, `update` rebuilds instead. The result is the same.

## R2. What an item depends on

**Decision**: While the HTML of an item is made, everything that it asks of the site is written down: links to items, patterns, and media, also those that were not found. These go into the index as tags of the item's content record. An update looks up who asked for the things that changed, and makes those again. A changed name of a term leads through the terms to its items.

**Rationale**: `Known` is the only way by which making HTML learns of the site, so nothing can be missed, also not when a kind of link is added later. The lookup is one the engine is made for. A pattern that asks for something is asked for by the item, so patterns within patterns need no rule.

**Alternatives**: computing the dependencies from the text a second time (two rules that can differ); making everything again (R1).

The number of mistakes in components is kept for each item, so the sum in the build record follows from the difference.

## R3. The digest of the index

**Decision**: The digest is that of all record states in the order of their keys, followed by the former page bases. It no longer depends on the order of writing.

**Rationale**: FR-014 asks for the same fingerprint after an update as after a start. Today's digest chains the records in the order in which they are put, so one change in the middle needs all that follow. Tried with 40,000 records with a state of three digests each: they are read in 0.04 s, add 0.18 s to writing the index, and 7.4 MB to its files. Records other than items need one digest, so it will be less.

**Alternatives**: a sum of digests that each change adds to and takes from (a mistake would stay forever, and collisions are easier to make); a tree of digests (faster than needed). The index schema becomes **17**, and a server rebuilds an older index at its next start, as always.

## R4. Redirects from former addresses

**Decision**: The index also keeps the *former addresses* as they are found, before they are reduced to redirects: for each item, term, and listing, each address it left, with the commit and its place in the line. An update walks only the commits between the served one and the new one, adds to these, and derives the redirects from them. If the served commit is not on the new one's own line, the whole line is walked, as a rebuild does.

**Rationale**: This pays TD-29. The reduced redirects are not enough: an item that is taken away loses its redirect, and gets it back if it returns. The state before the first new commit needs only the list of files of the served commit, which one tree read gives.

**Alternatives**: walking all of the history each time (grows with its length, against FR-016); keeping the walk in memory (lost at each start, and memory that grows).

## R5. Tidying the index

**Decision**: A change is visible as soon as it is committed. When nothing new came for 10 seconds, or after 20 changes, the same thread merges the index into one segment and removes old files, and the server goes over to it as to a new state of the same commit.

**Rationale**: Deleted records make a page of a listing 0.13 ms slower until then, and 39 segments make nothing slower. Merging copies the whole index, so doing it for each commit would be work that follows the size of the site. Nobody waits for it, and 20 bounds the disk (FR-023).

**Alternatives**: the engine's own merging (at moments we do not choose, and it left several segments); never merging (the disk grows).

This is a named exception to FR-016 (Spec Changes 2).

*Changed on 2026-12-28*: new commits wait while the index is tidied, and that takes longer the larger the site is. So the pause before it is at least four times as long as the last tidying took. For one of up to 2.5 seconds, it stays at 10 seconds; 20 changes still lead to it at once.

## R6. The sitemap gets an index of its own

**Decision**: The files of the sitemap move from the content index to a second index in `index/sitemap/`, with the same layout, port, and suite. A writing that is under way when content changes is given up between two groups of entries, and starts again for the new content.

**Rationale**: Only one writer can be open in an index. A filter that takes minutes (TD-68) would hold up new content, against the 5 seconds of SC-002. The code by which a rebuild carries the sitemap over goes away. Feature 38 named this as its way out (its R1). Both are one derived store with one owner.

**Alternatives**: stopping the filter in the middle of its work (a writer still takes time to close, and killed writers leave files); asking all filters before opening the writer (memory grows with the site).

## R7. One state for each request

**Decision**: `ServedSite` stays unchangeable. `application::live::Live<L>` holds an `Arc` of the present one in a `Shared` (AD-159). `adapter-http` takes it once, when a request begins, and uses that one for finding, answering, media, plugins, and the sitemap. Taking up a commit is one exchange of a pointer. The old state goes when its last request ends.

**Rationale**: FR-020 and FR-021 follow from how it is built: no request waits, and none can see two states. The commit that the event bus tells plugins is taken from the same state.

**Alternatives**: `arc-swap` (a new dependency to save a lock that is held for some nanoseconds); changing the index under its readers (a request would see two commits); a second server process (feature 40, for configuration).

What stays in use (FR-017): the open repository, the files of `cache/media` that are named by their content, templates, extensions with their quarantine and services, and the prepared HTML of the items that were neither changed nor asked for something that changed. The new state gets a store of its own, so that a request that still runs cannot put old HTML into it. Menus, widgets, and numbers of listings are made again by the first request, as nearly every change can affect them.

HTTP caches (FR-019): entity tags are made from the bytes of the answer, so a changed answer has another one. A test holds this for each sort of answer.

## R8. What counts as configuration

**Decision**: `site.toml` and the folders `policy/`, `extensions/`, and `settings/`. The server compares the ids that Git gives them in the commit of its start and in the new commit. If one differs, nothing is taken up, and the log names which. Files that are neither these nor in `content/` or `media/` are ignored.

**Rationale**: It is exact and costs four lookups. A change of only a comment asks for a restart too, which does no harm.

**Alternatives**: comparing what the files mean (every loader would run on each commit, to save a restart after a comment).

## R9. Looking, and what is verified

**Decision**: One thread, the *follower*, does everything that changes the served state, one thing after the other: it looks each minute, after a fetch, and once more when a change could not be written. A look reads the heads of the environments' branches. If none moved since the last look, that is all. Otherwise it runs `verify_environments`, the check of every start, on the new commits only.

A commit that somebody brought by hand and that is refused is handled as at a start: the branch goes back to the last verified commit, and the log says which commit was refused and why. If that commit is before the served one, as after a rewritten history, the server keeps what it serves and reports it (FR-012).

**Rationale**: No second rule about what may be served (X.7). A look without news is one file read.

**Alternatives**: watching the folder for changes (differs on each platform and misses events, to gain less than a minute); leaving a refused branch where it is (the next start would move it anyway, and until then `whisper pull` and the server would disagree).

## R10. Fetching

**Decision**: A second thread, the *fetcher*, waits for notices. `pull` is divided into `fetch`, which uses the network and only moves the remote-tracking references, and `adopt`, which verifies and moves the branches. The fetcher does the first and then wakes the follower for the second. `whisper pull` does both, as before.

- One fetch at a time; what comes meanwhile leads to one more; at least 5 s between two (FR-007).
- Limit: 10 minutes for a fetch. The interrupt flag of `gix` ends it, which today is never set. A server that sends nothing is given up after 30 s; this limit exists already in the library but has no test, and gets one.
- After a failure: 6 more tries after 1, 2, 4, 8, 16, and 32 minutes, then nothing until the next notice (FR-008). This is the breaker that XIII.3 asks for. A notice during a pause brings the next try forward, but never to less than a minute after the last failure. After a success it starts from the beginning.
- The rules are a pure function `follow::next(state, event, now)`, tested without waiting.

**Tried** over HTTP with the library as it is used here, the flag set after 3 s: a remote that sends its pack slowly or without end is left 14 to 20 ms later. One that sends nothing, before or in its answer, is left 30 s after it stopped, by the library's own limit; the flag does nothing there. Not covered by either: a remote that sends the list of its branches a few bytes at a time.

**Rationale**: Content that somebody pulls by hand is taken up while a fetch takes minutes. A server that ends during a fetch leaves only objects that nobody refers to.

**Alternatives**: one thread for both (a slow remote would hold up local changes); the async library of the server (the Git library blocks).

## R11. Asking the remote at a start

**Decision**: `SiteRepository::remote_heads` lists the references of the remote without getting objects. After the server listens, the fetcher asks once and compares with `holds`. If the remote has a commit that is not here, the log says so with the command `whisper pull`, and `whisper.git.remote.ahead` is 1. Failure is a warning. It has the time limit of 30 s and no second try, as XIII.3 wants for a call made once.

The start no longer pulls. Without a repository it clones, as before. This changes FR-002 and FR-003 of feature 18, whose spec and guide are changed with it.

## R12. Notices

**Decision**: `POST /_whisper/repository/notice`. Settings of the machine:

```toml
[server.notices]
from = "github"   # or "gitlab", "forgejo"
```

The secret is `repository.notice` in the secrets store: at least 32 visible ASCII characters, 10 of them different.

| `from` | Proof |
| ------ | ----- |
| `github` | `X-Hub-Signature-256: sha256=<hex>`: HMAC-SHA256 of the body |
| `gitlab` | A secret that begins with `whsec_` is a signing token: Standard Webhooks, not older than 5 minutes. Any other is GitLab's older secret token in `X-Gitlab-Token` |
| `forgejo` | `X-Forgejo-Signature: <hex>`: HMAC-SHA256 of the body |

The first three exist in `domain::proof` since feature 27; Forgejo's form is new. All compare in constant time.

- The body is digested piece by piece and kept nowhere. It is never parsed: nothing in it matters (FR-005). At most 25 MB, which is GitHub's own limit, within 30 s, and 4 at a time.
- Right proof: `202` without a body, before anything is fetched, as GitHub gives a receiver 10 s. The trial message that hosts send counts as a notice.
- Wrong or missing proof: `401`. Too large: `413`. Too many: `503`. Notices not set up: `404`, as any address that does not exist. Other methods: `405`. The usual limits for each visitor apply before.
- Refusals are in the log once a minute for each reason, without the sender's address, and are counted.
- A server with its own certificate answers its plain port only with the way to HTTPS, so a notice is accepted only encrypted. Behind a proxy the guide says so.

**Sources**: [GitHub, validating deliveries](https://docs.github.com/en/webhooks/using-webhooks/validating-webhook-deliveries) and [handling them](https://docs.github.com/en/webhooks/using-webhooks/handling-webhook-deliveries); [GitLab, webhooks](https://docs.gitlab.com/user/project/integrations/webhooks/), which recommends the signing token and says that it disables a hook after four failures in a row; [Forgejo, webhooks](https://forgejo.org/docs/latest/user/webhooks/). Forgejo's page shows the header and the form only in an example, so a delivery from a real Forgejo is checked by hand before the feature is finished.

**Alternatives**: an endpoint of a plugin (serving a verified commit is the core's business, and plugins get no Git); a secret in the address (gets into logs).

## R13. The event about changed content

**Decision**: `content.changed`, with the new capability `follow-content`. Its data has at most 50 changes and the present limit of 16 KiB; more are told in parts:

```json
{"changes":[{"change":"published","kind":"post","address":"/2026/hello/"},
            {"change":"changed","kind":"page","address":"/about/","former":"/about-us/"},
            {"change":"removed","kind":"post","address":"/2026/old/"}],"part":1,"parts":1}
```

What changed is found by comparing two states, each at its moment, only by what `Visitors` gives: the item's fields, its visible terms, its address, and its HTML as answered. The candidates are the items that updates touched, those whose moment came, and those that asked for one of them. So a hidden item can only appear in it by becoming visible (FR-026).

A third thread, the *teller*, compares the state that was told last with the present one, after each change and when the next scheduled moment comes. While it works, further commits add up, and the next event has their sum. It cannot hold up anybody.

The event runs in the phase `system`, in which plugins can already call services. Reading published content is not possible in it today, not even in the event of a start, although FR-027 assumes it. It becomes possible for all events of this phase (Spec Changes 1). Host interface **0.3.16**.

**Alternatives**: telling each commit apart (a queue that grows while a slow plugin works); putting the content into the event (every plugin would pay for it).

## R14. The note of what was told

**Decision**: One small file, `ops/told.toml`, with its schema version, the environment, the commit, and the moment. It is written after all plugins were told, first under another name, then put in its place on the disk. At a start:

- no note: write one, tell nothing;
- same commit and same configuration: only moments that came since are compared;
- otherwise the teller builds the state of the noted commit, with the configuration of that commit, in a temporary index in `index/told/`, compares, and deletes it. That takes about as long as a rebuild, in the background, only at a start after something changed.
- The noted commit is gone or can no longer be read: a warning, a new note, nothing told.

**Classification (IV)**: up to where plugins were told is not in Git, so this is **authoritative**: the first part of the operational store. What the items were like at that commit *is* in Git, so it is not in the note (IV.3), but built again. Engine: a file, as there is one record. Owner: the new crate `adapter-ops`, which feature 57 names for that store. Backup: copy the file; the restore is tested. If it is lost, only announcements are missed. It belongs to one server and says what *that* server told, not to the site, so each server has its own (spec, FR-029) and is its only writer. When a site runs on several servers (feature 65), the primary owns the operational store (IV.8), and that feature decides who tells.

**Alternatives**: keeping addresses and digests of all items (derivable from Git, and megabytes written for each change); a folder of the content index (derived stores may be deleted at any time); an embedded database for one record. 

**What feature 57 needs** (the user, 2026-12-27): its store will most likely be SQLite or something like that. So the port `ToldStore` says nothing of files, its suite holds for any engine, and the file has a schema version. Feature 57 then reads the note once into its engine, deletes the file, and changes only `adapter-ops`. Nothing else may be put into this file until then.

## R15. The unmaintained `chrono`

`cargo audit` warns of RUSTSEC-2026-0543. Checked again on 2026-12-27: the newest `cedar-policy` (4.16.0) and `serde_with` (3.25.0) are the ones we have. `chrono` is only named in `Cargo.lock`, as an optional part of `serde_with`. It is not compiled for any target, so nothing of it is in the program. No version of ours can remove it.

**Decision** (approved on 2026-12-27): it is a known exception in `.cargo/audit.toml`, with this reason and the end date 2027-06-30. A warning that is always there hides the next one. The `deny` gate needs none, as it looks at what is compiled.

## R16. Smaller CI caches

The caches of `main` take 8.67 of GitHub's 10 GB when they are new, and grow. Above the limit GitHub removes the oldest, and a run without them takes up to 37 minutes instead of about 15.

**Decision**: the libraries are built without line tables in the `dev` profile (`debug = false` for `package."*"`); our own crates keep them. Measured with a crate that uses the index adapter: 942 MB instead of 1,564 MB of build files, 128 MB instead of 216 MB compressed, and no longer to build (40 s and 43 s). The seven caches of the `dev` profile, about 7.4 GB, should shrink in a similar way; the first run on `main` after the merge shows by how much. The price: lines of libraries in the backtrace of a panic have no line number.

**Alternatives**: a new cache whenever `Cargo.lock` changes (each such pull request would build everything, about 37 minutes); libraries without optimization (tests would run longer).

**Not changed**: jobs, parts, and what is run.

## R17. Not in this feature

- **TD-37**, tying the index to the settings that shape it, changes only starts after a change of configuration. It goes to feature 40.
- The restart after a change of configuration: feature 40. This feature leaves it one value to read: what waits, and why.

## R18. What turned out differently

Written after the implementation, 2026-12-28. No requirement of the spec changes by it.

- **R1, R2**: files of patterns are read at each update, as term files are: they are few, and the rules need them. The state of a record is a record of its own beside it, so that all states are read without what they are about.
- **R7**: templates and other things of the configuration are shared by the states; a former state that is built again for the comparison of R14 has the configuration of its own commit.
- **R9**: a look and `git pull` can happen at the same moment. The server takes the lock that Git takes before it writes the working copy, and leaves alone what somebody has staged. Content that cannot be written into the index is tried again at each look. What the branch of the remote lacks, after it was removed or rewritten there, is a report of its own.
- **R10**: the limits are in `adapter-git`, and the port does not have them in its signature. A fetch that does not end in time is left behind on its thread, and `gix` gets no flag: at worst, objects stay to which nothing refers. The limits hold for HTTPS; a clone has only the one for silence, as nobody can say how long a first copy takes. A list of branches that comes a few bytes at a time meets neither (TD-71).
- **R11**: a first start that ended between its clone and its first pull would have served an old commit at the next one. A mark in `.git/whisper/` says that the first pull is still to be done.
- **R12**: the secret of notices is asked for by the name `repository.notice` in the environment of the server. What Forgejo sends was taken from its documentation. Neither it nor GitLab publishes a whole example, so only GitHub's is in the tests.
- **R13**: what a plugin is told is only noted once all parts were sent. The note is also written if no plugin follows the content, so that one that is installed later begins with the present.

## R19. A look reads only the files of the working copy that may have changed

Written after the first runs of CI, 2026-12-28.

**Decision**: the index of the repository has the size and the times of each file that an update found to be its blob, as Git's own has. The next update reads a file only if these differ, or if the file changed in the second in which the index was written, or later. A file that an update wrote itself is not in it and is read once more by the next: what is seen of it after the writing could be of somebody else's change. `whisper integrity` still reads every file.

**Rationale**: before a server moves the working copy to a commit, it makes sure that nobody changed a file by hand. It read and hashed all of them for that, also when three of 10,000 changed: on macOS half of the time in which a commit is taken up, on Linux a fifth to a quarter. Times are compared to the nanosecond, which is stricter than Git.

**Alternatives considered**: looking only at the files that the commit changes, as `git pull` does. It is as fast, but a server would no longer report a file that was changed by hand elsewhere, which the spec wants as `whisper pull` does it.

## R20. Memory that is free goes back to the system

Written after the first runs of CI, 2026-12-28.

**Decision**: on Linux with glibc, `whisper` sets the size from which on a block of memory is of its own to 128 KiB (`mallopt`), and asks for what is free to be given back (`malloc_trim`) after a start, an update, a tidying, and a writing of the sitemap. Both are in the module `memory` of `whisper`, which is on the `unsafe` allowlist.

**Rationale**: each update starts new threads of `tantivy`, which take about 14 MB and end. glibc keeps what a thread gave back in one of several parts of the memory, and the next threads use another part, so the server grew while it held nothing more. It begins with the same 128 KiB, but raises that by itself to the size of the largest block that was given back.

| Linux on ARM, 4 processors | Before | After |
|---|---|---|
| Idle, with HTTPS, 1,000 posts | about 45 MB | 37.1 to 37.4 MB |
| After 300 commits | 109 to 149 MB | 36.6 MB |
| Services that misbehave (feature 28), at most | 128 to 141 MB | 65 MB |

On the machines of CI the idle server took 51,868 KB of the 51,200 KB allowed.

**Alternatives considered**: `GLIBC_TUNABLES`, which ends the growth and needs no code, but does little for an idle server, and whoever runs one would have to know it; a smaller budget for `tantivy`, which changed nothing, as it allots its tables and queues in any case; `mimalloc`, which feature 38 tried and which took more.
