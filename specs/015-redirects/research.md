# Research: Redirects

Decisions for [plan.md](plan.md). Each records what was chosen, why, and what else was weighed.

## R1. Declared redirects are `[[redirects]]` tables in `site.toml`

**Decision**:

```toml
[[redirects]]
from = "/old-shop/"        # a path on the site, as a browser would send it
to = "/shop/"              # a path on the site, or an https:// address elsewhere
# permanent = true         # the default; false for a temporary redirect
# below = false            # true: also everything below `from`, keeping the rest of the path

[permalinks]
# automatic_redirects = true
```

- `from` and a site `to` are parsed by `RequestPath::parse` with the base address, so on a site at
  `https://example.com/blog/` they start with `/blog/`, as in `whisper address resolve`. A full
  address under the base address is a site address too, so a loop cannot hide behind it.
- `below = true` covers `from` itself and everything below it.
- `from` and a site `to` have no query or fragment. An `https://` one may, unless `below` is true;
  then it must end in `/`, and the rest of the path is appended to it, percent-encoded.
- At most 10,000 redirects; `from` has at most 32 segments, which bounds the lookups of R5.
- The limit of `site.toml` rises from 1 MiB to 4 MiB: 10,000 redirects of two 70-character
  addresses are about 1.8 MB. Every other configuration file keeps 1 MiB.

**Rationale**: `[[…]]` is how term files already write lists; each redirect has a place of its own
to report and to comment. `schema` stays 1, because every setting is optional, and the fingerprint
of a site that sets none does not change.

**Alternatives**: a `"/old/" = "/new/"` table: shorter, but no room for `permanent` and `below`
without values of two types. A file of its own: one more file for every loader, signer rule, and
uncommitted-change check, to save one limit. Regular expressions: out of scope (spec).

## R2. Automatic redirects are worked out from Git at each rebuild

**Decision**: `rebuild_index` walks the line of first parents from the first commit to the one
checked out and derives every former address. Nothing is committed for them and nothing is carried
over from an older index.

**Rationale**: the index is derived and must be rebuildable from Git alone (Principle IV.3), and
the same commit must give the same site on every server (XI.3). The line starts at the repository's
first commit, not at the instance's `trusted_commit`, which differs between instances; the trusted
commit's id vouches for all of its history.

**Alternatives**: remembering addresses seen by earlier rebuilds: two servers would differ, and
deleting the index would lose them (forbidden by IV.3). Committing a redirect record when an
address changes: a server may not commit content, and an author who edits files by hand would have
to run a tool.

## R3. Each commit is compared with the one before it, and only what left is read

**Decision**: for each pair of neighbours `K`, `N` on the line, in order:

1. `SiteRepository::changed_files(N, K, …)` gives the files under `content/` and `site.toml` whose
   blob changed, with both blob ids. Unchanged folders are skipped by tree id.
2. The items that **may have left** their address are: those whose file changed or went; every item
   of a hierarchical kind when one of that kind changed; every post when a term file changed; and
   everything
   when a setting that addresses depend on changed (zone, taxonomies, types, permalinks, and the
   path of the base address).
3. Each of them is read as it was in `K` and, when visitors could see it just before `N`'s commit
   time, its address, its terms' archives, and its kind's listing in `K` are recorded as **former
   addresses**, with what they named and `N`. When a term file or a setting changed, so are the
   archives of the terms defined in `K`.

Recording one that did not really change is harmless: R4 drops every former address that is still
its target's own. Blobs are read and parsed at most once per configuration.

**Rationale**: the cost follows the number of changes, not commits × items. The rule keeps no state
but path → blob and path → item, so it is small enough to check against a reference that recomputes
every commit in full (SC-004).

**Details**:
- *Settings of a commit*: `site.toml` as that commit has it; when it cannot be read, the last one
  that could be. Commits before the first readable one hold nothing public.
- *An invalid file* is passed over in that commit; its item is still followed by its path.
- *Commit time* is the committer's. A clock set ahead could make a scheduled item's former address
  redirect early; it cannot reveal the item, because R5 asks whether visitors see it now.
- *A changed base address*: when only its path changed, say from `/blog/` to `/`, every address
  did. A former address is kept as its whole path, then taken below the present base path. One
  outside it is dropped: such a request is not the site's to answer. Another host is ignored.
- *A changed time zone, date, category, or author* needs no case of its own: the address is
  computed, not compared by field.

**Alternatives**: recomputing every address in every commit: 10 million computations for SC-003.
Walking back from the newest commit: renames would have to be followed in reverse, for no gain.

## R4. Items are followed by path, and through renames by their body

**Decision**: an item is followed by its path. In one commit, a removed and an added content file
are the same item when their bodies (after the front matter) are equal byte for byte and not empty,
and no other file removed or added by that commit has that body. Kinds may differ. A path removed
without a rename and added again later is the same item, so reverting a deletion keeps its
redirects. Bodies are compared by SHA-256 (`sha2`, already in `domain`).

At the end, each former address leads to what its item, term, or listing is in the checked-out
commit. These are dropped: one whose target is gone; one
that is its target's own address; one covered by a declared `below` redirect, which would never be
asked (R5); and an item's at a declared redirect's own address. An archive's or listing's stays
beside a declared redirect from exactly its address, because its numbered pages are still answered.

An address may have had **several holders**. All that still exist are kept, the one that left last
first, and R5 answers with the first one visitors see.

**Rationale**: the rule is certain or makes nothing (spec, edge cases). Similarity scores, as
`git log -M` uses, would guess, and a wrong permanent redirect is cached by browsers for a long
time.

## R5. One resolution order, at most ten steps

**Decision**: `Visitors::resolve` answers with the first of:

1. what visitors see at the address, exactly as in feature 14;
2. the declared redirect from exactly the address, or the nearest `below` one above it: one point
   read per segment, at most 32;
3. the automatic redirect of the whole path, or, for a numbered page, of the path before it, to the
   same page; the first holder visitors see there;
4. a term archive's or listing's numbered page written with a former `page_base`, to the same page;
5. not found.

A declared redirect to a site address is followed by resolving that address the same way, up to 10
declared redirects (R6 refuses longer chains), so the answer is the final address. One that names
nothing visitors see, such as a media file, is answered as it was declared. Automatic redirects name
an item, not an address, so they are always one step.

`Resolution::Redirect` gains where it leads, whether for good, and why: `canonical`, `declared`, or
`automatic`.

**Rationale**: it is FR-007's order. A hidden target makes an automatic redirect "not found"
(FR-009), and a declared address says nothing the configuration does not.

**Former page bases**: FR-002 wants numbered pages of old archive addresses to work; when
`page_base` changed too, they can only be recognized by the base they had. The build record keeps
the former bases (step 4 follows from the same lookup).

## R6. Loops are found exactly, when the configuration is checked

**Decision**: `Redirects::new` follows, through all the others, each redirect's own address and,
when it covers everything below, an address below it that no redirect names. A chain that comes
back to an address is a loop, reported with its redirects; one of more than 10 is refused too.

That is enough. In an endless chain, take a step from which no later one leaves a shorter rest of
the path: without that rest, or with any other in its place, the same redirects follow, and that is
one of the addresses followed. So `/a/*` → `/b/`, `/b/x/` → `/a/x/` is found, although neither
destination names the other source, and so is a chain that grows forever.

`/blog/*` → `/` is accepted, as it must be. Only a request that repeats the path in itself, such as
`/blog/blog/…`, can then take more than 10 steps; resolution stops there and answers "not found".

**Rationale**: comparing only whole rules misses the first loop. An earlier version followed sets
of addresses, and refused `/blog/*` → `/` for the sake of such requests.

Problems of the configuration: `redirect-loop`, `duplicate-redirect`, `bad-redirect` (the home
address, a destination at or below its own source, a malformed address, a query where none may be),
and the existing `insecure-address` and `credential-in-address`. `check_content` adds
`redirect-hides-content` for a source that is an item's, term archive's, or listing's address;
hidden items count, as they do for collisions.

## R7. One new index table; schema version 7

**The layout changed on 2026-12-24** (specs/030-site-search/data-model.md, AD-118): each redirect is a record that is found by
its key, and `redirects` reads them in key order.

**Decision**: the index gains a `redirects` table, `AddressKey` → the declared redirect from the
address, the holders of an automatic one, or both (R4). The build record gains the former page
bases and a digest of the redirect settings, so an index built with other redirects is refused as
built with another configuration. `ContentIndex` gains `redirect(key)` and `redirects(after,
limit)` (in key order, in pages); `IndexRebuild` gains `put_redirect`. The snapshot of the
equivalence gate includes them.

**Rationale**: 10,000 redirects in the build record would be decoded by every command that opens
the index. Any schema change of a derived store is applied by a rebuild (IV.6).

## R8. Three reads are added to the repository port

**Decision**: `SiteRepository` gains `line(tip)` (the commits of the first-parent line, oldest
first, with their committer times), `changed_files(commit, before, under)` (paths with both blob
ids; links and submodules count as absent), and `read_blob(id, limit)`. `FakeRepository`,
`GixRepository`, and the repository conformance suite gain all three.

**Rationale**: `first_parents` gives no times, `changed_paths` no blob ids, and `read` walks the
trees from the root for each file. A repository without its whole history is reported as damaged,
with the help that `permalinks.automatic_redirects = false` needs no history.

## R9. `whisper redirect list`, and redirects in `address resolve`

**Decision**: `whisper redirect list [--at MOMENT] [--format human|json]` lists every redirect in
address order with its kind, where it leads at the moment, and, when automatic, its item and
commit. One that leads nowhere is marked. JSON follows a new
`docs/schemas/redirect-list.schema.json`. `address resolve` keeps `outcome: redirect` and gains
`reason` and `permanent`; `target` and `page` are absent when the destination names nothing the
site knows. `rebuild-index` reports how many of each kind it stored.

**Rationale**: a caller does the same for all three kinds, send the visitor to `address`, so one
outcome is enough.

## R10. Performance

**Decision**: the release timing tests gain (a) SC-002: every kind of answer on 10,000 items with
10,000 declared and 10,000 automatic redirects, each under 10 ms; and (b) SC-003: a rebuild of
10,000 items with 1,000 commits under 60 s, the history made with `git fast-import`, including
commits that change the structure, a base, and a page with children. Feature 17's benchmarks come
later. A site of one commit reads no history, so the ratios of earlier timing tests keep their
meaning.

## R11. Observability

**Decision**: span `whisper.redirects.derive` under the rebuild with `commits`, `automatic`, and
`outcome`; the rebuild span gains `redirects`. `whisper.address.resolve` gains outcomes `declared`
and `automatic`. Never an address, slug, or commit (Principle XIII).
