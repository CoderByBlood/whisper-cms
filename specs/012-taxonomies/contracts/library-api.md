# Library Contract: Taxonomies

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

The public items this feature adds or changes, and the behavior their tests check. Types are in
[data-model.md](../data-model.md).

## `domain::content`

```rust
impl Taxonomies {
    pub const MAX_DECLARED: usize = 32;
    pub fn new(declared: Vec<Taxonomy>, default_category: Option<TermPath>)
        -> Result<Self, InvalidValue>;
    pub fn get(&self, slug: &TaxonomySlug) -> Option<&Taxonomy>;
    pub fn iter(&self) -> impl Iterator<Item = &Taxonomy>;        // built-ins, then by slug
    pub fn for_kind(&self, kind: ContentKind) -> impl Iterator<Item = &Taxonomy>;
    pub fn default_category(&self) -> Option<&TermPath>;
}

impl TermPath {
    pub const MAX_DEPTH: usize = 10;
    pub fn new(text: &str) -> Result<Self, InvalidValue>;
    pub fn parent(&self) -> Option<TermPath>;
    pub fn last(&self) -> &Slug;
    pub fn depth(&self) -> usize;
    pub fn is_within(&self, ancestor: &TermPath) -> bool;          // itself or below
}

impl TermSet {
    pub fn check(
        taxonomies: &Taxonomies,
        definitions: Vec<(TaxonomySlug, Vec<Term>)>,
        items: &ContentSet,
    ) -> (Self, Vec<TermConflict>);
    pub fn terms(&self, taxonomy: &TaxonomySlug) -> impl Iterator<Item = &Term>;
    pub fn item_terms(&self, id: &ContentId) -> &[TermId];
    pub fn holding(&self, term: &TermId) -> impl Iterator<Item = &ContentId>;
}
```

- `TermSet::check` is deterministic: the same input in any order gives the same set and the same
  conflicts, sorted by definition file and path, then by item identity (property test).
- A conflicted definition is left out of the set; a conflicted reference is left out of the item's
  terms. The set is still usable, so every problem of a site is reported in one check.
- `holding` counts each item once, whatever number of its terms are below `term`.

## `application::content`

```rust
pub fn check_content(files, front_matter, metrics, repository, zone, taxonomies: &Taxonomies,
                     policy) -> CheckedContent;               // gains `taxonomies`
pub fn validate_content_file(id, path, bytes, front_matter, zone, taxonomies: &Taxonomies)
    -> Result<ContentFile, Invalid>;                          // gains `taxonomies`
pub struct CheckedContent { pub set: ContentSet, pub terms: TermSet, pub invalid: Option<Invalid> }
```

- Every rule of research R2 and R3 is reported with file, line, column, setting, and help.
  `docs/guide/content.md` lists each problem; a test checks it lists every new code.
- A site with no taxonomy files, no declarations, and no term fields checks exactly as before.

## `application::configuration`

`validate_site` reads `taxonomies` and `site.default_category` (research R1), with every problem at
its key.

## `application::index`

```rust
pub const INDEX_SCHEMA_VERSION: u32 = 3;

pub trait IndexRebuild {
    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError>;   // new
}

pub trait ContentIndex {
    /// The terms of `taxonomy`, in path order.
    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError>;
    /// The term `id`.
    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError>;
    /// At most `limit` items of `kind` holding `term` or a descendant, visible at `moment`, from
    /// `offset`: posts newest first (as `visible_posts`), pages by path. Empty for an unknown term.
    fn term_items(&self, moment: Timestamp, term: &TermId, kind: ContentKind,
                  offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;
    /// At most `limit` posts visible at `moment` holding every one of `terms` (each counting its
    /// descendants), newest first, from `offset`. Empty when `terms` is empty or names an unknown
    /// term.
    fn filtered_posts(&self, moment: Timestamp, terms: &[TermId],
                      offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;
}
```

- `rebuild_index` takes `taxonomies`, puts every term of the `TermSet`, each item with its terms,
  and records `taxonomies` in the build.
- `encode_item` and `decode_item` carry `terms`; a record whose terms are unsorted, repeated,
  or invalid is `Damaged`. (Whether a taxonomy classifies the item's kind is the file check's rule:
a record cannot tell it, as `decode_item` is not given the build's taxonomies.) `encode_term` and
  `decode_term` are new, with the same round-trip property test.
- `snapshot` gains every term, each term's items of each kind and the filters of every pair of terms
  holding a common post, at each moment it already uses, so the equivalence gate covers them.

## `application::visibility`

```rust
impl<I: ContentIndex> Visitors<'_, I> {
    pub fn term(&self, taxonomy: &TaxonomySlug, reference: &str)
        -> Result<Option<IndexedTerm>, IndexError>;      // a path, or a slug naming one term
    pub fn archive(&self, term: &TermId, kind: ContentKind, offset: u64, limit: u64)
        -> Result<Vec<ContentId>, IndexError>;
    pub fn filtered(&self, terms: &[TermId], offset: u64, limit: u64)
        -> Result<Vec<ContentId>, FilterError>;          // FilterError::TooManyTerms beyond 8
    pub fn item_terms(&self, id: &ContentId) -> Result<Option<Vec<TermId>>, IndexError>;
}

pub fn list_terms(index, commit, zone, taxonomies, moment) -> Result<TermListing, ListError>;
```

- A term is found whatever its items' visibility, but `Visitors::term` gives the counts of the items
  visible at its moment, not the index's totals, so no answer counts a hidden item (FR-010);
  `item_terms` is `None` for a hidden item, exactly
  as for a missing one (FR-010).
- `list_terms` refuses an index of another commit, time zone, or taxonomy declarations, and runs in
  span `whisper.taxonomy.list`.

## `testkit`

- `FakeIndexStore` implements the new methods by scanning, as the reference.
- `conformance::index_store` checks `terms`, `term`, `term_items`, and `filtered_posts` against a
  reference computed from every item and term, at every moment of `moments()`, in windows of 1, 2,
  and 7; each with its own verdict. `testkit/tests` has a broken fake for each rule (descendants
  left out, hidden included, an item twice, filter as "any", wrong page order).
- `content::sample_indexed_items` gains terms; `sample_indexed_terms()` and
  `sample_taxonomies()` are new: nested categories, tags, a custom flat taxonomy for posts and
  pages, an undefined tag, and a term holding only hidden items.
