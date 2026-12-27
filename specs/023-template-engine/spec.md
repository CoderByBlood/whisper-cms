# Feature Specification: Template Engine

**Feature Branch**: `023-template-engine`

**Created**: 2026-12-20

**Status**: Draft

**Input**: User description: "Feature 23. Template engine — Implement the template engine as a runtime adapter: templates are
precompiled when a theme is loaded and rendered by the host with a context the theme supplies, with partials, layouts, and automatic
output escaping. *(VIII, IX)*"

**Terms**: A *template* is a file in a theme's `templates/` folder: HTML with places where values go, conditions, and loops. A
*context* is the data that a template is rendered with: text, numbers, true or false, lists, named fields, and HTML that the host has
already cleaned. A *partial* is a template that other templates include, such as a header or the summary of one post. A *layout* is a
template that gives a page its frame, with named *blocks* that the templates built on it fill. *Escaping* turns characters that mean
something in HTML into text, so that a value is shown and never acts as markup or script. A *template language* is one of the syntaxes that the host knows how to compile; a theme names the one
its templates are written in. To *precompile* is to read and check every
template once, when a theme is loaded, so that rendering never reads or parses a template again.

## Clarifications

### Session 2026-12-20

- Q: Can a theme choose its own template engine? → A: It chooses a template language in its manifest (`template_language`); every
  language is compiled and rendered by the host with the same guarantees.
- Q: Which two template languages does the host offer first? → A: Twig/Jinja style (`jinja`) and Liquid (`liquid`).
- Q: Should both languages come in this feature? → A: No (revised during planning): this feature offers `jinja`, built on an existing
  engine with the host's own escaping; Liquid is left for later, keeping `template_language` so that adding a language breaks nothing.
- Q: How deep is escaping? → A: Context-aware: text, attribute values, and URL attributes each escaped their own way, unsafe URLs
  replaced, and values refused inside `<script>`, `<style>`, and event attributes when the theme is checked.
- Q: May a template mark other values as safe to output unescaped? → A: No; only HTML that the host produced and cleaned is ever
  output unescaped.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A theme's pages are made from templates, safely (Priority: P1)

A theme author writes templates for their pages: a layout with the site's header and footer, partials for repeated parts, and a template
for each kind of page. The host renders a template with a context. Every value from the context is escaped where it lands, so a post
title such as `<script>alert(1)</script>` shows as text, and a value can never add markup, attributes, or script to the page.

**Why this priority**: Presentation is what themes are for (IX.6), and output that cannot inject script is what makes untrusted
content and untrusted themes safe to serve. Everything later that shows a page (25, 32) renders through this.

**Independent Test**: Render a set of templates with contexts that hold hostile values, and compare the output byte for byte with what
is expected: values escaped, layouts and partials composed, conditions and loops applied.

**Acceptance Scenarios**:

1. **Given** a template that shows `title` and a context whose `title` is `Fish & <Chips>`, **When** it is rendered, **Then** the
   output has `Fish &amp; &lt;Chips&gt;`.
2. **Given** a template built on a layout that fills its blocks `title` and `main`, **When** it is rendered, **Then** the output is
   the layout with those blocks filled, and the layout's defaults where a block is not filled.
3. **Given** a template that includes the partial `post-summary` for each post in a list, **When** it is rendered with three posts,
   **Then** the output has three summaries in the list's order.
4. **Given** a context value that holds HTML that the host cleaned, such as the body of a post, **When** a template shows it,
   **Then** it is output as HTML, unchanged.
5. **Given** the same templates and the same context, **When** they are rendered on macOS, Windows, and Linux, **Then** the output is
   the same bytes.

---

### User Story 2 - Mistakes in templates are found before a server uses them (Priority: P1)

A theme author or an administrator checks a theme, with `whisper extension validate`, `whisper extension install`, or
`whisper validate`. Every template is compiled. A template that cannot be compiled — a tag not closed, a partial or layout that does
not exist, a block named twice, partials that include each other in a circle — is a problem with its file, line, column, and what to
do. A server starts with a theme only if every template compiles; otherwise it serves without the theme, as for any refused package.

**Why this priority**: A template error found while a visitor waits is an outage. Finding all of them when the theme is checked is the
point of precompiling (XI.1), and it costs nothing per request.

**Independent Test**: Validate theme packages, each with one kind of mistake, and compare the problems reported with those expected;
validate a good theme and see no problem.

**Acceptance Scenarios**:

1. **Given** a template with `{% if` never closed, **When** the theme is validated, **Then** one problem names the template, the line
   and column of the opening, and says what is missing.
2. **Given** templates `a` and `b` that include each other, **When** the theme is validated, **Then** the circle is a problem that names
   both.
3. **Given** a theme with ten mistakes in five templates, none of them a second syntax error inside an expression of the same template,
   **When** it is validated, **Then** all ten are reported at once.
4. **Given** a committed theme with a template that does not compile, **When** `whisper serve` starts, **Then** it warns, names the
   problem, and serves without the theme.

---

### User Story 3 - A template cannot slow or break the server (Priority: P1)

Themes are untrusted (IX.1). A template that loops over a long list inside another long list, includes partials many levels deep, or
produces an enormous page stops at a fixed limit. That rendering fails with a clear reason, the visitor gets an error page, and every
other request is unaffected.

**Why this priority**: Templates run in the host, outside the sandbox, so the host must bound them itself (IX.2, IX.8).

**Independent Test**: Render templates made to exceed each limit, and check that each fails with its reason within a fixed time and
memory, and that a good template rendered at the same time is not slowed beyond the request latency target.

**Acceptance Scenarios**:

1. **Given** a template that nests loops to produce more than the output limit, **When** it is rendered, **Then** rendering stops at the
   limit with the reason "the page is too large", and no more memory is taken than the limit.
2. **Given** partials nested more deeply than the depth limit, **When** the theme is checked, **Then** it is refused with a problem
   that says the partials are nested too deeply, and names the chain.
3. **Given** a template that does more work than its budget, **When** it is rendered, **Then** rendering stops with the reason "the
   template did too much work".

---

### User Story 4 - A theme author tries a template without a server (Priority: P2)

A theme author renders one template of their theme with a context from a file, and sees the HTML, or the problems that stop it. This is
how a theme is built and tested before theme routing (25) exists, and stays the quickest way to try a template afterwards.

**Why this priority**: It makes this feature usable on its own, and it is how authors and tests check templates. It is developer
experience, which comes after safety and performance.

**Independent Test**: Run the command on a theme folder with a template and a context file, and compare its output with the expected
HTML; run it with a broken template and see the problems and a failing exit status.

**Acceptance Scenarios**:

1. **Given** a theme folder and a context file, **When** the author renders `post` with it, **Then** the HTML is printed, and nothing
   is written anywhere.
2. **Given** a context that is not valid, **When** the author renders, **Then** the problem names the file, line, and column of the
   context.

---

### User Story 5 - Write templates from the documentation (Priority: P3)

A theme author learns the template language from the documentation: every tag, test, and filter, how layouts and partials work, what is
escaped and how, the limits, and a complete example of a small theme's templates.

**Why this priority**: Without it nobody writes themes, but it builds on everything above.

**Independent Test**: Render the documentation's examples and compare them with the output that the documentation shows.

**Acceptance Scenarios**:

1. **Given** the documentation's example templates and context, **When** they are rendered, **Then** the output is what the
   documentation shows.
2. **Given** the list of filters in the documentation, **When** it is compared with the filters that the engine has, **Then** they are
   the same.

---

### Edge Cases

- A value that is missing from the context renders as nothing; in a condition it is false, and in a loop it is an empty list. A
  template can test whether a value is there.
- A value of the wrong kind, such as a loop over a number, is a rendering error with the template, line, and column, not a crash.
- Text in a template that is not valid UTF-8 is a problem when the theme is checked.
- A template file name that ends neither in `.html` nor, for feeds, in `.xml` is not a template; such a file in `templates/` is a problem
  (changed on 2026-12-25 by feature 31, AD-127).
- A layout built on another layout is allowed, up to the depth limit; a layout built on itself, directly or not, is a circle.
- A partial or layout named with a path outside `templates/`, or with `..`, is a problem.
- Whitespace is kept as written, except where a tag asks for it to be trimmed, so output is predictable.
- Numbers are shown the same way on every platform; very large and fractional numbers too.
- Dates are shown in the site's time zone (`site.time_zone`), with fixed rules, not the machine's settings.
- A context with fields in a different order renders the same output when the template does not loop over those fields; a loop over
  named fields goes in the order of their names.
- A theme with no templates is allowed; it simply has nothing to render, and needs no `template_language`.
- A theme whose manifest names a language that this host does not offer, such as one added in a later version, is refused with a
  problem that names the languages this host offers.

## Requirements *(mandatory)*

### Functional Requirements

**Templates and their language**

- **FR-001**: A theme's templates MUST be the `.html` files under `templates/` in its package; each is named by its path below
  `templates/`, without `.html` (for example `partials/post-summary`). Templates for feeds are the `.xml` files there, whose names keep
  their ending, such as `feed.xml` (changed on 2026-12-25 by feature 31, AD-127).
- **FR-002**: The host MUST offer the template language Twig/Jinja style, named `jinja` (`{{ post.title }}`, `{% if %}`,
  `{% for %}`, `{% extends %}`, `{% block %}`, `{% include %}`); other languages may be added later. Every language MUST provide: output of values and of fields of values; conditions with else-if and else; loops over lists and over
  named fields, with the position in the loop and an else for an empty list; comparisons and `and`, `or`, `not`; comments; trimming of
  whitespace next to a tag; and the fixed set of tests and filters (FR-007).
- **FR-002a**: A theme's manifest MUST name the language of its templates in `template_language`. The setting is required for a theme
  that has templates, and is a problem in a plugin's manifest; a language that the host does not offer is a problem that lists the
  languages it does. All templates of one theme use one language.
- **FR-002b**: Every template language MUST be compiled and rendered by the host, never by an extension, and MUST meet every requirement
  of this feature alike: the same escaping, limits, problems, determinism, and the same context. Adding a language later MUST NOT
  change how themes in the existing languages are compiled or rendered.
- **FR-003**: A template MUST be able to include a partial, with the current context or with values given at the include.
- **FR-004**: A template MUST be able to build on one layout and fill its named blocks; a block not filled MUST show the layout's
  default for it. A template MAY show the layout's content of a block within its own.
- **FR-005**: The language MUST NOT allow defining functions or macros that run code, reading files, calling the host or extensions,
  reaching the environment, time, or randomness, or evaluating text as a template (IX.7). Everything a template shows comes from the
  template and its context.
- **FR-006**: The same templates and context MUST render the same bytes on every supported platform (XI.3).
- **FR-007**: The tests and filters MUST be a fixed, documented set, with the same names and results in every language where the
  language's own syntax allows, including at least: whether a value is there; empty; length;
  lower and upper case; trimming; shortening text to a number of characters at a character; joining a list; the first and last items;
  default values; formatting numbers; formatting dates in the site's time zone; and encoding a value for a URL's path or query.

**Escaping**

- **FR-008**: Every value from the context MUST be escaped for the place in the HTML where it is output, with no setting that turns
  escaping off for a template or a theme. Escaping MUST be context-aware: text and attribute values are each escaped their own way;
  in attributes that hold a URL, such as `href`, `src`, and `action`, a value whose scheme is not `http`, `https`, `mailto`, `tel`, or a relative
  address (such as `javascript:` or `data:`) is replaced with a harmless one; and a template that puts a value inside `<script>`,
  `<style>`, an event attribute such as `onclick`, a `style` attribute, or a tag or attribute name is a problem when the theme is
  checked. Only in `<style>` and in a `style` attribute a value is permitted if its last filter is `css`, which lets nothing through but
  what is safe there (changed on 2026-12-24 by feature 29, AD-117).
- **FR-009**: A value MUST be output as HTML without escaping only when it is HTML that the host itself produced and cleaned, such as the
  body of an item rendered from Markdown under the site's `[html]` rules. A language MUST NOT offer a way to mark any other value as safe
  (such as a `raw` or `safe` filter); a template that tries is a problem when the theme is checked, and a
  theme that wants its own markup writes it in the template.
- **FR-010**: Escaping MUST NOT change what a visitor reads: every character that is escaped MUST appear in the browser as written.

**Precompiling**

- **FR-011**: Every template of a theme MUST be compiled when its package is checked: by `whisper extension validate`, `whisper
  extension install`, `whisper validate`, and `whisper serve` at every start. Rendering MUST NOT read or parse a template.
- **FR-012**: A template that does not compile MUST be a problem with the template's file, line, and column and the action to fix it;
  all problems of a theme MUST be reported at once, except that within one template only the first syntax error inside an expression
  is reported.
- **FR-013**: References between templates MUST be resolved when compiling: a missing partial or layout, a block defined twice in one
  template, and a circle of includes or layouts MUST each be a problem.
- **FR-014**: A theme with a problem in a template MUST be refused like any refused package: the server warns and serves without it.
- **FR-015**: Precompiled templates MUST be part of the state that a theme's package fingerprint stands for, so that the same commit
  gives the same templates (XI.3).

**Limits**

- **FR-016**: Rendering MUST stop with a reason, without taking more memory than the limit, when the output would exceed 8 MiB, or when
  it does more than a fixed budget of work (counted in steps of the engine, never timed). Partials and layouts nested more than 32 deep
  MUST be refused when the theme is checked; names of partials and layouts are literal, so the depth is known in advance.
- **FR-017**: A template MUST NOT exceed 1 MiB, and a theme MUST NOT have more than 1,000 templates; larger ones are problems when
  checked.
- **FR-018**: A rendering that fails MUST affect only that rendering: the request that needed it gets an error page, and every other
  rendering continues.

**Rendering and its port**

- **FR-019**: Rendering MUST be a port of the application, implemented by a runtime adapter, which renders a named template of the active
  theme with a context and gives the HTML or the reason it failed (I, AD-033).
- **FR-020**: Rendering MUST cost no more than a purpose-built function that writes the same HTML would, within a stated margin, and a
  site without a theme MUST have no template engine at all (VIII).
- **FR-021**: `whisper theme render <FOLDER> <TEMPLATE> [--context FILE] [--time-zone ZONE] [--format human|json]` MUST compile the
  theme in `FOLDER`, in the language its manifest names, and render `TEMPLATE` with the context in `FILE` (JSON or TOML), print the HTML, or print the problems and exit with a failing status. It
  MUST NOT run the theme's module or write anything. Dates are shown in `ZONE`, by default UTC.

**Observability and documentation**

- **FR-022**: Each failed rendering MUST be logged with the theme, the template, line, and column, and the reason, and counted by reason;
  renderings MUST be timed. No value of the context is logged.
- **FR-023**: `docs/guide/templates.md` MUST document each language: every tag, test, and filter, escaping, layouts and partials, the limits,
  the problem codes, and a complete example in each language, which tests render;
  `docs/guide/extensions.md` MUST document `template_language`.

### Key Entities

- **Template language**: a syntax the host compiles, named in a theme's manifest; every language gives the same guarantees.
- **Template**: a file under `templates/` with its name, its compiled form, and the templates it includes or builds on.
- **Compiled theme templates**: every template of a theme, compiled and checked together, ready to render; made once per load.
- **Context**: the values a template is rendered with: text, numbers, booleans, lists, named fields, dates, and cleaned HTML.
- **Rendering**: one use of a compiled template with a context, giving HTML or a reason it failed, under the limits.
- **Template problem**: a mistake found when compiling, with file, line, column, code, and what to do.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In each template language, of a million random hostile values shown in every place that a template can show a value, none adds markup, an attribute,
  or script to the output.
- **SC-002**: A typical post page — a layout, five partials, and a body of 20 KB — renders within 1 ms at the 95th percentile on the
  reference machine, so the request latency target (p95 < 50 ms) keeps its room.
- **SC-003**: A theme of 100 templates compiles within 100 ms, so it adds little to a start (< 1 s for a medium site).
- **SC-004**: Every template that exceeds a limit stops within 100 ms and takes at most 8 MiB more memory than a good one; renderings at
  the same time keep the request latency target.
- **SC-005**: The same templates and contexts render the same bytes on macOS, Windows, and Linux, for every example of the
  documentation and a set of random contexts.
- **SC-006**: Every mistake of the documented kinds is reported with its file, line, and column, all at once, and no template that
  compiles ever fails to render because of a reference to another template.
- **SC-007**: A site without a theme starts and serves with no template engine in memory.
- **SC-008**: Rendering the SC-002 page takes at most four times the instructions that the same page written by hand in Rust, with
  the same escapers, takes, so that templates' cost stays close to code's (VIII.4).

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: values are escaped automatically and cannot be turned into markup or script, templates cannot run code or
  reach anything outside their context, and their cost is bounded (IX.1, IX.2, IX.7). Performance follows: templates are compiled once
  and rendering is bounded and measured (VIII, SC-002).
- **Platforms**: the server on macOS, Windows, and Linux; the engine has no platform code, so admin clients can render previews with it
  later (XVIII).
- **Core or extension**: core, as a runtime adapter behind an application port (AD-033). Themes supply templates and contexts; they
  cannot change how templates are compiled or escaped.
- **Offline behavior**: everything works without a network.
- **Extensions, agents, and models**: templates are extension content; nothing in a template calls an extension or a model (VI).
- **Determinism (XI)**: templates are compiled at load, never at request time, and the same templates and context give the same bytes
  (XI.1, XI.3).
- **Quality targets affected**: extension isolation, request latency, startup, determinism, error transparency, extension API, and
  test coverage.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| Theme template files (`single.php`, `page.php`, `index.php`) | Templates (here); which one a request uses is the theme's routing (25) |
| `get_header()`, `get_footer()`, `get_sidebar()`, `get_template_part()` | Partials and layouts (here) |
| `esc_html()`, `esc_attr()`, `esc_url()`, `wp_kses()` | Automatic escaping (here), and the host's cleaning of content (16) |
| The Loop (`have_posts()`, `the_post()`) | Loops over lists in the context (here); the theme supplies the list (25) |
| Template tags (`the_title()`, `the_date()`, `the_permalink()`) | Values of the context, with filters for dates and text (here) |
| `date_i18n()` and the site's time zone | The date filter, in `site.time_zone` (here) |
| Template hierarchy | Theme routing (25) and the default theme (32) |
| Child themes overriding templates | Child themes (33) |
| Widgets, sidebars | Theme regions (35) |
| Shortcodes, blocks, patterns | Content components (36) |
| Translating a theme's strings (`__()`, text domains) | Later; the site's content and its theme speak the site's language |

Left out on purpose:

| WordPress | Why |
| --- | --- |
| PHP in templates, calling any function | Templates run no code (IX.7); a theme's logic runs in its sandboxed module (25). |
| Output that is not escaped unless the author remembers to | Escaping is automatic and cannot be turned off (FR-008). |
| Reading the database or options from a template | Templates see only their context (FR-005). |
| `do_action()` and `apply_filters()` inside templates | Plugins change pages through response proposals (26), never inside templates. |

## Assumptions

- Which template a request uses, and the context it gets, is decided by the theme in theme runtime (25). Until then, the engine is used
  by the checks, by `whisper theme render`, and by tests; visitors still get the answer they get today.
- The context arrives as data in a documented, language-neutral shape (the same JSON that events use); the theme API of the SDK (24, 25)
  builds it for authors.
- HTML that the host cleans comes from the content pipeline (16) under the site's `[html]` rules; the engine does not clean HTML itself.
- The theme's templates are part of its signed package (20), so they are checked with its signature and never change while a server
  runs.
- A child theme (33) uses its parent's template language, so that it can override the parent's templates and partials.
- Liquid, or any other language, can be added later, each host-owned and meeting this feature's requirements; a theme that brings its own engine is
  not part of this feature.
- One theme is active per site (25); compiling every installed theme's templates when checking is enough for this feature.
- Theme strings are written in the site's language; translations of themes can come later.
