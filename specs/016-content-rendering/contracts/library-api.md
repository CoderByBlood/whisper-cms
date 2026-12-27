# Library Contract: Content Rendering Pipeline

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public signatures added or changed. Types are in [data-model.md](../data-model.md); every error and
rule below is tested through these signatures only (Principle XVI).

## `domain`

```rust
impl ElementName { pub fn parse(text: &str) -> Result<Self, InvalidValue>; pub fn known(name: &str) -> Option<&'static str>; }
impl AttributeName {
    pub fn parse(text: &str) -> Result<Self, InvalidValue>;
    pub fn address_use(&self) -> Option<AddressUse>;
    pub fn known(name: &str) -> Option<&'static str>;
}
impl PermittedHtml {
    pub fn built_in() -> Self;
    pub fn with(self, everywhere: BTreeSet<AttributeName>,
        elements: BTreeMap<ElementName, BTreeSet<AttributeName>>) -> Result<Self, InvalidValue>;
    pub fn address_use(name: &str) -> Option<AddressUse>;
    pub fn style_properties() -> impl Iterator<Item = &'static str>;
    pub fn permits(&self, element: &str) -> bool;
    pub fn permits_attribute(&self, element: &str, attribute: &str, value: &str) -> bool;
}
impl Anchor { pub fn of(heading: &str) -> Self; pub fn numbered(&self, number: u32) -> Self; }
impl LinkTarget {
    pub fn of(item: &ContentId, written: &str, used: AddressUse) -> Result<Self, LinkError>;
}
```

## `application`

```rust
/// A source format: what a body holds, and its safe HTML.
pub trait ContentMarkup {
    fn inspect(&self, body: &str, permitted: &PermittedHtml) -> MarkupReport;
    fn render(&self, body: &str, permitted: &PermittedHtml,
        answer: impl FnMut(&str, AddressUse) -> LinkAnswer) -> Result<RenderedContent, Excess>;
}

pub fn check_content(files, formats: Formats<'_, F, M>, metrics, repository, rules, policy)
    -> CheckedContent;
pub fn rebuild_index(repository, configurations, formats: Formats<'_, F, M>, store, metrics, rules,
    policy) -> Result<Rebuilt, RebuildError>;
pub fn render_content<S: IndexStore>(store: &S, markup: &impl ContentMarkup, checked_out: &CommitId,
    rules: SiteRules<'_>, id: &ContentId, moment: Timestamp) -> Result<ContentReport, RenderError>;
impl<I: ContentIndex> Visitors<I> {
    pub fn render(&self, markup: &impl ContentMarkup, rules: SiteRules<'_>, item: &IndexedItem)
        -> Result<Result<RenderedContent, Excess>, IndexError>;
}
```

### `ContentMarkup` (conformance suite in `testkit`)

1. Both methods are pure: the same arguments give the same result.
2. `inspect` finds every address and every element and attribute that is not permitted, in order,
   with its line and character counted from the start of the body.
3. `render` asks `answer` once for each address, with the text as written; `srcset` gives one address for each candidate.
4. `Leads(a)` puts `a` in the result. `Nowhere` leaves the link's content, or the image's alternative
   text, and nothing else of the element.
5. The result holds only what `permitted` permits, and rendering it again as HTML changes nothing.
6. Every heading has an identifier, unique in the result, and the outline lists them in order.
7. `render` fails exactly when `inspect` gives an `excess`, with the same one.
8. A body that `inspect` reports nothing about loses no element or attribute in `render`.
9. An empty body gives an empty result.

### `render_content`

Refuses as `list_content` does (index missing, of another commit, or of another configuration). It
renders hidden items too, and always afresh. A server renders with `Visitors::render` only before the moment from which
the HTML that the index stores is right (since 2026-12-24, AD-123).
Links are answered for the moment, whoever asks, so an operator sees what visitors will.
It gives components in their plain form (since 2026-12-26, AD-147). It reads the index only.
