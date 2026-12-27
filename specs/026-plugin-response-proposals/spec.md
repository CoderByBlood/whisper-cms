# Feature Specification: Plugins and Response Proposals

**Feature Branch**: `026-plugin-response-proposals`

**Created**: 2026-12-22

**Status**: Draft

**Input**: Feature 26 of `docs/features.md`: "Let plugins subscribe to events and return typed response proposals, such as status suggestions, header additions, and transform descriptors (for example, 'insert this snippet before `</head>`'). The theme accepts or discards them and applies the accepted ones through host services. The administrator can set the order in which plugins' handlers run in site configuration; plugins not named keep the order of their full names. Development mode adds trace headers and a dry-run mode for tuning plugins. This is the safe equivalent of WordPress filter and action hooks. *(IX)*"

Until now plugins only watch. With this feature they can suggest changes to the answer that a visitor is about to get. A **response proposal**
is such a suggestion: a small typed value, never code, that affects one answer and is never stored. The theme has the last word, and
WhisperCMS makes the change, so a plugin never touches the page itself.

## Clarifications

### Session 2026-12-22

- Q: May a plugin add scripts to pages? → A: Only with a separate permission, and only scripts loaded from addresses that the site's grant names. Scripts written into the page are never permitted.
- Q: Does the theme decide by rules that it declares, or by its own code for each answer? → A: By declared rules, which WhisperCMS applies. A theme that declares nothing accepts everything that the site granted.
- Q: May plugins propose caching, content policies, and links as headers? → A: Yes. Caching takes the place of the fallback only, a content policy is sent beside the others and cannot report to anyone, and links are of a fixed list that has no style sheets.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A plugin adds something to the site's pages (Priority: P1)

A site owner installs a plugin that adds a description for search engines to the head of each post, and a notice at the end of each page. In
WordPress the plugin would hook `wp_head` and `wp_footer`. Here its handler proposes what to insert and where, and visitors see it on every
page that the theme shows.

**Why this priority**: Adding to pages is what most plugins do. Without it, plugins cannot change anything a visitor sees.

**Independent Test**: Install a plugin that proposes one entry for the head and one notice for the end of the page, and grant it. Each page of the theme has
both, once, in the right place, and nothing else of the page is different.

**Acceptance Scenarios**:

1. **Given** a granted plugin that proposes an insertion at the end of the head, **When** a visitor asks for a post, **Then** the page has it just before
   `</head>`, once, and every other byte of the page is as without the plugin.
2. **Given** a page whose text, scripts, or comments contain `</head>` or `</body>`, **When** an insertion is applied, **Then** it is in the right place of the
   document, and not at the text that looks like it.
3. **Given** an insertion that is only for posts, or only for addresses below `/blog/`, **When** another page is asked for, **Then** it is not applied.
4. **Given** a proposed header that the documentation permits and the theme did not set, **When** the page is sent, **Then** the answer has it.
5. **Given** two plugins that insert at the same place, **When** a page is sent, **Then** it has both, in the order in which their handlers ran.

---

### User Story 2 - A bad plugin cannot harm the site or its visitors (Priority: P1)

A plugin is untrusted code. Whatever it proposes, visitors must get a whole, valid page.

**Why this priority**: Plugins are the main way that WordPress sites are broken into. If a proposal could break a page or slip in what the owner did
not allow, this feature would bring that back.

**Independent Test**: Run a hostile plugin that proposes markup that never closes, forbidden headers, line breaks in values, huge snippets, and
thousands of proposals. Each page stays whole, and has nothing that the documented rules do not permit.

**Acceptance Scenarios**:

1. **Given** a proposal with a header, status, place, or markup that is not permitted, **When** the plugin makes it, **Then** it is refused, the plugin is told why,
   the log says so, and the request goes on.
2. **Given** a snippet with elements that are not closed, or that close what they did not open, **When** it is applied, **Then** the rest of the page is not affected.
3. **Given** a handler that makes two proposals and then fails, **When** the page is sent, **Then** neither is applied, and the page is otherwise complete.
4. **Given** a plugin without the capability to propose, **When** it proposes, **Then** nothing changes, and the use is denied, counted, and logged.
5. **Given** a plugin in quarantine, **When** pages are asked for, **Then** they are sent without its proposals.
6. **Given** a plugin that may propose but has no grant for scripts, **When** it proposes one, **Then** it is refused, however the script is written or hidden in markup.
7. **Given** a plugin with a grant for scripts from one address, **When** it proposes one from there and one from elsewhere, **Then** only the first is on the page.

---

### User Story 3 - The theme has the last word (Priority: P1)

A theme author must be able to rely on what they designed. Plugins suggest; the theme accepts or discards.

**Why this priority**: Presentation belongs to the theme (IX.6). Without this, plugins and themes would break each other, as they do in WordPress.

**Independent Test**: Use a theme that accepts insertions in the head only, with a plugin that proposes for the head and the end of the page. Only the
first is on the pages, and the reports say that the theme discarded the second.

**Acceptance Scenarios**:

1. **Given** a theme that does not accept a kind of proposal, **When** a plugin makes one, **Then** it is discarded, and the trace says that the theme did.
2. **Given** a theme that set a header, **When** a plugin proposes the same header, **Then** the theme's stays, unless the header is one that can be there more than once: then both are sent.
3. **Given** two plugins that propose different values where only one is possible, **When** the answer is made, **Then** the first in the order of the handlers wins,
   and the other is reported as discarded.
4. **Given** the built-in pages, **When** they are shown, **Then** no proposal is applied to them.
5. **Given** a theme that declares nothing about proposals, **When** a granted plugin makes one, **Then** it is accepted.
6. **Given** a theme and a site, **When** either is validated, **Then** the report says what the theme accepts, and which granted plugins it will never use anything of.

---

### User Story 4 - A plugin suggests another answer (Priority: P2)

A plugin for maintenance times suggests the status 503, and one for withdrawn content suggests 410, or sends visitors to another page of the site.

**Why this priority**: It replaces what WordPress plugins do in `template_redirect` and `status_header`. It is needed less often than adding to pages.

**Independent Test**: Install a plugin that suggests 410 for one address and a redirect for another. Visitors get the theme's page for that status without the
content, and the redirect.

**Acceptance Scenarios**:

1. **Given** a plugin that suggests 410 for a post before its page is made, **When** the theme accepts it, **Then** the visitor gets status 410 with the theme's
   page for what is not there, and the post's content is not in it.
2. **Given** a plugin that suggests a redirect to another address of the site, **When** the theme accepts it, **Then** the visitor is redirected.
3. **Given** a redirect to another website, **When** it is proposed, **Then** it is refused.
4. **Given** content that is hidden from visitors, **When** a plugin suggests status 200, **Then** the content stays hidden: no proposal shows what the site does not.

---

### User Story 5 - The administrator sets the order of plugins (Priority: P2)

Where two plugins want the same, the order decides. The administrator chooses it.

**Why this priority**: The order by name is fixed but arbitrary. It starts to matter as soon as plugins can change answers.

**Independent Test**: With plugins `acme/a` and `beta/b` that propose the same header, `acme/a` wins. Name `beta/b` first in the site configuration, and it wins.

**Acceptance Scenarios**:

1. **Given** no order in the site configuration, **When** an event is dispatched, **Then** handlers run in the order of the plugins' full names, as before.
2. **Given** an order that names some plugins, **When** an event is dispatched, **Then** those run first, in that order, and the others after them by full name.
3. **Given** an order that names a plugin twice, a theme, or a plugin that is not installed, **When** the site is validated, **Then** the report names it at its place.

---

### User Story 6 - See what plugins do, and try them without effect (Priority: P2)

A plugin author, or an administrator who wonders why a page looks as it does, wants to see which plugin proposed what, and what became of it.

**Why this priority**: What a plugin does to a page is invisible otherwise. It is why "disable all plugins, one after another" is the usual advice for WordPress.

**Independent Test**: Start the server in development mode and ask for a page: its headers name each proposal, its plugin, and whether it was applied. Start it
as a dry run: the headers are the same, and the page is as without plugins.

**Acceptance Scenarios**:

1. **Given** development mode, **When** a page is sent, **Then** its trace headers say which handlers ran and how long, and for each proposal its plugin, its kind, and
   whether it was applied, or why not.
2. **Given** a dry run, **When** a page is sent, **Then** all handlers ran and their proposals were judged, and the answer is the same as without them, but for the trace headers.
3. **Given** a server that is not in development mode, **When** any page is sent, **Then** no header tells anything about plugins or the theme.
4. **Given** a server that other machines can reach, **When** it is started in development mode, **Then** it does not start, and says why.

---

### User Story 7 - Write and test such a plugin with the SDK (Priority: P2)

A developer writes a plugin that proposes, in Rust or AssemblyScript, with types that make most mistakes impossible.

**Why this priority**: Without the SDK, authors would write the bytes of proposals by hand.

**Independent Test**: Follow the documentation to write a plugin that adds a header and a notice, test it with a test file, and see it on a local site.

**Acceptance Scenarios**:

1. **Given** the SDK in either language, **When** a handler proposes a status, a header, an insertion, or a redirect, **Then** it uses a typed function, and is told if it was refused and why.
2. **Given** a test file that expects certain proposals, **When** the plugin makes others, **Then** the test fails and shows the difference.
3. **Given** a test file of a theme that gives it proposals, **When** the test runs, **Then** it can expect which were accepted, and what the page has.

---

### Edge Cases

- **A page without a head or a body**, because the theme's template has none: an insertion that has no place is discarded and reported.
- **A redirect, media, an asset, or the health address**: WhisperCMS answers these itself, so no proposal is applied. Handlers still see their events as before.
- **A theme that fails after proposals were accepted**: the visitor gets the built-in page, without any proposal.
- **A handler of `response.sent`, `system.started`, or `system.stopping` that proposes**: refused as out of phase, as no answer is left to change.
- **A status or redirect proposed in `response.answering`**: refused, as the page is made. Headers and insertions are possible.
- **`HEAD` requests, and visitors who ask whether their copy is current**: they get the headers and the tag of the page with its insertions.
- **Two proposals of one plugin for the same header**: the first counts.
- **Insertions that would make the page too large**: those that do not fit are discarded, in order, and reported.
- **A site without plugins that propose**: nothing is prepared, and pages are sent as fast as before.
- **A theme made before this feature**: it goes on working, unchanged, and accepts everything, as it declares nothing.
- **A theme whose content policy blocks a plugin's script**: the browser does not run it. A plugin cannot weaken the theme's policy, and the documentation says so.
- **A plugin's content policy that blocks the theme's or another plugin's scripts**: the browser does not run them. The administrator chose that plugin, the trace names it, and a theme can refuse content policies.
- **A page that a plugin lets caches keep for long**: visitors may see it after it was changed or unpublished, as with a theme that does so. The documentation says so.
- **A header value that holds a second policy or link after a comma**: refused.
- **A script whose address leads elsewhere, or whose content changes later**: WhisperCMS cannot see that. The grant's description and the documentation say that whoever controls the address controls what visitors see.

## Requirements *(mandatory)*

### Functional Requirements

**Making proposals**

- **FR-001**: A handler of `request.received`, `content.resolved`, or `response.answering` MUST be able to make response proposals of these kinds: a *status*, a *redirect*,
  a *header*, and an *insertion*; since later features also an *entry of a menu* (34, AD-139) and a *widget* (35, AD-141), and insertions into feeds (31, AD-128). A status, a redirect, an entry of a menu, or a widget MUST be possible only before the page is made (changed on 2026-12-26 by features 34 and 35). Any other handler that proposes MUST be refused as out of phase.
- **FR-002**: Making proposals MUST need a new capability, requested in the manifest and granted in the site's policy, under the rules of feature 21. It MUST NOT be part of `observe-requests`.
- **FR-003**: Every proposal MUST be checked when it is made. One that is not permitted MUST be refused with a reason that the handler receives, MUST be logged and counted, and MUST NOT count as a failure of the plugin.
- **FR-004**: One handler MUST be limited to 16 proposals, one insertion to 16 KB, and the insertions of one answer to 128 KB together. A widget counts as an insertion, and one plugin may add at most 20 entries to the menus of a page (changed on 2026-12-26 by features 34 and 35).
- **FR-005**: The proposals of a handler that fails or exceeds its budget MUST all be discarded. No proposal MUST be stored, or affect any other answer.
- **FR-006**: A handler MUST NOT see the proposals of other plugins, or the page.

**Kinds of proposals**

- **FR-007**: A *status* MUST be one of a fixed, documented list of errors, such as 403, 404, 410, 451, and 503. When it is accepted, the theme MUST make its page for what is not there, with that status, and MUST NOT be given the content. No proposal MUST show content that visitors may not see.
- **FR-008**: A *redirect* MUST lead to an address of the site. One that leads elsewhere, or to the address asked for, MUST be refused.
- **FR-009**: A *header* MUST be from a fixed, documented list and have a valid value. It MUST only add: a proposal MUST NOT replace or remove a header that the theme or WhisperCMS set, or weaken the safe defaults of pages (feature 25, FR-016). The one exception is caching: a proposal takes the place of what WhisperCMS sends when the theme says nothing (feature 25, FR-017). `Set-Cookie`, `Server`, and headers that describe the connection or the length MUST NOT be on the list.
- **FR-010**: An *insertion* MUST name one of a fixed list of places: the start or the end of the head, or the start or the end of the body. In a feed the places are the feed, each entry, and the start or the end of each entry's text (changed on 2026-12-25 by feature 31, AD-128). It MAY have conditions: page kinds, and the start of the path. WhisperCMS MUST find the place by the structure of the document, not by its text.
- **FR-011**: What an insertion holds MUST be whole by itself: it MUST NOT open or close anything outside itself, whatever the plugin sends. It MUST have only what its place permits: entries of the head in fixed, documented forms, such as a description, in the head, and safe HTML in the body, by the same rules as the HTML in content (feature 16). An entry MUST NOT send visitors elsewhere, change the page's base address, or load a style sheet. The names of descriptive entries are open, except those that affect privacy or appearance, which MUST be refused; the relations of links MUST be of a fixed list.
- **FR-012**: A *script* MUST be an insertion of its own kind that names an encrypted address to load it from. It MUST need a second capability, apart from the one to propose, whose grant names the addresses, whole or by their start, that scripts may come from. Without a matching grant it MUST be refused. A script written into the page, in any form, MUST NOT be possible.
- **FR-032**: Where that capability is shown, in reports, in grants, and in the documentation, it MUST say that such a plugin, and whoever controls the address, can change what visitors see and read what they enter on the page.

**Deciding and applying**

- **FR-013**: The theme MUST decide which proposals are used, by rules that it declares: whether it accepts statuses, redirects, headers, content policies, scripts, and insertions at each place, and since later features entries of menus (34), widgets (35), and what is for feeds, apart from pages (31). What it does not mention MUST be accepted. WhisperCMS MUST apply the rules, without running the theme's code for it.
- **FR-034**: A *content policy* MUST be a header that is sent beside every other content policy, so that it can only make a page stricter. It MUST have only directives of a fixed, documented list, and none that reports to an address.
- **FR-035**: A *link* header MUST have one address and one relation of a fixed, documented list, which MUST NOT have style sheets, and MUST NOT run a script.
- **FR-033**: The rules MUST be in the theme's package, checked with it, and shown by `whisper extension validate` and `install`. `whisper validate` MUST tell of plugins that may propose what the active theme never accepts, as a notice.
- **FR-014**: WhisperCMS MUST apply the accepted proposals, in the phase *apply*, before anything of the answer is sent. Neither the plugin nor the theme MUST change the page itself.
- **FR-015**: Where proposals conflict, the theme's own answer MUST win over every proposal, and then the first in the site's order of plugins (FR-019), whichever event each handled; for one plugin, the first that it made. An accepted status is no conflict with the theme's: the page has it, whatever status the theme's code sets. Insertions at one place, content policies, links, and `Vary` MUST NOT conflict: all are applied, in that order.
- **FR-016**: Proposals MUST be applied only to pages that the active theme made, and to feeds, also those that WhisperCMS makes itself, while the site has an active theme, whose rules decide (changed on 2026-12-25 by feature 31, AD-126). Built-in pages, redirects of the site, media, assets, and the health address MUST be as without them. An accepted redirect needs no page, so it MUST be followed also while the active theme is failing; without an active theme it MUST NOT be.
- **FR-017**: The tag of a page MUST be that of the page as it is sent, so that a visitor's copy is current only if the insertions are the same.
- **FR-018**: Themes made before this feature MUST go on working without being built again.

**Order**

- **FR-019**: The site configuration MUST have an optional list of plugins' full names that sets the order of their handlers, for every event. Plugins that it does not name MUST come after those it names, in the order of their full names.
- **FR-020**: `whisper validate` MUST report a name in the list that is there twice, is a theme's, or is not installed, at its place. The order MUST be taken at the start of a server, MUST NOT change while it runs, and MUST be part of the fingerprint that says whether two servers give the same answers.

**Development mode**

- **FR-021**: `whisper serve` MUST have a development mode, off unless asked for, that adds trace headers to each answer of the active theme: the route, the handlers with their outcome and duration, and each proposal with its plugin, its kind, and whether it was applied, discarded by the theme, in conflict, or without a place. Their size MUST be limited; what does not fit MUST be counted.
- **FR-022**: Development mode MUST have a dry run, in which handlers run and proposals are judged and traced, but none is applied.
- **FR-023**: A server MUST refuse to start in development mode when other machines can reach it. Without the mode, no answer MUST tell anything of plugins.
- **FR-024**: Trace headers MUST NOT have the values of headers, the text of insertions, or queries.

**Containment and cost**

- **FR-025**: Making proposals MUST be part of the handler's own budget (feature 22). The work that WhisperCMS does for them MUST be bounded, and MUST NOT slow requests of a site whose plugins propose nothing.
- **FR-026**: The refusal of a proposal, or its discarding, MUST NOT stop the request, another handler, or the theme.

**SDK, reports, and documentation**

- **FR-027**: The SDK MUST offer every kind of proposal, with types, in Rust and AssemblyScript alike. The build MUST write the new capabilities into the manifest from the code.
- **FR-028**: `whisper extension test` MUST let test files expect the proposals of a plugin and the refusals, and MUST let those of a theme give it proposals and expect what became of them. It MUST decide as a server does.
- **FR-029**: `whisper extension validate`, `install`, and `whisper serve` MUST say which plugins may propose, and in what order handlers run.
- **FR-030**: Proposals MUST be counted by kind and result and be in the traces of requests, without their values.
- **FR-031**: The documentation MUST list every kind, status, header, place, condition, limit, and reason for a refusal, and MUST show a plugin and a theme that use them, as examples that tests run. It MUST say that built-in pages ignore proposals, so a status that a plugin suggests is no safe way to withdraw content, and that unpublishing it is.

### Key Entities

- **Response proposal**: a typed suggestion for one answer, made by one plugin: a status, a redirect, a header, or an insertion.
- **Insertion**: what to add, HTML or a script's address, one of the fixed places, and optional conditions.
- **Acceptance rules**: what the theme's package says about the proposals that it accepts.
- **Decision**: what became of a proposal: applied, discarded by the theme, in conflict, without a place, or refused, with the reason.
- **Handler order**: the site's list of plugins that run first, followed by all others by name.
- **Trace**: for one answer in development mode, the handlers that ran and the decision on each proposal.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site whose plugins propose nothing answers as fast as before this feature: its 95th percentile is within 2 % of the previous version's.
- **SC-002**: With 20 plugins that each propose one header and one insertion of 1 KB, 95 % of pages take at most 5 milliseconds longer than without them.
- **SC-003**: Of a million random proposals from a hostile plugin, none adds a header, an element, an attribute, or a script that the documented rules do not permit, and none changes any other part of a page.
- **SC-004**: The same commit, request, and moment give the same page and the same decisions on macOS, Windows, and Linux.
- **SC-005**: For every hidden item of a test site, no combination of proposals gives a visitor anything different from what they get when the item does not exist.
- **SC-006**: From the trace headers alone, a developer names the plugin behind each addition to a page, for every page of a test site with 5 plugins.
- **SC-007**: A developer goes from nothing to a plugin that adds a notice to the pages of a local site in under 15 minutes, by the documentation alone.
- **SC-008**: Every kind of proposal is in both SDKs, checked by the project's tests; the same plugin in both languages gives the same pages.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: plugins stay untrusted, suggest small typed values, and never touch the page; each is checked, the site grants the right to propose, scripts need a grant of their own that names where they come from, and the theme decides (IX.3, IX.5, IX.6). Performance follows: proposals stay
  within the handlers' budget and cost nothing when unused (SC-001, SC-002). DX: what plugins do can be seen (US6).
- **Platforms**: the server on macOS, Windows, and Linux; writing plugins on the same. The rules are pure logic, so previews in admin clients can use them later.
- **Core or extension**: core. It decides what plugins may do to answers, so it cannot be one itself.
- **Offline behavior**: everything works without a network.
- **Extensions, agents, and models**: response proposals never persist, and are not change proposals (V.2), which come with 58. No model is needed or can be reached (VI).
- **Determinism (XI)**: the order is fixed at the start, and decisions depend only on the commit, the theme's declared rules, the request, the moment, and the state of quarantine, which is reported.
- **Quality targets affected**: request latency, extension isolation, determinism, optional features, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `wp_head`, `wp_body_open`, `wp_footer` | Insertions at the head and the body (here) |
| `wp_headers`, `send_headers` | Headers (here) |
| `wp_enqueue_script()` of a plugin | Scripts from granted addresses (here) |
| `status_header`, `template_redirect`, `wp_redirect()` | Status and redirect (here) |
| Hook priorities | The order in the site configuration (here) |
| Query Monitor, `SAVEQUERIES` | Trace headers and the dry run (here) |
| `the_content`, `the_title` filters, shortcodes | Content components (36) |
| Widgets of plugins | Regions and widgets (35) |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| Rewriting the finished page (`ob_start`) | A plugin never has the page (IX.6). |
| Removing or replacing parts of a page | What a page shows is the theme's; plugins only add. |
| Plugins that remove another's hooks | One extension cannot change another; the administrator sets the order or withdraws a grant. |
| Cookies | Untrusted code cannot recognise a visitor (feature 25). |

## Assumptions

- `docs/arc42` lets a transform name a selector and other operations. This feature has one operation, to insert, and a fixed list of places. Others can be added when a use needs them.
- Technical debt TD-47 expected an order that extensions declare. The roadmap gives the order to the administrator, and this spec follows it.
- Redirects are included because feature 22 left "changing where a request goes" to this feature.
- Built-in pages stay free of proposals, because they must work whatever extensions do (feature 25, FR-032).
- A development server is one on the administrator's own machine. Showing the trace of a public server is not needed.
- Plugins have no files that visitors can load; assets are the theme's (feature 25). So a plugin's script is at an address outside the plugin's package.
- Structured data for search engines, which is written as a script element, comes with discovery metadata (38).
- A theme that wants to judge single proposals by its own code is a later addition, if a use needs it; it would not change themes made for this feature.
- Events that plugins define (81), endpoints (27), settings of extensions (29), regions and widgets (35), and content components (36) come with their own features.
