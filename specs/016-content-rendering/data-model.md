# Data Model: Content Rendering Pipeline

## `domain::html` (new)

| Type | What it holds | Rules |
|------|---------------|-------|
| `ElementName` | A permitted-list element name | lowercase; an element HTML has; not one of the refused (research R8); `known` tells which names HTML has, so that messages name no others |
| `AttributeName` | An attribute name | 1–64 of `a–z`, `0–9`, `-`; not `on…`, `srcdoc`, `ping`, `http-equiv`; `known` as for elements |
| `PermittedHtml` | `elements: BTreeMap<ElementName, BTreeSet<AttributeName>>`, `everywhere: BTreeSet<AttributeName>` | the built-in list and the site's additions; at most 100 additions of elements, 100 attributes each; `additions` gives the fingerprint its lines, and `permits_style` and `style_properties` what an inline style may set |
| `AddressUse` | `Link`, `Load`, or none, of an attribute | by attribute name (research R8) |
| `Anchor` | A heading's anchor | from text (research R7) |
| `OutlineEntry` | `level: 1–6`, `text: String`, `anchor: Anchor` | |
| `RenderedContent` | `html: String`, `outline: Vec<OutlineEntry>` | `html` has been through the sanitizer |

Built in: `a abbr b bdi bdo blockquote br caption cite code col colgroup dd del details dfn div dl dt
em figcaption figure h1–h6 hr i img ins kbd li mark ol p pre q rp rt ruby s samp section small span
strong sub summary sup table tbody td tfoot th thead time tr u ul var wbr`, and `input` as a disabled
checkbox. Attributes everywhere: `id`, `lang`, `dir`, `title`. By element: `a` `href`; `img` `src`,
`srcset`, `sizes`, `alt`, `width`, `height`; `td`, `th` `align`, `colspan`, `rowspan`, and `scope` on
`th`; `ol` `start`, `reversed`, `type`; `li` `value`; `details` `open`; `time`, `del`, `ins`
`datetime`; `q`, `blockquote`, `del`, `ins` `cite`; `col`, `colgroup` `span`; `code` `class`, only
`language-…`; and the classes and labels of footnotes.

## `domain::content` (changed)

| Type | What it holds |
|------|---------------|
| `LinkTarget` | `Anchor(String)`, `Site(String)`, `Elsewhere(String)`, `ContentFile { path: RepositoryPath, suffix }`, `Media { path: RepositoryPath, suffix }`; `suffix` is the query and anchor |
| `LinkError` | `Scheme`, `Insecure`, `Credentials`, `Outside`, `NotAContentFile`, `NotMedia`, `Malformed` |

`LinkTarget::of(item: &ContentId, written: &str, used: AddressUse)` is total: each text gives one
of these. `LinkTarget::Media` is an address `<base path>media/<path>`, percent-encoded.

## `domain::address` (changed)

`Reserved::Media`: an item's address below `/media/`. A page at exactly `/media/` is allowed, since no file is there.

## `domain::configuration` (changed)

`SiteConfiguration::{html, with_html}`, a `PermittedHtml`. Fingerprint lines only for additions, so a
site without them keeps its fingerprint.

## `application`

| Type | What it holds |
|------|---------------|
| `MarkupReport` | `links: Vec<FoundLink>`, `refused: Vec<RefusedHtml>`, `excess: Option<Excess>` |
| `FoundLink` | `written: String`, `used: AddressUse`, `position: Position` |
| `RefusedHtml` | `what: Refused` (`Element`, `Attribute`, `StyleProperty`, `Unfinished`; with known names only), `position: Position` |
| `Excess` | `Nesting`, `Attributes`, `Formatting`, `Text`: which limit of research R3 |
| `LinkAnswer` | `Leads(String)` or `Nowhere` |
| `Formats<'a, F, M>` | `front_matter: &'a F`, `markup: &'a M` |
| `SiteRules` | gains `html: &PermittedHtml` |
| `ContentReport` | `commit`, `moment`, `id: ContentId`, `rendered: RenderedContent` |
| `RenderError` | `List(ListError)`, `NotFound`, `TooComplex(Excess)`; `kind()` names each for reports and telemetry |

## Problem codes (new)

`unknown-link`, `bad-link`, `html-not-permitted`, `too-complex`. `insecure-address`,
`credential-in-address`, `reserved-address`, and `invalid-value` are used again.

## Content index

Unchanged: schema version 7.
