# Contract: Library

| Item | Behaviour |
| ---- | --------- |
| `domain::media::MediaReference::parse(text) -> Result<Self, InvalidValue>` | Reads the three forms of front matter. Pure |
| `LinkTarget::in_file(file, written, used)` | Also gives `Library`. All else as before |
| `domain::media::Sort::of(name)` | From the ending. Pure |
| `domain::media::turned(head) -> bool` | Whether a JPEG that begins with `head` is shown turned by 90 or 270 degrees. Pure, total, linear |
| `AddressForm::parse(text, places) -> Result<Self, AddressProblem>` | Every rule of [a provider](configuration.md#a-provider). Pure |
| `Library::new(sources, plugins) -> Library` | Each source with what it can do or why it cannot be used. Pure; the same whatever the order |
| `Library::granted(name, source, provider) -> Result<Library, NotUsable>` | One source whose hosts count as granted, for the tests of a plugin. Pure |
| `Library::shown(reference, pixels, base) -> Option<Shown>` | Address, width and height, and variants; `None` for a source that cannot be used. Pure and total |
| `Library::digest()` | Changes when any address would |
| `application::media::site_library(ports, top, policy, site) -> Library` | Of the sound, trusted, and granted plugins. Reads nothing if the site names no source |
| `application::media::list(library, content) -> Vec<ListedSource>` | `whisper library list` |
| `application::themes::media_not_shown(…)` | The notice `media-not-shown` |
| `application::content::check_content` | Also checks all references. Lists `media/` only if something local is referenced, and opens no file in it but a local `site.icon`, whose beginning it reads (since feature 38) |

## Ports, changed

| Port | Change |
| ---- | ------ |
| `PictureReader::size(beginning) -> Option<PictureSize>` | **New port**, implemented by what also is the `ContentMarkup`, so a rebuild gets both as one: width and height as stored, from the first bytes of a picture. Pure and total |
| `SiteRepository::beginning(commit, path, most) -> Result<Beginning, TreeReadError>` | New: at most `most` first bytes of a file, and its whole size. The same however Git keeps the file |
| `ContentFiles::beginning(path, most) -> Result<Beginning, ReadError>` | New: the same for a folder and for a commit. Follows no link |
| `ContentMarkup::inspect` | The report has the pictures: the text or that there is none, the place, and whether it stands alone in a link |
| `Source::picture(document, written) -> Option<Shown>` | New, with `None` as default. Asked for each `<img>` whose address leads somewhere |
| `TemplateEngine::never_named(templates, words) -> Vec<&str>` | New: those of `words` that no template names, for the notice `media-not-shown` |
| `IndexRebuild`, `ContentIndex` | An `IndexedItem` has `media`; part of the digest |

Promises for the suites: `markup`: a picture for which `picture` gives `None` is as before; an author's `width`, `height`, or `srcset` stays; an address of `Shown` is never markup. `content_files` and `repository`: the beginning is that of the whole file, for loose files, packs, and files kept as a difference; an empty file gives nothing; a link is refused. `picture_reader`: known pictures of each format; a damaged, empty, or cut one gives no size and never a panic.

One new port, with a fake and a suite in `testkit`. No `dyn`.
