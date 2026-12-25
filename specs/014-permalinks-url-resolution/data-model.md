# Data Model: Permalinks and URL Resolution

Types added or changed, by crate. Rules are enforced by constructors; every type is a plain value.

## `domain::address` (new)

| Type | What it holds | Rules |
|------|---------------|-------|
| `Segment` | One literal segment of a structure or base | 1–100 ASCII lowercase letters, digits, and `-`; not four digits only |
| `Token` | `Year`, `Month`, `Day`, `Slug`, `Author`, `Category` | — |
| `Part` | `Literal(Segment)` or `Token(Token)` | — |
| `Structure` | The parts of a dated kind's addresses | 1–255 characters written; starts and ends with `/`; no empty segment; `{slug}` exactly once and the last token; each token at most once; `{month}` after `{year}`, `{day}` after `{month}`; `{category}` only for posts (checked by `Permalinks::new`) |
| `Permalinks` | `posts: Structure`, `category_base`, `tag_base`, `author_base`, `page_base: Segment`, `date_base: Option<Segment>`, `per_page: PerPage`, and each dated type's `Structure` and each type's and taxonomy's base | bases pairwise distinct; defaults of research R1 |
| `PerPage` | Items per numbered page | 1–100; default 10 |
| `Address` | The segments of a canonical address | each segment non-empty, composed (NFC), no `/`, no control character; at most 2,048 bytes written |
| `AddressKey` | The segments lowercased and composed, joined by `/` | derived from an `Address` or a `RequestPath`; equal keys collide |
| `Target` | `Item(ContentId)`, `Term(TermId)`, `Listing(ContentKind)`, `Date { kind, year, month: Option, day: Option }`, `Author { kind, name: IdentityName }` | a date is a valid calendar date; `kind` is dated |
| `Paged` | `Target` and `page: PageNumber` | `PageNumber` 1–999,999 |
| `RequestPath` | The decoded segments of a request below the base path, and whether it was written canonically | the refusals of FR-010 (research R5 step 1) |
| `Malformed` | Why a request names nothing before any lookup: `OutsideBase`, `TooLong`, `BadEncoding`, `EncodedSlash`, `ControlCharacter`, `EmptySegment`, `DotSegment` | — |
| `Resolution` | `Found(Paged, Address)`, `Redirect(Paged, Address)`, `NotFound` | `Redirect`'s address differs from the request's written form |
| `AddressContext` | What an item's address needs besides the item: its ancestors' slugs (hierarchical kinds) and its first category's path (posts) | — |

Functions:
- `Permalinks::item(&ContentItem, &AddressContext, &TimeZoneName) -> Option<Address>`: `None` only
  for an item with no date under a structure with a date token, or with no category under
  `{category}`.
- `Permalinks::term(&TermId) -> Address`, `listing(ContentKind) -> Option<Address>`,
  `date(..) -> Address`, `author(..) -> Address`, `paged(&Address, PageNumber) -> Address`.
- `Permalinks::reserved(&Address) -> Option<Reserved>`: whether an item address has the shape of
  an archive or numbered page (research R7).
- `Permalinks::shape(&RequestPath) -> Option<Paged>`: the date or author archive or numbered page
  a request has the shape of.
- `RequestPath::parse(&str, &BaseAddress) -> Result<RequestPath, Malformed>`.

## `domain::configuration` (changed)

- `SiteConfiguration::{permalinks, with_permalinks}`.
- `ContentType::{base, permalink}` and `Taxonomy::base` (`TaxonomySlug` as default).
- `InvalidValue` gains `BadStructure { reason }` and `SameBase { first, second }`.

## `application`

| Item | Change |
|------|--------|
| `SITE_SCHEMA` | `permalinks` table; `base` and `permalink` in `types.<slug>`; `base` in `taxonomies.<slug>` (research R1) |
| `ProblemCode` | `AddressCollision`, `ReservedAddress`, `NoAddress` (research R7), `BadStructure`, `SameBase` |
| `CheckedContent` | Unchanged shape; `check_content` adds the address problems |
| `IndexedItem.address`, `IndexedTerm.address` | `Option<Address>` and `Address` |
| `IndexBuild.permalinks` | `Permalinks`; `INDEX_SCHEMA_VERSION` = 5 |
| `ContentIndex` | `by_address`, `between`, `by_author` (research R6) |
| `Visitors::{resolve, address}` | `resolve(&RequestPath) -> Result<Resolution, IndexError>`, the request parsed by the caller with the base address; `address(&ContentId) -> Option<Address>` for a visible item |
| `resolve_address` (use case) | `AddressReport { commit, moment, request, resolution }`; `ListError` refusals |
| `ListedItem.address` | `Option<Address>` |

## `adapter-index` tables

Until 2026-12-24. Since then these are records and lists of the index, whose fields and keys are in
specs/030-site-search/data-model.md (AD-118); what is found is the same.

| Table | Key | Value |
|-------|-----|-------|
| `addresses` (new) | `AddressKey` bytes | encoded `Target` (item identity, term identity, or listing kind) |
| `author_items` (new) | kind name, author name, then the `visible` order key | identity |
| item and term records | — | gain the canonical address |
