# Research: Media References and Media Providers

Facts about the code were read on 2026-12-26 at `4f7660db`. What was tried or measured is marked; what must still be measured is said at the end.

## R1. How a reference is written

**Decision**: one type in `domain`, `MediaReference`, with three forms, used in front matter, fields, bodies, components, and settings:

| Form | In front matter | In a body or component |
| ---- | --------------- | ---------------------- |
| Local | `2026/soup.jpg`, below `media/` | `../../media/2026/soup.jpg`, from the file |
| Library | `library:photos/2026/soup.jpg` | the same |
| Elsewhere | `https://…` | the same |

The first two rows of a local medium are as today. `library:` cannot meet a local name: `RepositoryPath` refuses `:` already. The name of a source follows the rule of slugs in ASCII, at most 32 characters. The medium's name has parts between `/`, none empty, `.`, or `..`; no control characters, no `\`; at most 1,024 bytes. In a body it is percent-decoded first, as paths are. `#…` may follow, as for a page of a PDF or a time in a video; `?` may not, as a query belongs to the provider.

**Alternatives**: record files, and `media:`, `assets:`, `plugin:` (discussed with the user; see the spec).

## R2. Texts

**Decision**: a picture is written as a table:

```toml
featured_image = { file = "2026/soup.jpg", alt = "A bowl of soup" }
featured_image = { file = "2026/line.svg", decorative = true }
```

A string alone is still read, and is the problem `missing-alt`, whose help shows the table. So the rule about texts is one check over the whole content, not a reason why an item cannot be read. **This matters**: the index reads old commits to redirect former addresses (feature 15). If an item without a text could not be read, every address before this feature would be forgotten.

In a body: `![A bowl](…)` has a text. `![](…)` has none (FR-008). In HTML, `<img alt="">` is how HTML says *decorative*, and is taken so; `<img>` without `alt` is `missing-alt`. A text of white space only is none. At most 1,000 characters, as an excerpt.

In a component, the plugin's form has the `<img>`. A form must now give it an `alt`: a written one, or values that are required or have a default, so that it cannot be left out. An author who gives such a value as `""` says *decorative*. *(Spec change 4)*

**Fields of the type `media`** take every sort. One whose name ends as a picture needs a text or `decorative`; for any other a string is enough, or a table with a `name`.

## R3. What sort a medium is

**Decision**: by the ending of its name, with the present table of types (`MediaType`). A medium of a source or elsewhere often has a name without an ending. Then the sort is unknown: as a featured image or in a gallery it counts as a picture; in a `media` field it needs `alt`, `decorative`, or `name`, one of which says what it is. *(Spec change 5)*

A known ending of another sort is the problem `wrong-media`.

## R4. Whether local media are there

**Decision**: the check lists `media/` once, by the port that lists `content/`, and compares. It opens no file.

**Measured** on this machine, 50,000 files in 250 folders: listing 0.02 s; opening each and reading 4 KiB 0.6 s. So a check that opened them could break SC-003, and one that lists them does not. Without a reference to a local medium, nothing is listed.

Names are compared as the server does (`same_name`: accents composed). A name that starts with `.`, a link, and what is no file count as not there, as visitors do not get them.

## R5. Width and height of local pictures

**Decision**: read when the index is built, for the pictures that content references, each once; kept with each item in the index. A server that starts on an index that fits reads none. The size is read from the beginning of the file with the crate `imagesize`.

**Reading the beginning out of Git.** A server's index is built from the commit, not from the folder, and Git keeps files compressed. The present way unpacks a file whole. **Measured** on this machine with real JPEG data, 150 files of 3 MB:

| Way | For each photo | 10,000 photos |
| --- | -------------- | ------------- |
| Unpack whole, as today | 7 ms | 70 s, more than the 60 s that the constitution gives a large rebuild |
| First 64 KiB, from a pack | 0.23 ms | 2.3 s |
| First 64 KiB, from a loose file | 0.18 ms | 1.8 s |

So `SiteRepository` gets `beginning`. It uses what `gix` offers (`gix::zlib`, and the pack's index), so no crate is added. Git may keep a file as its difference from another; only then is it unpacked whole.

First 64 KiB are read. If the size is not within them, as with a large colour profile, 1 MiB is. A picture of more than 64 MiB has no width and height, however Git keeps it: the result must not depend on how a clone is packed (FR-029).

**The crate**:

| Candidate | Finding |
| --------- | ------- |
| `imagesize` 0.15 | No dependencies, no `unsafe`, MIT, 70 million downloads, release of July 2026, no RustSec advisory. **Tried**: right for JPEG, PNG, GIF, and HEIC. 200,000 random damages to each of 9 pictures gave no panic with overflow checks on. **One owner**: III.3 asks for more than one maintainer, so it needed the user's explicit approval, given on 2026-12-26 |
| `image` 0.25 | Many maintainers. **Tried**: brings 20 crates, two versions of `miniz_oxide`, which `deny.toml` refuses, and no AVIF or HEIC without a C library |
| Our own | About 400 lines for the same formats, which III.1 tells us not to write |

Switched on: JPEG, PNG, GIF, WebP, AVIF and HEIC, BMP, ICO. An SVG has no size in this sense.

**Where**: a port `PictureReader` in `application`, implemented in `adapter-markup`, which already reads the foreign formats that authors use. `domain` and `application` stay free of the crate, as it can also open files.

**Turned photos**: a telephone stores a photo sideways, with a note (EXIF orientation) that browsers follow. `imagesize` ignores the note in a JPEG. A pure function in `domain` reads it; with a turn of 90 or 270 degrees, width and height change places. Without this, such photos would be shown stretched.

A picture whose size cannot be read has none, and that is no problem of the content.

## R6. A provider is data

**Decision**: a plugin declares in its manifest how names become addresses. No code of it runs, as for components (AD-145):

```toml
[capabilities.serve-media]
need = "required"

[media]
description = "Photos and files kept with PhotoCloud"
address = "https://{account}.photocloud.example/{name}"

[media.variants]
widths = [320, 640, 1280, 2560]
address = "https://{account}.photocloud.example/w_{width}/{name}"

[media.local]
address = "https://{account}.photocloud.example/fetch/w_{width}/{address}"

[media.values.account]
description = "The name of your account"
```

**Why data**: the address of each picture is needed for each page and each listing. Code would run once for each, or its answers would have to be kept; it could fail, differ by moment (XI), and need a budget. **What data cannot do**: addresses with a signature. Services that need these are left out for now (TD-66).

**Checked once for each source**, when a site is loaded: `{name}`, `{width}`, and `{address}` may not be in the host; values have only ASCII letters, digits, `.`, `_`, `-`; the result is `https`, without a user or a port. So the host is the same for all media of a source, and is compared with the grant once. `{name}` is percent-encoded part by part. No reference can then lead to another host (FR-017, SC-007).

## R7. What the site says

**Decision**:

```toml
# site.toml
[library.photos]
plugin = "acme/photocloud"
values = { account = "regatta" }

# policy/grants.toml
[grants."acme/photocloud"]
capabilities = ["serve-media"]
media = ["regatta.photocloud.example"]
```

The values are beside the source, and not among the plugin's settings (29), as FR-016 said. Two sources of one provider need two accounts (FR-021), which settings of a plugin cannot say. And settings may differ between environments, while the addresses are in the index of a commit. *(Spec change 1)*

At most 32 sources. `media.variants = "photos"` in `site.toml` lets that source make the variants of local pictures (FR-022). The service then loads them from the site, so this works only where the site can be reached from outside.

## R8. When a provider cannot be used

**Decision**: a source has a plugin that is not installed, not sound, not trusted, not granted `serve-media` or the host, or that is no provider: then every medium of it leads nowhere. A picture is then its text, as an image that leads nowhere is today; an attachment is its name. `whisper validate` gives the notice `library-not-usable` with the reason, the number of items, and the first places.

**Quarantine** is for code that fails. A provider has none that runs, so a plugin in quarantine goes on providing addresses. *(Spec change 2)*

## R9. What the HTML of a body gets

**Decision**: `Source` gets one question more, `picture(document, written)`: the width, height, and variants of the picture there. For an `<img>` that the author gave no `width`, `height`, or `srcset`, the step that answers addresses adds them. The sanitizer comes after it, as today, and permits all of them already.

- `srcset` has the variants that are narrower than the picture, and the picture itself if its width is known. If it is not known, all variants are offered. *(Spec change 3)*
- No variants for SVG, GIF, and APNG: they need none or would stop moving.
- No `sizes`: the browser then takes the width of the window. On a telephone that is right (SC-006). On a large screen it loads more than a narrow column needs, and never more than today (TD-67).
- An author's own `width`, `height`, or `srcset` stays, and then nothing is added.

`width` and `height` need `height: auto` in a theme's style, or the picture is stretched. The default theme has it; the built-in pages and the starter get it, and the guide says it.

## R10. What is kept in the index

**Decision**: for each item, the facts of the local media that it references: path, size in bytes, width, height. They are needed again when a page is made: for the featured image, the gallery, and a body whose links changed with the moment. Nothing about them is kept in the memory of a server. They are part of the record of the item, not of its HTML: listings and pages read that record anyway, so no page needs one more read.

The build record gets a digest of the sources and their addresses, so a changed provider or grant makes the index anew, as changed components do. Index schema 15.

The search gets the texts and captions of the featured image and gallery, and the names of attachments (FR-011). Texts in bodies are searched today.

## R11. What themes get

**Decision**: the host interface becomes 0.3.14. All that is there stays:

| Value | What it is |
| ----- | ---------- |
| `item.image`, `item.fields.<name>` | The address, as today |
| `item.picture` | The featured image as a *medium* |
| `item.gallery`, `item.attachments` | Lists of media |
| `item.media.<name>` | A field of the type `media` as a medium, or a list |

A *medium* has `address`, `alt`, `decorative`, `caption`, `name`, `type`, `size`, `width`, `height`, and `variants`, each with `address` and `width`; as far as they are known.

`{{ item.picture|picture(sizes="50vw", class="wide") }}` gives the whole `<img>`, right for every sort of source. For a medium that leads nowhere it gives the text.

`{{ one.size|file_size }}` gives `12 KB`. *(Added while implementing: templates cannot calculate, and the default theme shows the size of each attachment.)*

**Alternatives**: `item.image` as a medium (every module and template made for 0.3 that prints it would break; 0.4.0 would refuse all present extensions).

## R12. Default theme and built-in pages

Both show the featured image with its text, the gallery as a list of figures after the text, and attachments as a list of links with type and size. The default theme changes, so **the user signs it again**, as with features 32 to 35. If items have a gallery or attachments and no template of the theme names them, `validate` gives the notice `media-not-shown`. A theme that answers with code gets no such notice, as the host cannot see what it reads.

## R13. Settings of extensions

Settings of the type `media` (29) take `library:…` too, and `validate` checks local ones as in content, so that a logo can be with a service. They are resolved when a server starts, as today. They have no text: a theme's template gives it.

## R14. Tools

- **`whisper library list`**: each source with its plugin, its host, whether it can be used and why not, and how many items use it.
- **`extension validate` and `install`** say that a plugin provides media, from which host, and which lines the policy and `site.toml` need.
- **`extension test`**: a test with `component`, which is a piece of Markdown, can have `library`, the values of a source named `test`. The host shows it as a site would.
- **`extension new --media`** makes a project of a provider in each language, with such a test.

## Measured before the code (T002)

- **WebP and AVIF**: `imagesize` gives the right size for WebP, lossy and lossless (written by Chromium, 1234 × 567), and AVIF (written by macOS, 1200 × 1200), in 24 to 215 µs. With 200,000 random damages and every cut of each of the three, with checks of overflow on, there was no panic and none took more than 50 ms.
- It heeds the turn that HEIC and AVIF files note themselves; that of a JPEG is ours (`turned`).
- A file cut within its list of sizes could give the smaller size of a part. So the adapter gives none when it had to read to the end of the beginning.
- **`srcset` without `sizes`**: Chromium with a window 390 pixels wide takes the variant of 640 at a density of 1, and that of 1,280 at 3. With 1,280 pixels it takes the variant of 1,280 at 1, and the picture itself at 3.

## Still to measure

Whole pages of SC-004 with 20 pictures each, the time to check and to index the site of SC-003, and a million random references (SC-007), in T027 and T034.
