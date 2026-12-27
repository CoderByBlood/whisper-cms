# Feature Specification: Redirects

**Feature Branch**: `015-redirects`

**Created**: 2026-12-18

**Status**: Approved

**Input**: User description: "Feature 15. Redirects. Support redirects declared in site
configuration, and create a redirect from the old URL automatically when ingestion finds that a slug
or permalink changed between commits."

## Clarifications

### Session 2026-12-18

- Q: When an address changes, should automatic redirects cover only posts, pages, and custom items,
  or also the archives and listings whose base changed? → A: Items, term archives, and each
  type's listing; not date or author archives.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Old links keep working when an address changes (Priority: P1)

An author changes a published post's slug, moves a page under another parent, or renames its file;
or a site owner changes the permalink structure. Without doing anything else, visitors, search
engines, and bookmarks that use the old address are sent to the item's present one.

**Why this priority**: A changed address that answers "not found" loses visitors and search
ranking without anyone noticing. WordPress does this for changed slugs, so people expect it.

**Independent Test**: Commit a published post, commit a change of its slug, rebuild the index, and
resolve the old address.

**Acceptance Scenarios**:

1. **Given** a published post at `/2026/12/17/hello/`, **When** a later commit changes its slug to
   `hello-world` and the site is indexed, **Then** the old address is a permanent redirect to
   `/2026/12/17/hello-world/`.
2. **Given** a post whose slug changed twice, **When** either old address is resolved, **Then** the
   answer is one redirect to the present address, never to another old one.
3. **Given** a published page `about` with a child `team`, **When** a commit changes the slug of
   `about` to `company`, **Then** `/about/` and `/about/team/` redirect to `/company/` and
   `/company/team/`.
4. **Given** 1,000 published posts, **When** a commit changes the structure of their addresses,
   **Then** every post's old address redirects to its new one.
5. **Given** a post whose slug comes from its file name, **When** a commit renames the file without
   changing the post's body, **Then** the old address redirects to the new one.
6. **Given** a draft whose slug changed before it was ever published, **When** its old address is
   resolved, **Then** the answer is "not found": no visitor ever saw it, and its working title is
   not revealed.
7. **Given** the category `rust` with published posts, **When** a commit changes the base of
   categories from `category` to `topics`, **Then** `/category/rust/` redirects to `/topics/rust/`,
   and `/category/rust/page/2/` to `/topics/rust/page/2/`.
8. **Given** the same commit, **When** the index is built on two servers with different histories
   of rebuilding, **Then** both give the same redirects.

---

### User Story 2 - Redirects the site owner declares (Priority: P1)

A site owner lists redirects in the site configuration: from an address under the site to another
one, or to another site; permanent or temporary; for one address, or for everything below it.

**Why this priority**: Sites moving from elsewhere, retired sections, and short campaign addresses
need redirects no history can tell. The WordPress import (feature 70) relies on them.

**Independent Test**: Declare redirects of each kind, index the site, and resolve the addresses.

**Acceptance Scenarios**:

1. **Given** a declared redirect from `/old-shop/` to `/shop/`, **When** `/old-shop/` is resolved,
   **Then** the answer is a permanent redirect to `/shop/`.
2. **Given** a redirect declared temporary, **When** it is resolved, **Then** the answer says so.
3. **Given** a redirect from everything below `/docs/v1/` to `/docs/`, **When** `/docs/v1/install/`
   is resolved, **Then** the answer is a redirect to `/docs/install/`.
4. **Given** a redirect to `https://shop.example.net/`, **When** it is resolved, **Then** the
   answer is a redirect to that address.
5. **Given** a declared redirect written `/Old-Shop`, **When** `/old-shop/` is resolved, **Then**
   it applies: addresses are compared as all others are.

---

### User Story 3 - Mistakes are found before publishing (Priority: P2)

A site owner who declares a redirect that loops, that repeats another, or that hides a post learns
it at validation, with its place and a fix.

**Why this priority**: A loop makes an address unreachable in every browser, and a redirect over a
post silently hides it.

**Independent Test**: Commit each kind of mistake and validate.

**Acceptance Scenarios**:

1. **Given** redirects from `/a/` to `/b/` and from `/b/` to `/a/`, **When** the site is checked,
   **Then** the loop is reported with every redirect in it.
2. **Given** two redirects from one address, however it is written, **When** the configuration is
   checked, **Then** the second is reported.
3. **Given** a redirect from the address of a post, page, term archive, or listing, **When** the
   content is checked, **Then** it is reported, naming both.
4. **Given** a redirect to an `http://` address, to one with a user name or password, or to a
   malformed one, **When** the configuration is checked, **Then** it is refused.

---

### User Story 4 - Seeing every redirect (Priority: P3)

An operator lists the site's redirects, declared and automatic, with where each leads and why it
exists, and asks what one address answers, in human or JSON form.

**Why this priority**: Automatic redirects are invisible in the files, so there must be a way to
see and check them before and after a change.

**Independent Test**: Run the listing and resolution commands on an indexed site with both kinds.

**Acceptance Scenarios**:

1. **Given** an indexed site, **When** the operator lists redirects, **Then** each shows its old
   address, where it leads, whether it is permanent, and whether it was declared or is automatic,
   with the commit that made it so.
2. **Given** an old address, **When** the operator resolves it at a moment, **Then** the output
   tells that it is a redirect, of which kind, and where to.
3. **Given** a declared redirect to an address of the site that names nothing visitors see,
   **When** redirects are listed, **Then** it is marked as leading nowhere.

### Edge Cases

- An old address is now another item's: whatever visitors see at an address wins over any redirect
  from it. While that item is hidden, the redirect answers, exactly as if the item did not exist.
- The item an automatic redirect leads to is hidden or was deleted: the old address is "not found",
  so a redirect never reveals hidden content.
- An item returns to an address it had: the address is its own again and no redirect from it
  remains; the one it left redirects.
- A file is renamed and its body edited in one commit, or two removed files have the same body:
  which item became which is not certain, so no redirect is made; the owner can declare one.
- A file moves to another kind, such as from posts to pages: it is a rename like any other.
- A date or category change changes a post's address: it redirects like a slug change.
- A scheduled post renamed before its date: visitors never saw the old address, so there is no
  redirect.
- Changes made on a branch and merged: only what the served branch itself held, commit by commit,
  counts; addresses that existed only on the merged branch were never public there.
- An earlier commit holds content or configuration that is not valid: what it holds that can be
  read still counts, and the rest is passed over. It never stops the site being indexed.
- A numbered page of an old address, or a request with a query: the query is not considered, as
  for every address; the numbered page redirects to the same page of the present address.
- The path of the site's base address changes, such as from `/blog/` to `/`: every address changed,
  so every old one that is still below the base address redirects. Others, and those of another
  host, are not the site's to answer.
- A redirect from the home address, or of everything below it, would take the whole site: refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When the address of an item, a term archive, or a type's listing differs from one it
  had in an earlier commit of the served branch, the old address MUST be a permanent redirect to
  the present one, whatever changed it: an item's slug, date, author, category, parent, or file, or
  the site's configuration.
- **FR-002**: A term archive MUST be followed through commits by its taxonomy and the term's path,
  and a listing by its type, so a changed base redirects and a renamed term or type does not. Date
  and author archives MUST NOT get automatic redirects. The numbered pages of an old archive or
  listing address MUST redirect to the same pages of the present one, also when the base of
  numbered pages (`page`) changed.
- **FR-003**: An item MUST be followed through commits by its file, and through a rename when one
  commit removes a file and adds another with the same body, byte for byte, and no other file
  removed or added by that commit has that body. An empty body identifies nothing.
  A file deleted and later added again at the same path is the same item.
- **FR-004**: Only an address visitors could have seen MUST redirect: one that answered with the
  item, archive, or listing in a commit of the served branch, at some moment before the next commit
  was made.
- **FR-005**: Automatic redirects MUST depend only on the commit, its history in the repository,
  and the moment asked about, and MUST NOT depend on earlier indexes or on which server asks.
- **FR-006**: The site configuration MUST let a site declare redirects, each from an address under
  the site, for that address alone or for everything below it, to an address under the site or an
  `https://` address elsewhere, and permanent (the default) or temporary. A redirect of everything
  below an address MUST cover that address too and keep the rest of the path.
- **FR-007**: Resolving an address MUST answer, in this order: a file that the site has there for
  crawlers or browsers, such as `robots.txt`; what visitors see there at the moment, feeds
  included; a declared redirect from exactly it; the declared redirect of the longest address above
  it; an automatic redirect; the feed of a page to which a redirect leads; the sitemap, for an
  address at which WordPress has its own; or "not found". (Feeds since 2026-12-25, feature 31,
  AD-124; files and the sitemap since 2026-12-27, feature 38.)
- **FR-008**: A redirect within the site MUST lead to its final address in one step, however many
  redirects were declared or made in between.
- **FR-009**: An automatic redirect to an item, archive, listing, or numbered page that visitors do
  not see at the moment MUST be "not found", exactly as an address that names nothing.
- **FR-009a**: When several items, archives, or listings had an address, it MUST lead to the one
  that left it last among those visitors see at the moment.
- **FR-010**: Checking a site MUST report, with place and fix: a redirect loop, or a chain of more
  than 10 declared redirects, other than one that only a request repeating a redirected path in
  itself causes, such as `/blog/blog/…` when `/blog/` and everything below it lead to `/`, which is
  answered "not found"; two redirects from one address; a redirect from the home address or
  from an address that an item, term archive, or listing has; one from the search page or an address
  below it (since 2026-12-25, feature 30), from a feed of a listing, a term, or an author (since
  2026-12-25, feature 31), or from a file that the site has for crawlers or browsers (since
  2026-12-27, feature 38); one to an address below its own when it covers everything below; and a malformed, insecure, or credential-bearing address.
- **FR-011**: A site MUST be able to turn automatic redirects off. They are on by default.
- **FR-012**: A site MUST be able to declare at least 10,000 redirects.
- **FR-013**: Operators MUST be able to list every redirect with its origin, and to see redirects
  when resolving an address, in human and JSON form, the JSON following a published schema.
- **FR-014**: Resolving an address MUST read only the content index, never the repository.
- **FR-015**: Every setting, rule, and problem MUST be documented, with how to make the redirects
  that a move from WordPress needs.

### Key Entities

- **Declared Redirect**: An address or everything below it, where it leads, and whether for good.
- **Automatic Redirect**: A former address, the item, term archive, or listing that had it, and the
  commit that changed it. It leads wherever that is now.
- **Former Address**: An address an item, term archive, or listing had in an earlier commit while
  visitors could see it there.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After any change of slug, parent, date, category, file name with the same body,
  address structure, or base in a tested site's history, 100 % of the addresses of items, term
  archives, and listings that visitors could have seen lead in one step to the same item, archive,
  or listing, while visitors see it.
- **SC-002**: On a site of 10,000 items with 10,000 declared and 10,000 automatic redirects,
  resolving any address takes under 10 ms on the 2 GHz 4-core baseline.
- **SC-003**: A full index rebuild of a site of 10,000 items with 1,000 commits of history stays
  under 60 seconds on that baseline.
- **SC-004**: For every generated history and moment tested, the redirects equal those of a
  reference computed from each commit's files, in 100 % of cases, and none reveals an item visitors
  do not see.
- **SC-005**: Every mistake in a catalogue covering each way of FR-010 is reported by validation,
  and sites without them report none.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: links keep working without anyone acting. Safety: redirects reveal no
  hidden item or working title (FR-004, FR-009), and lead only where the signed configuration says.
  Performance: a redirect is a lookup (SC-002).
- **Platforms**: Both. Servers on macOS, Windows, and Linux answer with redirects; admin clients on
  every platform, including Android, iOS, and iPadOS, show and check them offline.
- **Core or extension**: Core primitive: redirects are part of what an address names, which the
  core resolves for every theme. It is not on the out-of-core-scope list.
- **Offline behavior**: Everything works offline: the configuration, the history, and the index are
  local.
- **Extensions, agents, and models**: N/A in this feature. No model is needed.
- **Quality targets affected**: request latency (SC-002), rebuild time (SC-003), index rebuild
  equivalence and deterministic delivery (FR-005).

## Assumptions

- Automatic redirects are worked out from Git history at indexing, and nothing is committed for
  them: the content index must be rebuildable from Git alone (Principle IV), and the same commit
  must give the same site on every server (Principle XI). Rewriting a branch's history therefore
  forgets the addresses that only the old history held.
- A commit's own time tells when it replaced the one before it on the served branch.
- After a change of the date or author base, or of a term's or type's own slug, the owner declares
  one redirect for everything below the old address.
- Redirects match whole addresses or everything below one. Patterns such as regular expressions are
  out of scope: they are hard to check for loops and collisions.
- Redirects from addresses told apart only by their query, such as WordPress's `/?p=123`, are out
  of scope, since resolution considers only the path.
- Answering "gone" for an address removed for good is out of scope: it is "not found".
- A declared redirect may lead to an address the content does not know, such as a media file or a
  plugin's own route, so validation does not refuse it; the listing marks it (User Story 4).
- Redirect answers to visitors, with their HTTP status and the request's query, are the server's
  (feature 18); this feature decides where an address leads and whether for good.
- Creating redirects from a WordPress export is feature 70, and editing them in the admin client is
  Phase 3.
- The index's layout changes; an index of the previous schema version is rebuilt (feature 10).
