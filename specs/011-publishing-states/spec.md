# Feature Specification: Publishing States and Scheduling

**Feature Branch**: `011-publishing-states`

**Created**: 2026-12-18

**Status**: Draft

**Input**: User description: "Feature 11. Publishing states and scheduling. Support draft,
published, scheduled (a future publish date, evaluated against the current time in a
deterministic, testable way), and private (unlisted) states, plus sticky posts. Every later
listing, archive, feed, sitemap, and search result respects these states. Delivery stays
deterministic for a given commit and clock value. *(I, XI)*"

## Clarifications

### Session 2026-12-18

- Q: What does the `private` status mean for visitors? → A: Visible only to signed-in admins, as
  the policy model already says: visitors never see it, in listings or by its address.
- Q: Which post listings put sticky posts first? → A: Only the site's main listing of latest posts,
  as WordPress does; archives, feeds, and search keep plain date order.
- Q: Is a `published` post whose `date` is later than the moment asked about shown yet? → A: No:
  it is held until its date, exactly like a scheduled item, as WordPress does.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Visitors see only what is live (Priority: P1)

An author writes a post and leaves it a draft while working on it, and publishes it when it is
ready. Visitors never see the draft: it is in no listing, and looking it up by its slug finds
nothing, exactly as if it did not exist. Once its status is `published`, it appears in the
listings and can be looked up.

**Why this priority**: Showing unfinished or withdrawn content is the most damaging thing a
publishing system can do. Every later feature that shows content to visitors (addresses, themes,
archives, feeds, sitemaps, search) depends on one rule that decides what is live.

**Independent Test**: Build a site with draft and published posts and pages, ask what visitors
see, and check that exactly the published items are listed and found, in the right order.

**Acceptance Scenarios**:

1. **Given** a site with three published posts and two draft posts, **When** visitors' posts are
   listed, **Then** exactly the three published posts are listed, newest first.
2. **Given** a draft post with slug `secret`, **When** a visitor looks up the post `secret`,
   **Then** nothing is found, the same answer as for a slug no post has.
3. **Given** a published page below a draft page, **When** visitors' pages are listed or the
   child page is looked up, **Then** the child page is hidden as well.
4. **Given** a post whose status changes from `published` back to `draft` in a later commit,
   **When** that commit is read, **Then** visitors no longer see the post.

---

### User Story 2 - Scheduling a post for later (Priority: P1)

An author sets a post's status to `scheduled` and its `date`, which is stored in UTC, to the moment that is next Monday at 09:00 in the site's
time zone. Until that moment visitors do not see it; from that moment on they do, without anyone
committing, pulling, or restarting anything. Asked at any moment, the site gives the same answer
for the same commit, so what visitors saw at a given time can always be reproduced.

**Why this priority**: Scheduling is how sites publish on time without a person at the keyboard,
and it is the part of this feature that depends on time, which makes determinism and testability
the hard requirement.

**Independent Test**: Build a site with a post scheduled for a fixed instant, ask what visitors see
one second before, at, and one second after that instant, and check that it is hidden, then shown,
then shown.

**Acceptance Scenarios**:

1. **Given** a post scheduled for 2026-12-21 09:00 in the site's time zone, **When** visitors'
   posts are listed at 08:59:59 that day, **Then** the post is not listed.
2. **Given** the same post, **When** visitors' posts are listed at exactly 09:00:00 or any later
   moment, **Then** the post is listed, in date order among the published posts.
3. **Given** a site with scheduled items, **When** asked for the next moment at which what visitors
   see changes, **Then** the answer is the earliest date of a scheduled or published item after
   the given moment, or none when no item is waiting.
4. **Given** the same commit and the same moment, **When** what visitors see is asked twice, on
   any platform, **Then** both answers are identical.
5. **Given** a scheduled post with no `date`, **When** the site is validated, **Then** the file is
   reported with a problem that says a scheduled item needs the date it is published at.

---

### User Story 3 - Private items (Priority: P2)

An editor marks a page `private`: it is kept in the repository and stays available to the
site's admins, but visitors never see it. It is in no listing, archive, feed, sitemap, or search,
and looking it up by its address finds nothing, exactly as for a draft. This is the meaning the
policy model already gives it (docs/guide/policy.md): published, but visible only to signed-in admins.

**Why this priority**: Private items are less common than drafts and schedules, and the parts that
show them to signed-in admins depend on sign-in, which arrives with the server and admin client.

**Independent Test**: Build a site with a private post and page, and check that each listing and
lookup treats them as the chosen meaning says.

**Acceptance Scenarios**:

1. **Given** a private post, **When** visitors' posts are listed, **Then** it is not listed.
2. **Given** a private post, **When** a visitor looks it up by its slug, **Then** nothing is
   found, the same answer as for a slug no post has.
3. **Given** a private post, **When** the site is validated, **Then** it needs a `date`, as a
   published post does.

---

### User Story 4 - Sticky posts stay on top (Priority: P2)

An editor marks an announcement `sticky`. In the listing of the site's latest posts it comes before
every other post, whatever its date, and once it is no longer sticky it returns to its place by
date. Only that main listing of latest posts puts sticky posts first, as WordPress does: date
archives, taxonomy archives, feeds, and search keep plain date order.

**Why this priority**: Sticky posts are a common WordPress feature that sites expect, but the site
works without them.

**Independent Test**: Build a site with sticky and ordinary posts of different dates, list them,
and check that the sticky posts come first, newest first among themselves, then the rest, newest
first.

**Acceptance Scenarios**:

1. **Given** two sticky posts and five ordinary published posts, **When** the latest posts are
   listed, **Then** the two sticky posts come first, newest first, followed by the five others,
   newest first.
2. **Given** a sticky post that is a draft, or scheduled for later, **When** the latest posts are
   listed, **Then** it is not listed at all: being sticky never makes a post visible.
3. **Given** a listing split into pages of ten, **When** the second page is requested, **Then** it
   continues the same order, with no post repeated or skipped.

---

### User Story 5 - Checking what is live (Priority: P3)

Before a launch, an editor wants to know what visitors will see on Monday morning. They run a
`whisper` command that lists every post and page with its status, its date, and whether visitors
see it at a given moment (by default, now), followed by the next moment at which that changes.

**Why this priority**: Until the server exists, this is how people see the effect of their
statuses and schedules; afterwards it remains a quick check that needs no browser.

**Independent Test**: Run the command on a site with every status, at a fixed moment, and compare
its human and JSON output with the expected list.

**Acceptance Scenarios**:

1. **Given** a site with one item in each status, **When** the command is run at a given moment,
   **Then** every item is listed with its kind, path, status, date, and whether visitors see it.
2. **Given** the same site, **When** the command is run with JSON output, **Then** the same
   information is printed as one JSON document.
3. **Given** a moment written without an offset, **When** the command is run, **Then** it means
   that time in the site's time zone. (Dates in front matter are always in UTC.)
4. **Given** no index, or an index of another commit than the one checked out, **When** the
   command is run, **Then** it refuses and says to run `whisper rebuild-index`.

---

### Edge Cases

- **Scheduled date in the past**: a scheduled item whose date has passed is simply live; the
  commit is valid. Whether a commit is valid never depends on the time it is checked.
- **A published post dated in the future**: held until its date, exactly like a scheduled item, as
  WordPress does, so a date can never show something early.
- **The exact moment**: an item scheduled for an instant is visible at that instant, not only
  after it.
- **A date without a time, or a local time**: already refused by validation, as dates are stored in
  UTC (docs/guide/content.md), so every date is one instant.
- **Changing the site's time zone**: a configuration change; what is visible when stays the same, as
  dates are in UTC, but dates are shown in the new zone, so addresses may change, and the index is
  rebuilt, as feature 10 already requires.
- **Hidden ancestors**: a page is visible only when it and every page above it are visible.
- **Scheduled or private pages**: pages have the same four statuses as posts.
- **Sticky on a page**: already refused by validation (`field-of-other-kind`).
- **Ties**: posts with the same date are ordered by identity, so the order is total and stable.
- **A moment far in the past or future**: any moment the date format can express is answered; one
  outside it is refused by the command with its reason.
- **Many scheduled items at one instant**: all of them become visible at that instant together.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An item's `status` MUST be one of `draft`, `published`, `scheduled`, or `private`,
  with `draft` the default; any other value MUST be refused by validation with the allowed values.
- **FR-002**: A scheduled item, post or page, MUST have a `date`: the instant it is published at.
  Published and private posts MUST have a `date`, as published posts already must. A missing date
  MUST be reported as a `missing-setting` problem that names the status.
- **FR-003**: Whether a commit's content is valid MUST NOT depend on the moment it is checked.
- **FR-004**: What visitors see MUST be decided by one rule, applied to an item's status, its
  `date`, its ancestors, and a given moment:
  - a draft is never visible;
  - a published or scheduled item is visible from its `date` onward, that instant included; a
    published page without a `date` is visible at every moment;
  - a private item is never visible to visitors;
  - a page is visible only when every page above it is visible too.
- **FR-005**: The moment MUST be given to the rule by its caller, as an exact instant. Nothing that
  decides visibility may read the system clock itself, so every answer can be reproduced from the
  commit and the moment.
- **FR-006**: For the same commit (content and configuration) and the same moment, every answer
  about what visitors see MUST be identical, on every platform and every time it is asked.
- **FR-007**: The content queries that later features use to show content to visitors MUST apply
  this rule: listing posts newest first, looking up a post by slug, looking up a page by its parent
  and slug, and listing a page's children. An item that is not visible MUST be answered exactly as
  an item that does not exist, so its existence is not revealed.
- **FR-008**: The listing of the latest posts MUST put visible sticky posts first, newest first
  among themselves, and then the other visible posts, newest first. Every other listing of posts
  (date and taxonomy archives, feeds, search) MUST keep plain date order. Being sticky MUST NOT make
  an item visible.
- **FR-009**: Listings MUST be pageable by position and size, and consecutive pages MUST together
  give the whole listing in order, with no item repeated or skipped, for the same commit and
  moment.
- **FR-010**: The site MUST be able to say the next moment after a given moment at which what
  visitors see changes, or that nothing is waiting, so that later features can tell when cached
  pages, feeds, and sitemaps go stale.
- **FR-011**: Queries for administration (by identity, every item whatever its status) MUST keep
  returning every item with its status, as they do now.
- **FR-012**: A `whisper` command MUST list every post and page with its kind, path, status, date,
  sticky flag, and whether visitors see it at a given moment, followed by the next moment at which
  that changes. The moment defaults to now and may be given as a date or date-time, with or without
  an offset; without one it means that time in the site's time zone. Output MUST be available in
  human and JSON form.
- **FR-013**: The command MUST refuse, with what to do next, when there is no repository, when the
  index is missing, damaged, of another schema version, or built from another commit than the one
  checked out (each telling the user to run `whisper rebuild-index`), and when the moment cannot be
  read. Its exit statuses MUST follow the ones the other commands use.
- **FR-014**: The new statuses MUST map to the policy model's statuses (`scheduled`, `private`), so
  that grants limited to statuses apply to them as docs/guide/policy.md describes.
- **FR-015**: The user documentation (docs/guide/content.md and docs/guide/usage.md) MUST describe the four
  statuses, the visibility rule, sticky posts, and the new command.

### Key Entities

- **Publishing status**: `draft`, `published`, `scheduled`, or `private`, kept in each item's front
  matter.
- **Publish date**: the item's `date`, one exact instant; for a scheduled item, the moment it
  becomes visible.
- **Moment**: the exact instant a question about visibility is asked for; supplied by the caller.
- **Visibility**: whether visitors see an item at a moment, from its status, date, and ancestors.
- **Sticky post**: a post kept before the others in the latest-posts listing while it is visible.
- **Next change**: the earliest moment after a given one at which visibility changes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100 % of the tested combinations of status, date, ancestors, and moment, an item
  is visible exactly when the rule says, including the exact scheduled instant and one nanosecond
  before it.
- **SC-002**: For the same commit and moment, repeated queries give byte-identical answers in
  100 % of the property-test cases, on macOS, Windows, and Linux.
- **SC-003**: Listing the first page of 20 visible posts of a site of 10,000 posts, a third of them
  drafts or scheduled, takes under 10 ms on the 2 GHz 4-core baseline, as looking up one item does
  (feature 10's SC-002).
- **SC-004**: In 100 % of the tested cases, a hidden item is answered exactly as a missing one.
- **SC-005**: Paging through any tested listing returns every visible item exactly once, in order.
- **SC-006**: Every refusal of the new command says what to do next, checked by a test for each.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety first: unfinished, withdrawn, scheduled, and private content is never
  shown to visitors by mistake, and hidden items are not revealed. Performance: visibility is
  decided from the index within the lookup target (SC-003).
- **Platforms**: Both. Servers on macOS, Windows, and Linux will apply the rule when delivering;
  admin clients on every platform, including Android, iOS, and iPadOS, show statuses and schedules.
- **Core or extension**: Core primitive: publishing states are part of the content model, and every
  delivery feature depends on them (Principle I keeps the rule in the inner circles).
- **Offline behavior**: Everything in this feature works offline: it reads the local repository and
  index, and the moment is given rather than fetched.
- **Extensions, agents, and models**: N/A. Extensions will see content only through queries that
  apply this rule. No model is needed.
- **Quality targets affected**: request latency (SC-003), and deterministic delivery (Principle XI):
  the same commit and moment always give the same answer (SC-002).

## Assumptions

- Visibility is decided when a question is asked, not stored: a scheduled item becomes visible at
  its moment without a commit, pull, rebuild, or restart. Servers supply the current time when they
  ask (feature 18); tests supply fixed moments.
- Who may set which status, such as only authors and above publishing, is enforced when changes are
  made through the admin client (feature 45 and later); this feature only reads statuses from
  commits.
- Signing in to see private items arrives with the server and admin client; this feature defines
  what visitors see, and keeps every item available to administration queries.
- Addresses (feature 14), archives, taxonomies (12), feeds (31), sitemaps (38), and search (30) are
  built later on the queries of FR-007, so they inherit the rule; this feature does not build them.
- The index's layout may change for this feature; an index of an older schema version is rebuilt,
  as feature 10 provides.
- `updated` is not part of visibility; it only records when an item last changed.
