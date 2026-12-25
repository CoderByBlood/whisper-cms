# Data Model: Redirects

Types added or changed, by crate. Rules are enforced by constructors; every type is a plain value.

## `domain::redirect` (new)

| Type | What it holds | Rules |
|------|---------------|-------|
| `Destination` | `Site { address: Address, slash: bool }` or `Elsewhere(String)` | a site destination has no query or fragment, and without `slash` it is not the site's content, such as a media file; one elsewhere is a valid `https://` address without user name or password |
| `Declared` | `from: Address`, `to: Destination`, `permanent: bool`, `below: bool` | `from` is not the home address and has at most 32 segments; with `below`, `to` is neither `from` nor below it, and one elsewhere ends in `/` without query or fragment; without `below`, `to` is not `from` |
| `Redirects` | `automatic: bool`, the declared redirects in order, found by `AddressKey` | at most 10,000; keys distinct; no loop and no chain of more than 10 (research R6) |
| `Holder` | `target: Target` (item, term, or listing), `since: CommitId` | `since` is the commit after which the address no longer named it |
| `StoredRedirect` | `address: Address`, `declared: Option<Declared>`, `holders: Vec<Holder>` | not both empty; `declared.from` is `address`; holders are the last to leave first, ties by target; with `declared`, only terms and listings (research R4) |
| `RedirectReason` | `Canonical`, `Declared`, `Automatic` | — |
| `RedirectError` | why `Redirects::new` refuses: `Loop(Vec<usize>)`, `TooLong(usize)`, `Duplicate { first, second }`, `TooMany` | positions are those in the file |

## `domain::address` (changed)

`Resolution::Redirect { to: Destination, target: Option<Paged>, permanent: bool, reason }` replaces
`Redirect { target, address }`. A canonical redirect is permanent and has its target, as before.

## `domain::repository` (changed)

| Type | What it holds |
|------|---------------|
| `BlobId` | The id of a file's bytes |
| `LineCommit` | `id: CommitId`, `time: Timestamp` (the committer's) |
| `FileChange` | `path: RepositoryPath`, `was: Option<BlobId>`, `is: Option<BlobId>`, never both `None` |

## `domain::configuration` (changed)

`SiteConfiguration::{redirects, with_redirects}`. Fingerprint lines only for settings given, so a
site without them keeps its fingerprint.

## `application`

| Item | Change |
|------|--------|
| `SITE_SCHEMA`, `REDIRECT_SCHEMA` | `redirects`, `permalinks.automatic_redirects`; `from`, `to`, `permanent`, `below` |
| `ProblemCode` | `RedirectLoop`, `DuplicateRedirect`, `BadRedirect`, `RedirectHidesContent` |
| `SiteRules.redirects` | `&Redirects` |
| `IndexBuild` | `redirects: Fingerprint` (of the redirect settings and the path of the base address), `former_page_bases: Vec<Segment>`; `INDEX_SCHEMA_VERSION` = 7 |
| `Rebuilt` | `declared: u64`, `automatic: u64` |

## `adapter-index` tables

Until 2026-12-24. Since then these are records and lists of the index, whose fields and keys are in
specs/030-site-search/data-model.md (AD-118); what is found is the same.

| Table | Key | Value |
|-------|-----|-------|
| `redirects` (new) | `AddressKey` | encoded `StoredRedirect` |

## Life of an address

```text
visible at A ──(a commit changes what A names)──▶ former address A ──▶ redirects to the holder
     ▲                                                  │                while visitors see it
     └──────────(the holder returns to A)───────────────┘
```
