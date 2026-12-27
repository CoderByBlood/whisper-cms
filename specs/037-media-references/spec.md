# Feature Specification: Media References and Media Providers

**Feature Branch**: `037-media-references`

**Created**: 2026-12-26

**Status**: Approved

**Input**: User description: "Feature 37. Media references and media providers — Let content reference media through typed media references (featured images, galleries, attachments), with alt text required for images. Storing, delivering, and transforming media is done by media-provider plugins, which can use local files or an external media service. The core defines the media-provider extension point and validates references; image variants and other digital asset management stay with extensions. (Constitution IX)"

**Terms**: *Visible*, *moment*, and *address* are those of features 11 and 14; the *body* of an item is that of feature 09; a *plugin*, a *theme*, and what a site *grants* are those of features 20 to 26; a *service* is that of feature 28. A *medium* is a picture, a sound, a video, or any other file that content shows or offers. A *local* medium is a file in the repository's `media/` folder. A *media reference* is the place in content that names a medium. The *text* of a picture is what is read out or shown to those who do not see it (alt text). A picture is *decorative* if it tells a reader nothing. A *media service* keeps media outside the repository, with its own tools to add and manage them. A *media provider* is a plugin that knows how visitors get the media of a service. A *source* is the name that a site gives to a provider it uses, such as `photos`. Any of these holds media of every sort: pictures, sounds, videos, and other files. A *variant* is another form of a picture, such as a smaller one.

## Clarifications

### Session 2026-12-26

- Q: How does content name a medium that is not in the repository? → A: By a name that the site chooses for its provider, and the medium's name there, such as `library:photos/2026/soup.jpg`. The site's configuration says which plugin `photos` is. There are no record files for media. `media` is the word for the folder in the repository, and `library` for what is with a service.
- Q: Do visitors get the media of a provider directly from the service, or through the site's server? → A: Directly from the service.
- Q: Is storing a new medium with a provider part of this feature? → A: No. Media services have their own tools to add media and to edit what is known of them; WhisperCMS references, checks, and shows media, and does not stand in between.
- Q: Do the files in `media/` need a provider? → A: No, the server delivers them as before.
- Q: What is a picture without a text? → A: A mistake that makes the site invalid, unless it is said to be decorative.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pictures that everybody can understand (Priority: P1)

An author puts a photo at the top of a post and two into its text. For one they forget to say what it shows. Checking the site tells them which one, and what to write. Visitors who use a screen reader hear a description of every picture that means something.

**Why this priority**: Text for pictures is required by the description of this feature, by accessibility law in many places, and needs no provider. Until now the featured image of an item has none at all.

**Independent Test**: A site with local pictures only: in a body, as a featured image, and in a custom field; each with a text, without one, and decorative.

**Acceptance Scenarios**:

1. **Given** a featured image with a text, **When** a visitor opens the item or a listing, **Then** the picture has that text.
2. **Given** a picture without a text that is not said to be decorative, **When** the site is checked, **Then** it is reported with its file and place, and with both ways to put it right.
3. **Given** a decorative picture, **When** it is shown, **Then** assistive technology is told to pass over it.

---

### User Story 2 - Learn of missing media before visitors do (Priority: P1)

An author writes `soop.jpg` for `soup.jpg`. Checking the site names the line and suggests the right file. Today visitors would find a gap.

**Why this priority**: Checking references is the core's part of this feature, and it also needs no provider.

**Independent Test**: A site with one wrong reference of each sort, checked and served.

**Acceptance Scenarios**:

1. **Given** a reference to a local file that is not there, or whose name has other capitals, **When** the site is checked, **Then** it is reported with file, line, and column, and the nearest name.
2. **Given** a reference to a file of the wrong sort, such as a text document as a featured image, **When** the site is checked, **Then** it is reported with what is allowed.
3. **Given** a site whose references are all right, **When** it is checked without a network, **Then** the check is complete.

---

### User Story 3 - Galleries and attachments (Priority: P2)

A club writes about its regatta, with twelve photos as a gallery and the results as a PDF to download. The author lists both at the top of the post. Any theme can show them.

**Why this priority**: These are the two kinds of reference that content cannot express today, apart from links in the text.

**Independent Test**: An item with a gallery and attachments, on the default theme, on a theme of the test's own, and on the built-in pages.

**Acceptance Scenarios**:

1. **Given** an item with a gallery, **When** a visitor opens it, **Then** they see its pictures in the author's order, each with its text and its caption, if it has one.
2. **Given** an item with attachments, **When** a visitor opens it, **Then** each has a name, its type, and its size, if they are known, and can be downloaded.
3. **Given** a theme that does not know galleries, **When** the item is shown, **Then** the page is as it would be without one, and checking the theme with the site says so.

---

### User Story 4 - Keep media outside the repository (Priority: P1)

A magazine has 40 GB of photos, interviews, and videos with media services. Its owner installs a provider for the first, grants it that host, and calls it `photos`; its interviews are with another, `podcasts`. The staff go on adding media with the service's own app. Authors write `library:photos/2026/soup.jpg`, or `library:podcasts/2026/interview.mp3`, and visitors get them from the service.

**Why this priority**: Large files do not belong in Git (AD-032). Without this, every site with many pictures has a repository that nobody wants to clone.

**Independent Test**: A provider for tests and a service that stands in for a real one; the same item with a local picture and one of the provider.

**Acceptance Scenarios**:

1. **Given** a reference to a medium of a provider, **When** a visitor opens the item, **Then** they get the picture, with its text, wherever a local one could be.
2. **Given** a site with a provider, **When** visitors read its pages, **Then** no page waits for the provider or its service.
3. **Given** a service that cannot be reached, **When** a visitor opens the item, **Then** the page is answered as quickly as always, and the picture's text is in it.
4. **Given** a provider that is gone, not trusted, or not granted, **When** a visitor opens the item, **Then** they see the text of the picture and the rest of the page. **When** the owner checks the site, **Then** they learn which items are affected.
5. **Given** a sound, a video, or a document with the service, **When** content links to it, attaches it, or has it in a field or component, **Then** visitors get it, as they would get one in `media/`.
6. **Given** a site that moves its media to another service with the same names, **When** its owner names the new provider in the configuration, **Then** every item shows them from there, and nobody edited an item.

---

### User Story 5 - The right size for each screen (Priority: P2)

A provider says that it can give each picture in several widths. A visitor on a telephone loads a small one and a visitor with a large screen a sharp one. The theme's author only says how wide a picture is on the page.

**Why this priority**: Pictures are most of what a page loads, but pages are complete without it.

**Independent Test**: A provider with variants and one without, with the same theme.

**Acceptance Scenarios**:

1. **Given** a provider with variants, **When** a page shows its picture, **Then** the browser is offered the widths that the provider has, none wider than the picture itself if its width is known.
2. **Given** local pictures, or a provider without variants, **When** the same theme shows them, **Then** the page has the picture itself, and nothing in the theme differs.
3. **Given** a local picture, or one whose width and height the author gave, **When** it is shown, **Then** the page does not jump when it arrives.

---

### User Story 6 - Write a provider (Priority: P2)

A developer writes a provider for a media service. They declare how its media are addressed and which variants it has, and test it with the tools of the SDK, without the real service.

**Why this priority**: WhisperCMS comes with the extension point; which services sites can use depends on such developers.

**Independent Test**: A new project of a provider in each language of the SDK, built and tested as it was created.

**Acceptance Scenarios**:

1. **Given** a declaration with a mistake, **When** its author checks the plugin, **Then** they are told so at its place.
2. **Given** a provider, **When** an owner checks or installs it, **Then** they see that it is one, and which hosts visitors will load media from.
3. **Given** a provider that gives an address outside the hosts that the owner granted, **When** a page would show it, **Then** the address reaches no visitor, and the owner is told.

### Edge Cases

- A picture whose text is only spaces, its own file name, or longer than the limit.
- A picture inside a link with no other words: decorative would leave the link without a name.
- `![](soup.jpg)` in a body: neither a text nor a statement that it is decorative.
- A local file that is a link in Git, whose name begins with `.`, or that is empty.
- A file whose ending says one type and whose content another.
- The same medium in many items; one medium twice in a gallery; an empty gallery.
- Names with spaces, accents stored in two ways, scripts written from right to left, `%`, `?`, and `#`.
- A picture in a pattern or a component, seen from items at any depth.
- A reference to a medium in a custom field, in a value of a component, and in a setting of a theme.
- A picture at an `https://` address of some website, as content may have today.
- Two providers on one site, and one provider under two names, for two accounts.
- A name of a source that is unknown, has capitals, or is not finished, such as `library:photos/`. A medium's name with `..`, or with a whole address in it.
- A provider that is updated and gives other addresses.
- A picture smaller than every variant. A drawing (SVG) that needs no variants. An animated picture.
- A draft with a picture that is not published yet.
- Feeds: featured images, galleries, and relative addresses.
- A site with 50,000 media.

## Requirements *(mandatory)*

### Functional Requirements

**References**

- **FR-001**: Content MUST be able to reference media as the featured image of an item, in a gallery, as attachments, in links and pictures of the body, in what a site permits a body to play (`audio` and `video`), in fields of the type `media`, and in values of components of that type.
- **FR-002**: A reference MUST be able to name a local medium, a medium of a provider, or an `https://` address, which content may have today. All of what follows MUST hold for each of the three, unless it says otherwise. The folder and a provider MUST both be able to have media of every sort, and only the place of a reference may ask for one sort (FR-013).
- **FR-003**: A medium of a provider MUST be named by the source, a name that the site chooses, and the medium's name with the service, such as `library:photos/2026/soup.jpg`. The site's configuration MUST say which plugin each source is, so that changing the provider of a source changes no content. The same form MUST be used everywhere a medium can be referenced. It can never mean a local medium: a name in the repository has no colon, so what begins with `library:` is with a service, and everything else is as before this feature.
- **FR-004**: Posts, pages, and items of declared types MUST be able to have one gallery of up to 200 pictures and up to 50 attachments, in the author's order.
- **FR-005**: A picture in a gallery MUST be able to have a caption, and an attachment a name to show. A reference to a picture that is not local MUST be able to say its width and height.
- **FR-006**: The same reference MUST lead to the same medium wherever it is written, and a body MUST go on being readable in other Markdown tools.

**Text for pictures**

- **FR-007**: Every picture in content MUST have a text or be said to be decorative. One that has neither MUST be a problem that makes the site invalid, as other mistakes in content are. A form of a component (36) that shows a picture MUST give it a text, written in the form or from a value that cannot be left out.
- **FR-008**: Decorative MUST be said on purpose. An empty text in Markdown, `![](…)`, MUST NOT count as that.
- **FR-009**: The text MUST be written at the reference, as what a picture should say depends on where it is. What a service knows of a medium MUST NOT be used in its place.
- **FR-010**: A text that is only the name of the file MUST be reported as a warning, and so MUST a decorative picture that is all there is in a link.
- **FR-011**: The text MUST reach every place that shows the picture: pages of themes, built-in pages, listings, feeds, and the search.

**Checks**

- **FR-012**: `whisper validate` MUST report a local medium that is not there, whose name differs in capitals, or that visitors could not get, with file, line, and column where there are any, and MUST suggest the nearest name. If the two forms were mixed up, as `library/photos/soup.jpg` or `media:photos/soup.jpg` for `library:photos/soup.jpg`, or `library:` before a file in `media/`, it MUST suggest the right one.
- **FR-013**: It MUST report a medium of a sort that its place does not take: a featured image and a gallery take pictures only. All other places take every sort. The sort MUST be told by the ending of the name. Without a known ending, a medium that is not local counts as a picture in these two places; in a field, the author says what it is by giving a text, *decorative*, or a name.
- **FR-014**: It MUST need no network and MUST NOT ask a service whether a medium exists. The documentation MUST say so.
- **FR-015**: A source that the configuration does not name MUST be a problem, with the nearest name. A source whose plugin is missing, not trusted, not granted, or has problems MUST be a warning, so that taking a plugin away does not make a site invalid. Quarantine is no such problem: it stops code that fails, and a provider has none that runs.

**Providers**

- **FR-016**: A plugin MUST be able to declare that it is a media provider: the hosts from which visitors load, how the name of a medium becomes an address, and which variants there are. What differs between sites, such as the name of an account, MUST be written with the source in the site's configuration.
- **FR-017**: An owner MUST grant this, with the hosts, before it has any effect. An address with another host MUST never reach a visitor.
- **FR-018**: Visitors MUST get a medium of a provider directly from its service. The site's server MUST NOT fetch, keep, or pass on such a medium. The documentation MUST tell owners that the service sees visitors' network addresses.
- **FR-019**: No page may wait for a provider or a service. What a page needs to know of a medium MUST follow from the content, the configuration, and the provider's declaration.
- **FR-020**: If a provider is missing or fails, pages MUST be shown with the text of the picture in its place, and an attachment without a link. Nothing else of the reference may be seen.
- **FR-021**: A site MUST be able to have several sources at once, also of the same provider.
- **FR-022**: A provider MUST be able to offer variants of local pictures too, by a service that fetches them from the site.
- **FR-023**: WhisperCMS MUST NOT add, change, organize, or delete media with a service, and MUST NOT keep a copy of what a service knows of them.

**What visitors get**

- **FR-024**: Local media MUST be delivered as before, with no provider needed.
- **FR-025**: Themes MUST get, for every medium: its address, its text, its caption, its type, its width and height, its size, and its variants, as far as they are known; and MUST have one way to show a picture that is right for all kinds of media.
- **FR-026**: The default theme and the built-in pages MUST show galleries and attachments.
- **FR-027**: Pages MUST offer the variants of a provider so that browsers choose, in themes and in bodies. None wider than the picture MUST be offered if its width is known; if it is not known, all are.
- **FR-028**: Nothing that visitors get MUST tell of hidden items through a medium. That the files in `media/` are public, those of drafts included, stays as it is and MUST be documented.
- **FR-029**: The same commit, extensions, and moment MUST give the same HTML on every platform.
- **FR-030**: Content that is right today and has a text for each picture MUST give the same HTML in bodies as before, but for what FR-025 and FR-027 add.

**Documentation and tools**

- **FR-031**: Owners MUST be able to list the sources of a site, each with its provider, its hosts, and whether it works.
- **FR-032**: The projects and tests of the SDK MUST support providers in both languages, without a real service.
- **FR-033**: The documentation MUST explain references and texts to authors, with advice on good ones; media to authors of themes; providers to authors of plugins; and to those who come from WordPress what is different. Tests MUST run its examples.

### Key Entities

- **Medium**: a picture, sound, video, or other file; with a type, and as far as known a size, and a width and height.
- **Media reference**: a place in content that names a medium, with a text or the statement that it is decorative, and a caption or name.
- **Gallery**: pictures of an item in an order.
- **Attachment**: a medium that an item offers for download.
- **Media provider**: a plugin with hosts, a rule for addresses, and variants.
- **Source**: a site's name for a provider, with the settings for it.
- **Variant**: a form of a picture with a width.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a site that is valid, 100 % of the pictures from content on every page, listing, and feed have a text or are marked as decorative.
- **SC-002**: Every sort of mistake in FR-007 to FR-015 is reported at its place, and an author can correct it from the message alone.
- **SC-003**: Checking a site with 10,000 posts and 50,000 local media takes at most 10 % longer than before this feature.
- **SC-004**: With the media service switched off, 95 % of pages of a site with 10,000 posts are answered within 50 ms for 50 visitors at once, as with it.
- **SC-005**: When a provider is taken away from a site with 200 items that use it, all 200 are answered with status 200, with the texts of their pictures.
- **SC-006**: With a provider that has variants, a visitor on a telephone loads at most a third of the bytes of the original for a photo 4,000 pixels wide.
- **SC-007**: In a million random references and declarations, no address outside the granted hosts, and no markup, reaches a page.
- **SC-008**: A site that does not use providers, galleries, or attachments answers and starts as fast as before, within the tolerance of the benchmarks.
- **SC-009**: A developer who knows the SDK writes a provider for a service that addresses pictures by name and width in under an hour, by the guide alone.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: pictures that everybody understands and that load quickly. Safety comes first: providers are untrusted, get no media and no keys, and their addresses are checked against the grant (FR-017). Performance: no page waits (FR-019, SC-004, SC-008).
- **Platforms**: the server, and the tools of owners and authors, on macOS, Windows, and Linux.
- **Core or extension**: the core has references, their checks, and the place where providers fit in. Storing outside the repository, delivery from there, and variants are for media services, which plugins connect. Digital asset management is out of the core's scope and stays there: WhisperCMS makes no picture smaller and converts none. Delivering the files of the repository stays in the core (feature 18): they are part of the verified commit.
- **Offline behavior**: checking and serving need no network (FR-014). Media that a service delivers need one, in the visitor's browser.
- **Extensions, agents, and models**: no model. A provider changes nothing that persists.
- **Git (X)**: every reference and text is in the repository: readable, versioned, and checked against a schema.
- **Determinism (XI)**: FR-029.
- **Quality targets affected**: request latency, startup time, accessibility, error transparency, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| Featured image, `the_post_thumbnail()` | Featured image, with a text |
| Gallery block and shortcode | The gallery of an item; more than one, or one within the text, by a plugin's component (36) |
| Attached files, File block | Attachments, and links in the text |
| Alternative text, optional | Required, or said to be decorative |
| Attachment pages | No: a medium has no page of its own |
| `add_image_size()`, `srcset` | Variants of a provider |
| Uploads folder | `media/` in the repository, or a media service with its own tools |
| Plugins that move uploads to a storage service | Media providers |
| Media library, cropping, and editing | The service's own tools; what the admin client shows is decided with it (51) |
| Audio and Video blocks | Links and attachments; players by a plugin's component where the site permits `audio` and `video` |

## Assumptions

- The feature's description names storing among what providers do. It is not part of this feature: a service's own tools do it. The description in the list of features is changed to say so. Whether the admin client uploads to services is decided with feature 51.
- Files in `media/` stay a part of the core as they are since feature 18, and need no provider. The architecture says in AD-032 that a site with media needs a provider; it is corrected with this feature.
- An `https://` address of any website stays permitted in content, as today, and also needs a text.
- There is no compatibility for content without texts: version 1 is not reached, and sites correct it once.
- A gallery or attachment is shown where the theme puts it, not at a place in the text.
- What is known of a local picture, such as its width, is read from the file of the served commit, without decoding the picture.
- Media that only some visitors may see are not part of this feature.
- Sound and video are not converted or streamed in parts by WhisperCMS beyond what it does with files today.
- A misspelt name of a medium with a service, or one that the service loses, is found by looking at the page or by the service's tools, not by `whisper validate`.
