# Library Contract: Redirects

Public signatures added or changed. Types are in [data-model.md](../data-model.md); every error and
rule below is tested through these signatures only (Principle XVI).

## `domain::redirect` (new)

```rust
impl Destination {
    pub fn site(address: Address) -> Self;
    pub fn parse(text: &str, base: &BaseAddress) -> Result<Self, InvalidValue>;
    pub fn written(&self, base: &BaseAddress) -> String;
}
impl Declared {
    pub fn source(text: &str, base: &BaseAddress) -> Result<Address, InvalidValue>;
    pub fn new(from: Address, to: Destination, permanent: bool, below: bool)
        -> Result<Self, InvalidValue>;
    pub fn covers(&self, key: &AddressKey) -> bool;
    pub fn destination(&self, address: &Address, slash: bool) -> Destination;
}
impl Redirects {
    pub fn new(automatic: bool, declared: Vec<Declared>) -> Result<Self, Vec<RedirectError>>;
    pub fn covering(&self, key: &AddressKey) -> Option<&Declared>;
    pub fn digest(&self, base: &BaseAddress) -> Fingerprint;
}
impl StoredRedirect {
    pub fn new(address: Address, declared: Option<Declared>, holders: Vec<Holder>)
        -> Result<Self, InvalidValue>;
}
```

- `Declared::destination`: `to`, with what `address` has below `from` appended; a trailing `/`
  is kept as the request has it, so files below a folder can be redirected too.
- `Redirects::covering`: the redirect from exactly `address`, or the nearest `below` one above it.
- `Redirects::new` refuses loops and chains of more than 10 redirects (research R6). Property tests
  compare it with following generated requests one by one: with an accepted set, every request
  ends.

## `application`

```rust
pub trait SiteRepository {
    // … existing methods …
    fn line(&self, tip: &CommitId) -> Result<Vec<LineCommit>, GitError>;
    fn changed_files(&self, commit: &CommitId, before: Option<&CommitId>, under: &[RepositoryPath])
        -> Result<Vec<FileChange>, GitError>;
    fn read_blob(&self, blob: &BlobId, limit: u64) -> Result<Vec<u8>, TreeReadError>;
}
pub trait IndexRebuild {
    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError>;
}
pub trait ContentIndex {
    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError>;
    fn redirects(&self, after: Option<&AddressKey>, limit: u64)
        -> Result<Vec<StoredRedirect>, IndexError>;
}

pub fn former_addresses(repository: &impl SiteRepository, files: &impl ConfigurationFiles,
    front_matter: &impl FrontMatter, tip: &CommitId) -> Result<FormerAddresses, GitError>;
pub fn rebuild_index(.., files: &impl ConfigurationFiles, ..) -> Result<Rebuilt, RebuildError>;
pub fn list_redirects<S: IndexStore>(store: &S, checked_out: &CommitId, rules: SiteRules<'_>,
    moment: Timestamp) -> Result<RedirectReport, ListError>;
```

- `line`: oldest first, ending with `tip`; `GitError::Damaged` when a commit of it is missing.
- `changed_files`: files under `under` whose blob differs, sorted by path; every file when `before`
  is `None`. Links and submodules count as absent.
- `former_addresses`: research R3 and R4. A pure function of the repository and `tip`. Contents of
  earlier commits never make it fail; only an unreadable repository does.
- `rebuild_index` calls it only when `automatic_redirects` is true and the line has an earlier
  commit.
- `Visitors::resolve`: research R5; everything feature 14 promised for found, canonical, and hidden
  addresses still holds.

## `testkit`

- `FakeRepository` gains the three reads and commits with a given time; `FakeIndexStore` gains the
  redirect methods. The repository and `index_store` conformance suites cover them, with a broken
  fake per rule.
- `resolution::former_reference`: every commit of a generated history computed in full, then the
  rules of FR-001 to FR-005 applied literally (SC-004).
