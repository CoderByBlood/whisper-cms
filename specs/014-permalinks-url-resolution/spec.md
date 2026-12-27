# Feature Specification: Permalinks and URL Resolution

**Feature Branch**: `014-permalinks-url-resolution`

**Created**: 2026-12-18

**Status**: Draft

**Input**: User description: "Feature 14. Permalinks and URL resolution. Resolve public URLs to
content through a configurable permalink structure (for example `/{year}/{slug}/` or
`/{category}/{slug}/`), with page hierarchy reflected in paths. Resolution is deterministic and
needs no repository scan per request."

## Clarifications

### Session 2026-12-18

- Q: Besides items and term archives, which addresses must resolve in this feature? → A: Everything
  WordPress has: items, term archives, date archives, author archives, each type's listing, and
  numbered pages of every listing.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Every item has one public address (Priority: P1)

A site owner chooses how the addresses of posts look, as on WordPress's permalink settings, for
example `/{year}/{month}/{day}/{slug}/` or `/{category}/{slug}/`, in the site configuration. Every
post, page, and item of a custom type then has exactly one canonical address under the site's base
address: posts by that structure, pages by their place in the page hierarchy (`/about/team/`),
and each custom type by a structure of its own. An author sees each item's address before
publishing.

**Why this priority**: Addresses are how visitors, search engines, feeds, menus, and links reach
content; every later feature that serves or links content needs them, and a site moving from
WordPress must be able to keep its existing addresses.

**Independent Test**: Configure a structure, commit posts, pages, and custom items, rebuild the
index, and list each item's address.

**Acceptance Scenarios**:

1. **Given** the post structure `/{year}/{month}/{day}/{slug}/` and a post with slug `hello-world`
   dated 2026-12-17 in the site's time zone, **When** its address is computed, **Then** it is
   `/2026/12/17/hello-world/` under the base address.
2. **Given** the post structure `/{category}/{slug}/` and a post filed first under `guides/rust`,
   **When** its address is computed, **Then** it is `/guides/rust/hello-world/`; a post with no
   category uses the default category's path.
3. **Given** a page `team` whose parent is `about`, **When** its address is computed, **Then** it
   is `/about/team/`.
4. **Given** a dated custom type `recipes` with no structure of its own, **When** an item's address
   is computed, **Then** it uses the type's default structure, `/recipes/{slug}/`; a hierarchical
   type's items are under its slug, such as `/docs/install/linux/`.
5. **Given** a structure that cannot name each item uniquely, such as one without `{slug}`, or
   with an unknown token, **When** the configuration is checked, **Then** it is refused with its
   place in the site configuration and a fix.
6. **Given** a site whose base address has a path, such as `https://example.com/blog/`, **When**
   addresses are computed, **Then** every address is under that path.

---

### User Story 2 - Resolving a request address to content (Priority: P1)

When a visitor asks for an address, the site finds the content it names, at the moment of the
request, without reading the repository: the item visitors see there, or nothing. The same commit,
configuration, and moment always give the same answer.

**Why this priority**: The server, themes, and every request depend on it; it must be as quick as
any other lookup and deterministic.

**Independent Test**: Build the index of a site, then resolve the address of every item, of hidden
items, and of addresses that name nothing, at several moments.

**Acceptance Scenarios**:

1. **Given** a published post's canonical address, **When** it is resolved at a moment after its
   date, **Then** the answer is that post.
2. **Given** the address of a draft, a scheduled post before its date, a private item, or a page
   below a hidden page, **When** it is resolved for a visitor, **Then** the answer is "not found",
   exactly as for an address that names nothing.
3. **Given** an address that differs from an item's canonical address only in its trailing `/`,
   percent-encoding, Unicode composed form, or letter case, **When** it is resolved, **Then** the
   answer names the item and its canonical address, so the caller can redirect to it.
4. **Given** an address outside the base address's path, or with a query or fragment, **When** it
   is resolved, **Then** only its path is considered, and a path outside the base address names
   nothing.
5. **Given** any address, **When** it is resolved twice with the same commit, configuration, and
   moment, **Then** both answers are equal.

---

### User Story 3 - Addresses that cannot collide (Priority: P2)

A site owner who adds a page `2026`, a custom type `tag`, or a structure that overlaps another
kind's learns at validation, before publishing, that two items would share an address, and which
ones, rather than having one silently hide the other.

**Why this priority**: A silent collision makes content unreachable; WordPress resolves them by
hidden precedence rules that confuse authors.

**Independent Test**: Commit content whose addresses collide in each way, and validate.

**Acceptance Scenarios**:

1. **Given** a page `about` and a custom type whose structure gives an item the address `/about/`,
   **When** the content is checked, **Then** both items are reported, with the shared address and
   a fix.
2. **Given** a page whose slug is a year, such as `2026`, while date archives have no base,
   **When** the content is checked, **Then** the page is reported as taking the address of a date
   archive, whether or not posts of that year exist yet, so adding a post never breaks the site.
3. **Given** two items whose addresses differ only in letter case or composed form, **When** the
   content is checked, **Then** it is reported as a collision.
4. **Given** an address of a term archive and an item's address that are the same, **When** the
   content is checked, **Then** it is reported as a collision.
5. **Given** a page `author`, or a page `category` while categories use that base,
   **When** the content is checked, **Then** the page is reported as taking an archive or listing
   address, with the base that claims it and a fix. A page `page` is allowed: only addresses of the
   shape of a numbered page, such as `/page/2/`, are reserved.

---

### User Story 4 - Archive and listing addresses (Priority: P2)

Visitors reach every listing WordPress has at a predictable address: the archive of a category, a
tag, or any custom taxonomy term (`/category/guides/rust/`, `/tag/release/`); date archives
(`/2026/`, `/2026/12/`, `/2026/12/17/`); author archives (`/author/ana/`); the listing of posts
(the home address) and of each custom type (`/recipes/`); and the numbered pages of each of them
(`/tag/release/page/2/`). Each base is configurable, as on WordPress.

**Why this priority**: Menus, themes, and links point to archives; without fixed addresses a theme
would invent its own and collisions could not be checked.

**Independent Test**: Resolve the address of each kind of archive and listing, and of its numbered
pages, on an indexed site.

**Acceptance Scenarios**:

1. **Given** the category `guides/rust`, **When** its archive address is computed, **Then** it is
   `/category/guides/rust/`, and resolving it gives the term.
2. **Given** a taxonomy `audience` with base `for`, **When** the archive address of `beginners` is
   computed, **Then** it is `/for/beginners/`.
3. **Given** an archive address of a term that does not exist, **When** it is resolved, **Then**
   the answer is "not found".
4. **Given** posts visible in December 2026, **When** `/2026/12/` is resolved, **Then** the answer
   is the date archive of that month; a year, month, or day with no visible post, or an author with
   no visible item, is "not found".
5. **Given** a listing of 25 visible items and 10 items per page, **When** `page/2/` and `page/3/`
   of it are resolved, **Then** both name the listing and their page; `page/4/` is "not found",
   and `page/1/` names the listing's own address as canonical.
6. **Given** the custom type `recipes`, **When** `/recipes/` is resolved, **Then** the answer is
   the listing of recipes; `/recipes/2026/` is the year archive of recipes.

---

### User Story 5 - Seeing and testing addresses from the command line (Priority: P3)

An operator lists each item's address, and asks which content an address resolves to at a moment,
in human or JSON form, to check a site before it goes live or after changing its structure.

**Why this priority**: Operators and tests need a way to see addresses before the server exists
(feature 18).

**Independent Test**: Run the listing and resolution commands on an indexed site.

**Acceptance Scenarios**:

1. **Given** an indexed site, **When** the operator lists content, **Then** each item shows its
   address.
2. **Given** an address, **When** the operator resolves it at a moment, **Then** the output names
   the item, archive, or listing, with its page number, its canonical address, and whether
   visitors see it, or says it names nothing; JSON output follows a published schema.
3. **Given** an index built with another permalink structure, **When** the operator lists or
   resolves, **Then** the command refuses and asks for a rebuild, as for other configuration.

### Edge Cases

- A post's date in the site's time zone falls on another day than in UTC: `{year}`, `{month}`, and
  `{day}` use the site's time zone.
- A post filed under several categories: `{category}` uses the first category its front matter
  lists, with that category's full path.
- An item without a date (a draft) under a structure with `{year}`: it has no address until it is
  given a date, and it is never resolved for visitors.
- Slugs in non-Latin scripts: addresses are percent-encoded UTF-8 when written and decoded when
  resolved.
- Changing the structure changes addresses: the old addresses stop resolving (redirects from them
  are feature 15).
- An address with `..`, empty segments (`//`), encoded `/`, or control characters names nothing.
- An address longer than a limit (2,048 bytes) names nothing, without work proportional to its
  length beyond the limit.
- The site's home address (`/`) is the listing of posts, and its numbered pages are `/page/2/` and
  on, unless `[front_page]` names a page that visitors see: that page is then at `/`, and the
  listing of posts at the address of the posts page, if one is named and visible (changed on
  2026-12-25 by feature 32, AD-130). What a theme renders there is its choice.
- A date archive, author archive, or listing whose items are all hidden is "not found", so it
  reveals no hidden item, except the listing of posts, which is found even when it is empty (changed
  on 2026-12-25 by feature 32, AD-130); a defined term is found even with no visible item, as on WordPress.
- A numbered page `0`, a page number with leading zeros, or a number beyond the last page names
  nothing.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The site configuration MUST let a site set the permalink structure of posts and of
  each dated custom type, from the tokens `{year}`, `{month}`, `{day}`, `{slug}`, `{category}`
  (posts only, since categories classify posts only), and `{author}`, separated by `/` and literal
  segments; each structure MUST contain `{slug}`. Posts default to
  `/{year}/{month}/{day}/{slug}/`, and each dated custom type to `/<type slug>/{slug}/`.
- **FR-002**: Pages MUST have the address of their place in the page hierarchy,
  `/<parent slugs>/<slug>/`; each hierarchical custom type's items MUST have
  `/<type slug>/<parent slugs>/<slug>/`, unless a configurable base replaces the type slug.
- **FR-003**: Every item that visitors can see at some moment MUST have exactly one canonical
  address, an absolute path under the base address's path, with a trailing `/`, its segments
  percent-encoded UTF-8 in composed form.
- **FR-004**: Checking the configuration MUST refuse a structure without `{slug}`, with an unknown
  or repeated token, with another token after `{slug}`, with `{month}` but no `{year}` before it or
  `{day}` but no `{month}` before it, with `{category}` for a kind `categories` does not classify,
  with an empty or
  invalid literal segment, or longer than 255 characters, each reported with its place and a fix.
- **FR-005**: Checking the content MUST report every address shared by two items, or by an item
  and a term archive or listing, after case folding and composition, naming both and the address;
  and every item whose address has the shape of a date archive, an author archive, or a numbered
  page, or lies under a taxonomy's or the author base, whether or not that archive exists yet.
  An item MUST NOT be at or below the address of the search page (since 2026-12-25, feature 30), at
  that of a feed of the posts or of a type's listing (since 2026-12-25, feature 31), or below
  `/media/` (since 2026-12-19, feature 16) either.
- **FR-006**: Resolving an address MUST consider only its path under the base address's path; it
  MUST answer the item or archive visitors see at the given moment, "not found" when none, or the
  canonical address when the request differs from it only in trailing `/`, percent-encoding,
  composed form, or letter case.
- **FR-007**: Resolution MUST read only the content index, MUST NOT read the repository or scan
  every item, and MUST give equal answers for an equal commit, configuration, and moment.
- **FR-008**: A hidden item's address MUST resolve exactly as an address that names nothing.
- **FR-009**: Each taxonomy MUST have an archive address for every term, `/<base>/<term path>/`,
  where the base defaults to `category` for categories, `tag` for tags, and the taxonomy's slug for
  declared taxonomies, and is configurable.
- **FR-009a**: Posts MUST have date archives at `/<year>/`, `/<year>/<month>/`, and
  `/<year>/<month>/<day>/` in the site's time zone, under a configurable date base that is empty
  by default; each dated custom type MUST have them under its listing address. Each author MUST
  have an archive of their posts at `/author/<name>/`, its base configurable. Date and author
  archives hold posts, or the dated type's items, only, as on WordPress.
- **FR-009b**: The listing of posts MUST be at the home address, and each custom type MUST have a
  listing at `/<type slug>/`, configurable with its structure. While visitors see the page that
  `[front_page]` names, that page MUST be at the home address instead, and the listing of posts at
  the address of the posts page, or nowhere without one (changed on 2026-12-25 by feature 32,
  AD-130).
- **FR-009c**: Every listing and archive MUST have numbered pages at `<its address>page/<n>/` for
  `n` from 2 to its last page, with the base `page` configurable and the number of items per page a
  site setting (default 10); `page/1/` MUST name the listing's own address as canonical.
- **FR-009d**: A date archive, author archive, listing, or numbered page MUST resolve only when it
  holds at least one item visitors see at that moment; a defined term's archive resolves while the
  term is defined, and its numbered pages only up to its last page of visible items. The first page
  of the listing of posts resolves also when it is empty (changed on 2026-12-25 by feature 32,
  AD-130).
- **FR-010**: Malformed addresses (traversal segments, empty segments, encoded `/`, control
  characters, invalid percent-encoding, or longer than 2,048 bytes) MUST name nothing.
- **FR-011**: The index MUST record the permalink configuration it was built with; listing or
  resolving with an index built from another MUST be refused until it is rebuilt.
- **FR-012**: Operators MUST be able to list each item's canonical address and resolve an address
  at a moment, in human and JSON form, the JSON following a published schema.
- **FR-013**: Every rule, token, default, and problem MUST be documented, with examples matching
  WordPress's common permalink settings.

### Key Entities

- **Permalink Structure**: The pattern of a dated kind's addresses: literal segments and tokens,
  with `{slug}` among them.
- **Canonical Address**: The one path under the base address that names an item or a term archive.
- **Archive Base**: The first segment of a kind of archive's addresses: of a taxonomy's terms, of
  authors, of dates, or of numbered pages.
- **Listing**: The visible items of a kind, a term, an author, or a date, in pages.
- **Resolution**: The answer for a requested path at a moment: an item, an archive or listing with
  its page number, "not found", or a canonical address to redirect to.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a site of 10,000 items over posts, pages, and two custom types, with 500 terms,
  resolving any address (an item, an archive or listing page, non-canonical, or naming nothing)
  takes under 10 ms on the 2 GHz 4-core baseline, as one lookup does (feature 10's SC-002).
- **SC-002**: For every tested site and moment, the resolution of every item's, archive's,
  listing's, and numbered page's canonical address, and of generated non-canonical and malformed
  addresses, equals the answer of a reference computed from the files, in 100 % of cases.
- **SC-003**: Every collision in a catalogue covering each way two addresses can meet is reported
  by validation, and sites without collisions report none.
- **SC-004**: Computing addresses adds at most 10 % to a full index rebuild of that site.
- **SC-005**: A site imported with each of WordPress's common permalink settings (day and name,
  month and name, post name, category and name) keeps every post's address.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: sites keep their WordPress addresses and learn of collisions before
  publishing. Safety: hidden content cannot be found through its address (FR-008), and malformed
  addresses are refused before any work (FR-010). Performance: resolution is a lookup (SC-001).
- **Platforms**: Both. Servers on macOS, Windows, and Linux resolve requests; admin clients on
  every platform, including Android, iOS, and iPadOS, show and check addresses offline.
- **Core or extension**: Core primitive: addresses identify content for the server, themes, links,
  redirects, feeds, and sitemaps; themes own routing and presentation (Principle IX), and decide
  what to render for a resolved address.
- **Offline behavior**: Everything works offline: configuration, content, and the index are local.
- **Extensions, agents, and models**: N/A in this feature. Themes resolve addresses through the
  same query; no model is needed.
- **Quality targets affected**: request latency (SC-001), rebuild time (SC-004), and deterministic
  delivery (FR-007).

## Assumptions

- The permalink structure is site configuration, in `site.toml` (Principle X), because changing it
  changes every address.
- `{year}`, `{month}`, and `{day}` are two- and four-digit numbers in the site's time zone, as
  WordPress writes them; `{author}` is the author's name as the policy gives it.
- A post's first listed category, or the default category, gives `{category}`, as WordPress's
  primary category does; a post with neither has no address under a structure with `{category}`,
  and validation reports it.
- Items keep one address; per-item custom addresses, aliases, and redirects from changed addresses
  are feature 15.
- The server (feature 18), the ingress controller (19), and themes (25) receive requests and call
  resolution; what is rendered for an address is theirs.
- The index's layout changes; an index of the previous schema version is rebuilt (feature 10).
