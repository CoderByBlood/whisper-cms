# Library Contract: Permalinks and URL Resolution

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public signatures added or changed. Types are in [data-model.md](../data-model.md); every error
and rule below is tested through these signatures only (Principle XVI).

## `domain::address` (new)

```rust
impl Structure { pub fn parse(text: &str) -> Result<Self, InvalidValue>; }
impl Segment { pub fn new(text: &str) -> Result<Self, InvalidValue>; }
impl PerPage { pub fn new(value: u8) -> Result<Self, InvalidValue>; }

impl Permalinks {
    pub fn new(settings: PermalinkSettings, types: &ContentTypes, taxonomies: &Taxonomies)
        -> Result<Self, InvalidValue>;
    pub fn item(&self, item: &ContentItem, context: &AddressContext, zone: &TimeZoneName)
        -> Option<Address>;
    pub fn term(&self, term: &TermId) -> Address;
    pub fn listing(&self, kind: ContentKind) -> Option<Address>;   // None for pages
    pub fn target(&self, target: &Paged) -> Address;               // archives and pages too
    pub fn reserved(&self, address: &Address) -> Option<Reserved>;
    pub fn shape(&self, request: &RequestPath) -> Option<Paged>;
}

impl Address {
    pub fn key(&self) -> AddressKey;
    pub fn written(&self, base: &BaseAddress) -> String;           // percent-encoded, trailing /
}

impl RequestPath {
    pub fn parse(request: &str, base: &BaseAddress) -> Result<Self, Malformed>;
    pub fn key(&self) -> AddressKey;
    pub fn split_page(self, page_base: &Segment) -> (Self, Option<PageNumber>);
}
```

- `Structure::parse` refuses every structure of FR-004 with `InvalidValue::BadStructure` naming
  the reason; `Permalinks::new` refuses `{category}` outside posts and equal bases
  (`InvalidValue::SameBase`).
- `Permalinks::item` is total on valid items: `None` only as data-model.md says. Property tests:
  for generated items and settings, `item` then `RequestPath::parse(written)` gives the same key;
  `written` is canonical (parsing it and writing again is the identity); the address of a valid
  item is never `reserved`.
- `RequestPath::parse` refuses every case of `Malformed` and accepts every written address;
  requests over 2,048 bytes are refused before decoding.

## `application`

```rust
pub const INDEX_SCHEMA_VERSION: u32 = 5;

pub trait ContentIndex {
    // … existing methods …
    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError>;
    fn between(&self, moment: Timestamp, kind: ContentKind, from: Timestamp, until: Timestamp,
        offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;
    fn by_author(&self, moment: Timestamp, kind: ContentKind, author: &IdentityName,
        offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;
}

impl<I: ContentIndex> Visitors<'_, I> {
    pub fn resolve(&self, request: &RequestPath) -> Result<Resolution, IndexError>;
    pub fn address(&self, id: &ContentId) -> Result<Option<Address>, IndexError>;
}

pub fn resolve_address<S: IndexStore>(store: &S, checked_out: &CommitId, rules: SiteRules<'_>,
    permalinks: &Permalinks, base: &BaseAddress, request: &str, moment: Timestamp)
    -> Result<AddressReport, ListError>;
pub fn check_content(..) -> CheckedContent;   // adds address-collision, reserved-address, no-address
```

- `by_address`: the target stored for the key, or `None`.
- `between`: the items of a dated `kind` visible at `moment` whose date is in `[from, until)`,
  newest first as `visible` orders them; empty for a hierarchical kind.
- `by_author`: the items of a dated `kind` by `author` visible at `moment`, newest first.
- `Visitors::resolve` takes a request already parsed with the site's base address, so a malformed
  request never reaches it, and follows research R5 steps 2–6: a hidden item, an empty date or author archive or
  listing (but for the listing of the posts, since feature 32), an unknown term, a page beyond the last, and a malformed request are `NotFound`, alike;
  a request written otherwise than its target's canonical address is `Redirect`. The same index,
  moment, and request always give the same resolution.
- The `index_store` conformance suite checks `by_address`, `between`, and `by_author` against a
  reference over generated items on `FakeIndexStore` and `SiteIndex`, with a broken fake per rule;
  a `resolve` suite compares every resolution with a reference model built from the files (SC-002).

## `testkit`

- `FakeIndexStore` implements the new methods, with `Failure` cases as before.
- `conformance::index_store` gains addresses, date ranges, and authors;
  `content::sample_permalinks` gives settings for each WordPress structure of SC-005.
