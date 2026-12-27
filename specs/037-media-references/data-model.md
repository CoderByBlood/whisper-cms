# Data Model: Media References and Media Providers

## References, in `domain::media`

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `LibraryName` | text | 1–32 lowercase ASCII letters, digits, and `-`; a letter first; no `-` at the end |
| `MediumName` | text | 1–1,024 bytes; parts between `/`, none empty, `.`, or `..`; no `\`, no control characters |
| `MediaReference` | `Local(RepositoryPath)`, `Library(LibraryName, MediumName)`, `Address(String)` | Replaces `FeaturedImage`; keeps what was written |
| `Alt` | `Text(MediaText)`, `Decorative`, `Missing` | `MediaText`: 1–1,000 characters, not only white space |
| `Medium` | `reference`, `alt`, `caption`, `name`, `width`, `height` | `caption` at most 1,000, `name` at most 200 characters; width and height both or neither, 1–65,535, only for what is not local |
| `Gallery` | `Vec<Medium>` | At most 200; that they are pictures is part of the content check |
| `Attachments` | `Vec<Medium>` | At most 50 |
| `Sort` | `Picture`, `Other`, `Unknown` | From the ending of the name |
| `PictureSize` | `width`, `height` | In pixels, 1–65,535 each; as shown, after `turned` |
| `LocalFacts` | `path`, `bytes`, `pixels: Option<PictureSize>` | From the file of the commit; no `pixels` for what is no picture, has more than 64 MiB, or cannot be read |

## Providers

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `AddressForm` | parts: text or place | [Rules](contracts/configuration.md#a-provider) |
| `MediaProvider` | `description`, `address`, `variants`, `local`, `values` | In `Manifest::media`, only for plugins |
| `Variants` | `widths`, `address` | 1–10 widths, 16–8,192, rising |
| `LibrarySource` | `name`, `plugin`, `values` | In `SiteConfiguration`; at most 32 |
| `MediaHosts` | host names | In a grant, with `serve-media` |
| `Library` | by name: a source that can be used, or why not; the one for local pictures | What a site has; `digest()` for the index |
| `Shown` | `address`, `pixels`, `variants` | What `Library` and `LocalFacts` say of a reference |

## Files

| Type | Where | Fields |
| ---- | ----- | ------ |
| `Beginning` | application | `bytes`, at most as many as asked, and `whole`, the size of the file in bytes |

## Changed

| Type | Change |
| ---- | ------ |
| `Details` | `featured_image: Option<Medium>`, `gallery`, `attachments` |
| `FieldValue::Media` | A `Medium` |
| `LinkTarget` | `Library { source, name, suffix }` |
| `Capability` | `ServeMedia` |
| `SiteRules` | `library: &Library` |
| `CheckedContent` | `notices` about media, and `media`, the files that were listed |
| `IndexedItem` | `media: Vec<LocalFacts>`, sorted by path, each once |
| `IndexBuild` | `library: Fingerprint`; schema 15 |
| Names that no taxonomy can have | `gallery`, `attachments` |

## From a reference to what visitors get

1. It is read; what is no reference is a problem of the item.
2. The check looks for its text (R2), its sort (R3), its file or source (R4, R8).
3. The index keeps the facts of local media and the finished HTML of the body.
4. For a page, `Library` makes the address and variants. A source that cannot be used gives none: the text or name stays.
