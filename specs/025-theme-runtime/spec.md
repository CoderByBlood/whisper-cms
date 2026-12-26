# Feature Specification: Theme Runtime

**Feature Branch**: `025-theme-runtime`

**Created**: 2026-12-21

**Status**: Draft

**Input**: User description: "Feature 25. Theme runtime — Let a theme own routing and presentation: route handlers for HTTP methods,
rendering through the template engine, static assets, and response headers and status. Exactly one active theme serves the site,
selected in site configuration. Adds the theme API to the SDK. *(IX)*"

**Terms**: The *active theme* is the one installed theme that the site configuration names. A *page kind* is what the site found at an
address: the home listing, a post, a page, an item of a declared type, a type's listing, an archive (of a category, a tag, a term of
another taxonomy, an author, or a date), or nothing (*not found*). A *route* binds a page kind, or an address of the theme's own, and a
method to a *route handler*: a function in the theme's module. An *answer* is what a route handler decides: a status, headers, and a
template with its context, or a redirect. *Published content* is what visitors may see at the moment of the request. An *asset* is a
file in the theme's `assets/` folder, such as a style sheet. The *built-in pages* are plain pages that WhisperCMS makes itself, without any
theme, for content that the active theme cannot show.

## Clarifications

### Session 2026-12-21

- Q: Should themes be able to handle `POST` requests, such as submitted forms, in this feature? → A: No: `GET` and `HEAD` only. Routes name
  their method, so that visitor submissions (61) can add `POST` with its checks, protection against forged forms, and a place for the data.
- Q: Light and dark modes are often kept in a cookie; do themes need cookies for them? → A: No: a theme follows the device, and a script of its
  own keeps a visitor's choice in the browser. The default headers must allow that (FR-016), and the documentation and the starter show it
  (FR-027, FR-030).
- Q: What do visitors get while the theme fails or is in quarantine? → A: The site's pages must still be served, so WhisperCMS has built-in pages for
  them (FR-031 to FR-033).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A site is shown through its theme (Priority: P1)

An administrator installs a signed theme, names it in the site configuration, and starts the server. Visitors now see posts, pages,
listings, and archives as the theme presents them, instead of *This site has no theme installed yet*. The theme decides which template
shows each page kind, and what the template is given.

**Why this priority**: It is the first time that WhisperCMS shows a site at all. Everything else in this feature adds to it.

**Independent Test**: Serve a site with a small theme, ask for an address of every page kind, and compare each page with what the
theme's templates give for that content.

**Acceptance Scenarios**:

1. **Given** a site whose active theme has a handler for posts, **When** a visitor asks for a published post's address, **Then** the
   answer is 200 with the page made from the theme's template, and the post's title and body are in it.
2. **Given** an archive of a category with 25 posts and 10 for each page, **When** a visitor asks for its second page, **Then** the
   theme's handler is given posts 11 to 20 in the site's order, the page's number, and the number of pages.
3. **Given** a theme that has a handler for posts and a fallback handler, but none for archives, **When** a visitor asks for an archive,
   **Then** the fallback handler answers, and is told that the page kind is an archive.
4. **Given** an address with nothing at it, or with a draft, a scheduled post, or a private item, **When** a visitor asks for it,
   **Then** the theme's *not found* handler answers with 404, and is told nothing that tells these cases apart.
5. **Given** an address that redirects, or a file of `media/`, **When** a visitor asks for it, **Then** it is answered as before this
   feature, and no theme handler is called.
6. **Given** the same commit, address, and moment, **When** two servers answer, **Then** the pages are the same bytes.

---

### User Story 2 - A bad theme cannot harm the site (Priority: P1)

Themes are untrusted. A route handler that crashes, never ends, asks for too much, or answers with something that is not allowed ends
only its own request. The visitor still gets the content, on a built-in page, the log says what happened, and media, redirects, the health
address, and other visitors are not affected. A theme sees published content only, and reaches nothing that it was not granted.

**Why this priority**: Every page view now runs untrusted code, so containment must come with the first version (IX.2, IX.8).

**Independent Test**: Serve a site with themes made to fail in each way, while other visitors ask for media and health, and check each
answer, the log, and the latency of the others.

**Acceptance Scenarios**:

1. **Given** a route handler for posts that never ends, **When** a visitor asks for a post, **Then** the handler is stopped at its limit, the
   visitor gets the post on a built-in page, and the log names the theme, the route, and the reason.
2. **Given** a theme that failed often enough to be in quarantine, **When** visitors ask for posts, pages, listings, and archives, **Then** each is
   answered with its content on a built-in page, without calling the theme; once the quarantine ends, the theme answers again.
3. **Given** a handler that sets a header that themes may not set, such as `Set-Cookie`, or a header value with a line break,
   **When** it answers, **Then** that answer is refused as the theme's failure, and nothing of it reaches the visitor.
4. **Given** a theme that asks for a draft by its identity or address, **When** the host answers it, **Then** the answer is the same as
   for content that does not exist.
5. **Given** a theme that was not granted a capability that it requires, **When** the server starts, **Then** the theme is not loaded, and
   the warning says what to grant.

---

### User Story 3 - The site has exactly one active theme (Priority: P1)

A site may have several themes installed; the site configuration names the one that serves it. An administrator learns from
`whisper validate`, before publishing, when the name is wrong, the theme is not installed or is refused, or its routes clash with
content. Changing the theme is a reviewed commit, and takes effect when a server starts on it.

**Why this priority**: Without a clear choice, which theme answers would depend on chance (XI.3).

**Independent Test**: Validate and serve sites with no theme named, one named, a plugin named, a theme that is not installed, and two
installed; compare the reports and the answers.

**Acceptance Scenarios**:

1. **Given** two installed themes and a configuration that names one, **When** the server runs, **Then** only the named theme is ever
   called, and only its assets are served.
2. **Given** a configuration that names a theme that is not installed, or a plugin, **When** the site is validated, **Then** the problem
   names the setting's place and lists the themes that are installed.
3. **Given** a site that names no theme, **When** it is served, **Then** its content is shown on the built-in pages, and `whisper validate` says which
   themes are installed and how to choose one.
4. **Given** a theme whose own route has the address of a page, **When** the site is validated, **Then** the problem names both.
5. **Given** a named theme that is refused at a start, for example for its signature, **When** the server runs, **Then** it warns, and shows the
   site on the built-in pages; media, redirects, and health work.

---

### User Story 4 - A theme's style sheets, scripts, fonts, and pictures (Priority: P2)

A theme's assets are served under the site's own address, with the right type, and kept by browsers for as long as they are the same.
Templates name an asset by its path, and get an address that changes when the file does.

**Why this priority**: Pages work without them, but no real theme does.

**Independent Test**: Ask for each asset of a theme, with and without what the browser has kept, and compare type, bytes, and headers.

**Acceptance Scenarios**:

1. **Given** a theme with `assets/site.css`, **When** a visitor asks for `/assets/site.css`, **Then** the answer has the file's bytes and
   the type `text/css`.
2. **Given** a template that asks for the versioned address of `site.css`, **When** the page is shown, **Then** a browser may keep what
   that address gives for a year without asking again, and a theme with a changed `site.css` gives another address.
3. **Given** a template that names an asset that the theme does not have, **When** the theme is checked, **Then** it is a problem with
   the template's file, line, and column.
4. **Given** an address below `/assets/` with nothing at it, **When** a visitor asks for it, **Then** the theme's *not found* handler
   answers.

---

### User Story 5 - Write a theme with the SDK (Priority: P2)

A theme author writes typed route handlers in Rust or AssemblyScript: each gets the request and what was found, may ask the site for more
published content, and gives an answer. One command starts a theme project that builds, and its tests run against a fake site without a
server.

**Why this priority**: Without the SDK an author would write against raw numbers and memory. It builds on the stories above.

**Independent Test**: Start a theme project in each language, build it, run its tests, install it in a site, and see its pages.

**Acceptance Scenarios**:

1. **Given** `whisper extension new` with the kind *theme* and a language, **When** the project is built and its tests are run unchanged,
   **Then** both succeed, and the package, once sealed and signed, shows every page kind of a site.
2. **Given** two handlers for the same route, a route for a page kind that does not exist, or no fallback handler, **When** the theme is
   built, **Then** the build fails and names what is wrong.
3. **Given** a test file that sends a request with chosen content and expects a status, headers, a template, and text in the page,
   **When** the harness runs it, **Then** it passes or fails as a server would answer, and shows the difference when it fails.
4. **Given** the same theme in both languages, **When** the same test file is run, **Then** the results are the same.

---

### User Story 6 - Addresses of the theme's own (Priority: P3)

A theme can declare addresses beside the site's content, such as `/style-guide/` or `/projects/{name}/`, with a handler for each. They
are listed when the theme is checked and installed, so an administrator sees them before agreeing.

**Why this priority**: Most sites need only page kinds, but search (30) and visitor submissions (61) build on addresses that a theme owns.

**Independent Test**: Install a theme with its own routes, see them in the report, and ask for each address.

**Acceptance Scenarios**:

1. **Given** a theme with the route `/projects/{name}/`, **When** a visitor asks for `/projects/boat/`, **Then** its handler is called
   with `name` as `boat`.
2. **Given** a theme that declares two routes that one address could match, a route below `/_whisper/` or `/assets/`, or a malformed
   route, **When** it is checked, **Then** each is a problem with its place.
3. **Given** a theme with a route for an address of its own, **When** `whisper extension install` shows what it installs, **Then** the
   route and its methods are listed.

---

### Edge Cases

- `HEAD` runs the handler for `GET` and sends the same status and headers without the body.
- A request with a method other than `GET` and `HEAD`, such as a submitted form, is answered 405 as today; no handler is called.
- A template that fails while rendering, or a template name that the theme does not have, is the theme's failure: the built-in page, never half a page.
- When the *not found* handler itself fails, the visitor gets the built-in *not found* page, with 404.
- An address of the theme's own has no built-in page: 500 when its handler fails, and 503 while the theme is in quarantine or has no free place. When the theme is not
  loaded, its addresses are not known, and are *not found*.
- When a built-in page cannot be made either, as it would be too large, the visitor gets the server's short page with 500.
- A handler that gives another status than the page kind suggests, such as 404 for a post, is allowed. A status may be 200 to 203 or 400 to 599: every
  other has no page, is for redirects, or belongs to the host.
- A redirect given by a handler goes to an address on the site; one to another site is refused as the theme's failure.
- A page that would be larger than the limit of a rendering (8 MiB, feature 23) fails as a rendering does.
- An item that is published, or withdrawn, while its page is made: the whole answer is made for one moment, the request's.
- A listing asked for with more items than a call may give: the call gives the most allowed, and says that there are more.
- Text of the request that the theme shows, such as a query, is a plain value, escaped like any other.
- A site whose base address has a path: page kinds, the theme's own routes, and assets are all below it.
- A page `assets`, or a file in `media/` whose address is below `/assets/`: a problem when the site has an active theme.
- A server that stops: requests that a theme is answering finish as others do.
- The site has a plugin as well: its handlers see the theme's status and headers in `response.answering`, and cannot change them yet (26).
- A theme built for a later host interface is refused, as any extension is.

## Requirements *(mandatory)*

### Functional Requirements

**The active theme**

- **FR-001**: The site configuration MUST name the active theme by its full name, `publisher/name`, in one optional setting. No other
  theme's code MUST ever run, and no other theme's assets be served, than the active theme's and, if it has one, its parent's
  (feature 33, FR-022).
- **FR-002**: `whisper validate` MUST report a named theme that is not installed, is not a theme, or is refused, at the setting's place, with
  the themes that are installed; and MUST say when themes are installed and none is named.
- **FR-003**: A server MUST take the active theme at its start and MUST NOT change it while it runs (XI.2).
- **FR-004**: When no theme is named, or the named one cannot be loaded, the server MUST start, warn in the second case, and show the site on the
  built-in pages (FR-031). Media, redirects, and the health address MUST work.

**Routing**

- **FR-005**: The host MUST resolve every address to a page kind, as `whisper address resolve` does; a theme MUST NOT change what is at the
  address of content, and MUST NOT be asked for redirects, media, assets, or the health address.
- **FR-006**: A theme MUST be able to have a handler for each page kind: home, post, page, item of a named declared type, listing of a named
  declared type, archive of categories, tags, a named taxonomy, authors, or dates, and *not found*. A theme MUST have one *fallback*
  handler, which answers every page kind that has no handler of its own.
- **FR-007**: A theme MUST be able to declare addresses of its own: literal segments, and segments with a name that match any one segment.
  Two that could match the same address, and any below `/_whisper/` or `/assets/`, MUST be problems when the theme is checked. One that
  could match the address of content, an archive, a listing, a redirect, or media MUST be a problem of the site when it is validated. At
  serving, content MUST win.
- **FR-008**: The package's manifest MUST list every route with its methods; `whisper extension validate` and `install` MUST show them, and a
  handler that is missing for a listed route, or not listed, MUST be a problem.
- **FR-009**: Every route MUST name its method. In this feature the only method is `GET`, whose handlers also answer `HEAD`; a route with another
  method MUST be a problem when the theme is checked. The server MUST go on refusing every other method with 405 before any handler runs, and
  MUST NOT read a request's body. Adding methods later MUST NOT change what themes made for this feature do.

**What a handler is given**

- **FR-010**: A handler MUST be given: the method; the path; the query as named values; the values of the route's named segments; the headers
  that events show (feature 22) and no other; the page kind; what was found; the site's title, description, base address, and time zone; and
  the moment of the request. It MUST NOT be given the visitor's address, cookies, credentials, or any header that events do not show.
- **FR-011**: For an item, what was found MUST have its fields, address, dates, author, terms, declared custom fields, and its body as HTML that the host
  cleaned. For a listing or an archive it MUST have the items of the page asked for, the page's number, the number of pages, the addresses of the pages
  before and after, and the term, author, or dates.
- **FR-012**: A handler MUST be able to ask the host for more published content during its call: an item by its address, and listings by kind, term,
  author, dates, and custom fields that can be queried, by page. This needs the new capability `read-content`, requested in the manifest and granted
  by the site's policy. What is hidden at the moment of the request MUST be indistinguishable from what does not exist.
- **FR-013**: The whole of an answer MUST be made for one moment and one commit: every lookup and the page kind use the same.

**What a handler answers**

- **FR-014**: An answer MUST be a status with a template of the theme and its context, or a redirect to an address of the site. The host MUST render the
  template (feature 23), so every value is escaped. A theme MUST NOT be able to answer with HTML that did not come from a template; cleaned HTML MUST
  reach a template only as a value that the host made, never as one that the theme did.
- **FR-015**: A theme MUST be able to set the status, and headers from a fixed, documented list, which covers caching, language, robots, links, and content
  policy. Any other header, and a value that is not valid, MUST be refused as the theme's failure. `Set-Cookie`, `Server`, and headers that describe
  the connection or the body's length MUST NOT be on the list.
- **FR-016**: Every page of a theme MUST have safe default headers, which the theme can make stricter and never weaker: no guessing of types, no framing by
  other sites, no plug-in objects, and no change of the page's base address. They MUST NOT block the theme's own scripts and styles, in its
  templates or its assets, so that a theme can offer, for example, a switch between light and dark that the browser remembers.
- **FR-017**: Pages MUST tell caches to ask again before they are used, unless the theme says otherwise, so that visitors see changes at once.
- **FR-018**: Nothing of an answer MUST be sent before the whole of it is known to be good: a failure MUST never give half a page.

**Containment**

- **FR-019**: A route handler MUST run in the sandbox under the limits of one invocation (feature 21), with a budget apart from that of plugins' handlers. The
  work the host does for the theme, lookups and rendering, MUST be bounded too, and its results limited in size.
- **FR-020**: A handler that fails, or answers with what is not allowed, MUST end only its call: the visitor gets the built-in page of what they asked for (FR-031), or an
  error page for an address of the theme's own, which has none,
  and the log has the theme, the route, and the reason. It MUST count towards the theme's quarantine. While the theme is in quarantine, it MUST NOT be
  called, and visitors MUST get the same without it.
- **FR-021**: When there is no place to run a handler within its time, the visitor MUST get what FR-020 says, and it MUST NOT count as the theme's failure. A theme's pages
  MUST NOT take the places that plugins' handlers need, or the reverse, to the point that either never runs.
- **FR-022**: A handler MUST NOT be able to reach a model, the network, the file system, another extension, or any earlier request (VI.4, IX.3).

**Built-in pages**

- **FR-031**: WhisperCMS MUST have built-in pages for the home listing, items of every type, listings, archives, and *not found*. They MUST be shown whenever
  the active theme gives no answer for one of these: it fails, is in quarantine, has no free place, is not loaded, or none is named.
- **FR-032**: They MUST NOT run any extension's code or need any file of a package or of the site. They MUST have the status that the page kind has, 200 or 404,
  and MUST NOT be stored by caches, so that visitors see the theme again as soon as it answers.
- **FR-033**: They MUST show the site's title, the content with its title, date, author, and body, and links to the other pages of a listing; follow the device's light or dark
  mode; and meet WCAG 2.2 AA. They MUST NOT show declared custom fields, which only a theme knows the meaning of. They MUST NOT be configurable: a site that wants another look has a theme.

**Events**

- **FR-023**: The order for a request MUST be fixed: `request.received`, `content.resolved` when there is an item, the theme's handler and rendering,
  `response.answering` with the theme's status and headers, and, after the answer was sent, `response.sent`. A page MUST cause each once.

**Assets**

- **FR-024**: The files of the active theme's `assets/` MUST be served at `assets/<path>` below the base address, exactly as signed, with a type that is fixed by the
  file's extension, a tag that tells whether a kept copy is current, and parts on request, as media is. A file whose extension is not on the documented list MUST
  be a problem when the theme is checked.
- **FR-025**: Templates and handlers MUST be able to get an asset's versioned address, which changes when the file does and may be kept for a year. An
  asset that a template names and the theme does not have MUST be a problem when the theme is checked.

**SDK**

- **FR-026**: The SDK MUST offer all of this in Rust and AssemblyScript alike: typed page kinds, requests, content, and answers; registering handlers by marking
  or naming a function; lookups; and asset addresses. The build MUST write the routes and capabilities into the manifest from the code, and refuse two handlers for
  one route, an unknown page kind, and a missing fallback, naming them.
- **FR-027**: `whisper extension new` MUST make theme projects as well as plugins. The project MUST build, pass its tests, and show every page kind unchanged.
  It MUST have a light and a dark mode: the device's by default, and a switch whose choice the browser keeps, applied before the page is drawn.
- **FR-028**: `whisper extension test` MUST run a theme's handlers against a fake site: test files give the request and content, and expect the status, headers, template, context
  values, and text of the page. It MUST decide as a server does.

**Observability and documentation**

- **FR-029**: Each call of a route handler MUST leave a trace, with its route, lookups, and rendering, and metrics of its count, duration, and outcome. None may hold a
  query, a header's value, or a visitor's address.
- **FR-030**: The documentation MUST teach writing, testing, installing, and choosing a theme, in both languages, and list every page kind, route form, value, lookup, header,
  limit, and problem code. It MUST have the light and dark modes as an example, with neither cookies nor help from the server. Tests MUST run its
  examples.

### Key Entities

- **Active theme**: the installed theme that the site configuration names, loaded once at a start, with its module, templates, assets, and routes.
- **Route**: a page kind, or an address of the theme's own, with a method; listed in the manifest and bound to one handler.
- **Page kind**: what the host found at an address, with its data.
- **Theme request**: what a handler is given: the request, what was found, the site, and the moment.
- **Lookup**: a question of a handler for more published content, answered for the request's moment.
- **Theme answer**: a status, permitted headers, and a template with its context; or a redirect on the site.
- **Asset**: a signed file of the theme, with its type, its tag, and its versioned address.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With the theme of the starter, 50 visitors at a time read posts, archives, and pages of a site of 10,000 posts, and 95 % of the answers take less than 50
  milliseconds on the reference machine.
- **SC-002**: While one route of a theme never ends, or fails each time, 95 % of the answers to other visitors for media and health take less than 50 milliseconds, and none fails.
- **SC-011**: While every route of a theme fails, and while it is in quarantine, every published item and listing is answered with its content, and 95 % of these answers take less than
  50 milliseconds with 50 visitors at a time.
- **SC-003**: Of every way that a theme can fail — a crash, no end, too much memory, a wrong template, a wrong header, a wrong status, too large a page — none gives a visitor a
  partial page, ends the server, or changes another visitor's answer.
- **SC-004**: Of a million random answers that a hostile module gives, none adds a header, markup, or script to a page that the theme's templates and the documented rules do not allow.
- **SC-005**: For every hidden item of a test site — draft, scheduled, private, or below a hidden page — everything a theme can see is the same as when the item does not exist.
- **SC-006**: The same commit, request, and moment give the same bytes on macOS, Windows, and Linux.
- **SC-007**: An author with the documented tools goes from nothing to a theme of their own showing a local site in under 15 minutes, by the documentation alone.
- **SC-008**: A server with a theme of 100 templates and 100 assets starts within 1 second for a site of 1,000 posts, as the startup target says.
- **SC-009**: Every page kind, lookup, and part of an answer is in both SDKs, checked by the project's tests; the same theme in both languages gives the same pages.
- **SC-010**: A site without an active theme starts as fast as before this feature, and holds no theme's code, template, or asset in memory.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety first: untrusted theme code runs only in the sandbox, sees published content only, and can answer only through host-rendered templates and a fixed list of
  headers (IX). Performance: a page stays within the latency target (SC-001). UX and DX follow: a site can be seen, and themes are written with types.
- **Platforms**: serving on macOS, Windows, and Linux; writing themes on the same. Nothing prevents admin clients from showing previews with it later (48).
- **Core or extension**: core gives the runtime; how a site looks is always a theme, an extension. The built-in pages are part of the core, as "the core keeps serving" (IX.8) must hold for the
  site's content too. They are plain on purpose; the default theme, with the full template hierarchy, is feature 32.
- **Offline behavior**: serving and writing a theme need no network, once an author's tools are installed.
- **Extensions, agents, and models**: themes submit no change proposals yet; those come with 58 and 61. Themes have no write path of any kind (V.2). No model is needed or can be reached while a request
  is answered (VI).
- **Determinism (XI)**: the active theme and its routes are fixed at the start, routing does not depend on order, and an answer depends only on the commit, the request, and the moment.
- **Quality targets affected**: request latency, startup time, extension isolation, determinism, and test coverage.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| Active theme (`switch_theme`) | One setting in the site configuration (here); switching in the admin client (54) |
| Template hierarchy (`single.php`, `archive.php`, `404.php`, `index.php`) | A handler for each page kind, and the fallback (here); the full hierarchy in the default theme (32) |
| `functions.php` | The theme's module, in the sandbox (here) |
| The main query, `WP_Query` | What was found, and lookups (here) |
| `wp_enqueue_style()`, `get_theme_file_uri()` | Assets and their versioned addresses (here) |
| `add_rewrite_rule()` | Addresses of the theme's own (here) |
| `status_header()`, `wp_headers` | Status and permitted headers (here) |
| Child themes, menus, widgets, customizer | 33, 34, 35, 54 |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| Themes that change data, settings, or users | No extension writes anything (V.2). |
| Themes that print HTML from code | Escaping would depend on the author (IX.7); HTML comes from templates. |
| Themes that set or read cookies | One address gives every visitor the same page, and untrusted code cannot recognise a visitor. Choices such as light or dark stay in the browser. |
| Rewriting the address of content | Addresses are the site's (14), and must not depend on the theme. |

## Assumptions

- Page kinds and what is at an address come from feature 14; rendered bodies from features 16 and 18; templates from feature 23; the sandbox, grants, and quarantine from feature 21.
- `routes` in the manifest, refused as *not supported yet* until now, is what lists a theme's routes.
- The address `/assets/` is what the documentation of templates already uses in its examples.
- The addition is to the host interface; a new version of it is offered, and plugins made for the present one keep working if the plan can keep them so. If it cannot, the plan says so.
- Whether pages that a theme made are kept and used again is for the plan to decide, if SC-001 needs it; visitors must not be able to tell.
- Plugins' response proposals (26), endpoints (27), theme settings (29), search (30), feeds (31), the default theme and full template hierarchy (32), child themes (33), menus (34), regions (35),
  and discovery metadata (38) come with their own features.
- Answers other than HTML pages and redirects, such as JSON, are left for the features that need them (31, 38, 74).
- Theme handlers for `POST` come with visitor submissions (61). Until then forms of a theme use `GET`, as a search form does.
- The built-in pages show published content only. A theme that answers 404 for a published item hides it only while the theme works; what must not be seen is a draft or private.
- Themes for signed-in administrators do not exist: a server knows only visitors.
