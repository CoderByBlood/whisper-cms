# WhisperCMS Feature Roadmap

This document lists WhisperCMS features in the order they should be implemented. Each feature is
sized to be one Spec Kit specification: start it with `/speckit-specify`, using the title and
description below as the input, then continue through plan, tasks, and implement.

The order follows dependencies. Each feature builds only on features above it, so every spec can
be implemented, tested, and merged on its own. Features that are independent of each other within
a phase may be reordered.

Sources: `.specify/memory/constitution.md` (binding) and `docs/arc42/` (rationale). Principle
references such as *(I, IV)* point to the constitution.

## How WordPress parity is reached

WhisperCMS reaches feature parity with WordPress in two ways:

1. **Core features:** what WordPress core does, the WhisperCMS core does too. Examples are posts,
   pages, taxonomies, menus, themes, plugins, revisions, feeds, and search.
2. **Extension capabilities:** what WordPress sites usually get from plugins (SEO, forms,
   commerce, multilingual, page builders), WhisperCMS supports through the extension model.
   The core provides the typed primitives, and the feature itself ships as a sandboxed extension.
   The constitution keeps these out of core scope.

Some WordPress behaviors are deliberately **not** replicated because they conflict with the
constitution. Examples are a remote admin API, runtime code loading, and visitor accounts in core.
The parity matrix at the end lists each one and what replaces it.

---

## Phase 0 — Foundations

### 01. Workspace skeleton and architecture guardrails

Create the Cargo workspace with the `domain` and `application` crates and a server binary
(composition root). Add the CI gates the constitution requires from the start:

- a `cargo metadata` test that fails on any disallowed dependency edge
- the `dyn` and `unsafe` allowlist checks, with Miri for any allowlisted `unsafe` crate
- `cargo-deny` configuration covering advisories, licences, bans, duplicates, and the ban on
  I/O crates in `domain`
- a workspace lint table: forbid `unsafe_code`; deny Clippy `all` and `pedantic`, `unwrap_used`,
  `expect_used`, `panic`, `unreachable`, `indexing_slicing`, and `missing_docs`
- a coverage gate: 100 % of lines, regions, and functions, merged across platforms, with no
  exclusions; a check that fails on `#[cfg(test)]` modules in `src/`; scheduled mutation testing
- a platform build and test matrix: macOS, Windows, and Linux for server crates, plus Android,
  iOS, and iPadOS (devices, emulators, or simulators) for crates used by admin clients
- `fmt` and `cargo-audit`

Every later feature lands inside these guardrails. *(I, II, III, XIV, XV, XVI, XVII, XVIII)*

### 02. Observability, typed errors, and benchmark harness

Establish tracing (spans, structured logs, metrics), the typed error conventions, graceful
shutdown, and a benchmark suite that CI runs to catch performance regressions. Later features add
their own spans and benchmarks to this baseline. *(VIII, XIII)*

### 03. Site configuration and local instance settings

Define and load the two configuration layers:

- **Local instance settings:** which repository and site directory this instance uses.
- **Versioned site configuration:** human-readable, stored in Git.

Both are schema-validated and loaded once at startup with deterministic overrides. Invalid
configuration stops startup with an actionable error. *(X, XI)*

### 04. Identities, roles, and policy engine

Model system, admin, and extension identities, and implement the declarative policy engine that
authorizes every privileged action. Ship default admin roles equivalent to WordPress's
Administrator, Editor, Author, and Contributor, expressed as policies. Every action is attributed
to an identity. *(IX)*

### 05. Secrets store

Provide encrypted, per-environment secret storage for credentials such as Git remote
credentials, signing keys, and model credentials. It is reachable only by trusted components and
never exposed to extensions. *(IX)*

### 06. Git repository adapter

Implement `adapter-git` behind application ports:

- open, clone, and pull a site repository
- verify repository integrity at startup
- create signed, attributed commits
- read branches that represent environments (`main`, `staging`, `preview`)

This is the system of record for everything that follows. *(I, X)*

---

## Phase 1 — Content Engine

### 07. Posts and pages

Define the core content entities: posts (dated, listed in archives) and pages (hierarchical,
standalone). Each is a Markdown file with schema-checked front matter covering title, slug,
status (draft or published), author, dates, excerpt, featured image reference, sticky flag, and
parent page. Invalid content is rejected with a precise error. *(X)*

### 08. Content index and content ingestion

Scan the repository, split front matter from body, and populate the derived content index through
`adapter-index`, behind the `IndexStore` port. Ingestion is incremental, and a `rebuild-index`
command recreates the index from Git. CI verifies that a full rebuild matches the incrementally
maintained index. The plan chooses the index engine (for example, a full-text search engine) and
records why; a schema change may be applied by rebuilding. *(IV)*

### 09. Taxonomies

Support WordPress-style classification: hierarchical categories, flat tags, and custom
taxonomies declared in site configuration. Terms are stored in content front matter and indexed
for archive and filter queries. *(IV, X)*

### 10. Custom content types and fields

Let site configuration declare additional content types and typed custom fields with validation
rules. This covers WordPress custom post types and custom meta fields. Ingestion, indexing, and
validation treat custom types exactly like posts and pages.

### 11. Permalinks, routing rules, and redirects

Resolve public URLs to content through a configurable permalink structure (for example
`/{year}/{slug}/` or `/{category}/{slug}/`). Page hierarchy is reflected in paths. Redirects are
declared, and when a slug changes, a redirect from the old URL is created automatically.
Resolution is deterministic and uses only the index.

### 12. Content rendering pipeline

Convert Markdown (CommonMark/GFM) and permitted raw HTML into safe HTML. This step sanitizes
output, resolves internal links and asset references, and generates heading anchors. Other source
formats can be added later as extensions. *(III, VIII)*

---

## Phase 2 — Delivery, Themes, and Plugins

### 13. Server runtime

Build `adapter-http`, which contains the ingress controller and the web server, and run the
deterministic startup sequence: verify the repository, load configuration, ingest content, then
bind ports. The server runs on macOS, Windows, and Linux. Ingress validates method, headers,
CORS, and rate limits. The server also provides a health endpoint, static asset serving, and a
clear "no theme installed" response. *(VI, XI, XIII, XVIII)*

### 14. Extension packages, manifests, and sandbox host

Define the extension package: a manifest, a WebAssembly module, and, for themes, templates and
assets. Implement the extension host:

- manifest validation and semver compatibility checks
- capability grants
- isolated, bounded WebAssembly instances
- execution budgets
- startup-only loading
- quarantine of failing extensions
- denial and logging of calls outside granted capabilities

*(II, IX)*

### 15. Extension SDK

Publish the Rust guest SDK that extension authors use. It provides typed events and commands,
manifest generation, macros for handlers, a local test harness, and starter templates for a
plugin and a theme. This is the WordPress plugin and theme developer experience, without global
hooks.

### 16. Event bus and request phases

Implement typed request, content, response, and system events. Request handling runs four
deterministic phases: observe, propose, apply, finalize. Subscriptions come from manifests and
are registered at startup. Phase rules prevent re-entrant dispatch, and every handler runs under
a budget. This replaces WordPress actions and filters. *(IX, XI)*

### 17. Theme runtime

Let a theme own routing and presentation:

- route handlers for HTTP methods
- precompiled templates rendered by the host with a context the theme supplies
- template partials and layouts
- static assets and response headers and status

Exactly one active theme serves the site, selected in site configuration. *(IX)*

### 18. Default theme and template hierarchy

Ship a first-party default theme. It implements the WordPress-equivalent template hierarchy:

- front page (latest posts or a static page)
- single post and page
- category, tag, custom taxonomy, author, and date archives
- pagination
- search results and the 404 page

The theme is the reference implementation for theme authors.

### 19. Plugins and proposals

Let plugins subscribe to events and return typed proposals: status suggestions, header
additions, and transform descriptors (for example, "insert this snippet before `</head>`"). The
theme filters and applies the proposals through host services. Development mode adds trace
headers and a dry-run mode for tuning plugins. This is the safe equivalent of WordPress filter
and action hooks. *(IX)*

### 20. Extension configuration

Let each extension declare a configuration schema in its manifest. Values live in versioned site
configuration and are validated at startup. Extensions read only their own configuration through
a granted capability. This is the equivalent of the WordPress Settings API and plugin options.

### 21. Child themes

Allow a theme to declare a parent and override only selected templates, partials, assets, and
configuration defaults. Everything else is inherited. Inheritance is resolved at startup.

### 22. Navigation menus

Define named menus in site configuration, with links to content, taxonomy archives, custom URLs,
and nested items. Themes declare menu locations and render the assigned menus.

### 23. Theme regions and widgets

Let themes declare regions, the equivalent of WordPress sidebars and widget areas. Site
configuration places widgets into them. Plugins provide widget content as proposals, and the
theme decides what is rendered. Core widgets cover recent posts, category list, tag cloud, search
box, archives, and custom HTML.

### 24. Content components

Support typed, declarative components inside content: the equivalent of WordPress shortcodes,
blocks, and reusable patterns. Components are validated against the schemas of the extensions
that provide them and are rendered by the host from descriptors. Content stays portable
Markdown. *(VIII, X)*

### 25. Media library

Store media files in the site repository and reference them from content. Media is served with
correct caching headers and supports featured images and galleries. Image size variants are
produced by an extension outside the request path, because digital asset management is out of
core scope.

### 26. Site search

Provide full-text search over published content, using the index. A search route and query API
are available to themes. Ranking is basic: advanced recommendation is out of core scope and is
available to extensions through the index.

### 27. Syndication and discovery

Provide RSS and Atom feeds (site-wide, per taxonomy, and per author), an XML sitemap, robots.txt,
a site icon, and canonical metadata hooks for themes. These match what WordPress core provides.

### 28. Publishing states and scheduling

Support draft, published, scheduled (a future publish date evaluated through the `Clock` port),
and private (unlisted) states, plus sticky posts on the front page. Delivery stays deterministic
for a given commit and clock value. *(I, XI)*

---

## Phase 3 — Administration

### 29. CLI administration

Provide the `whisper` CLI with these commands:

- `init`, `validate`, `serve`, `rebuild-index`
- integrity check
- extension validate and install
- policy validate
- configuration upgrade and migration

The CLI is the scriptable admin surface, the equivalent of WP-CLI.

### 30. Admin client shell

Build the native admin client for macOS, Windows, Linux, Android, iOS, and iPadOS. A trusted Rust
backend (the same `domain` and `application` crates on every platform) holds all filesystem and
Git access, and the UI reaches it only through a single bridge. The first-run flow opens or
clones a site repository, and the app shows a dashboard of the site's state. It works fully
offline on every platform. The extension sandbox used for previews runs without a JIT on iOS
and iPadOS. *(XII, XVIII)*

### 31. Content editor

Create, edit, and trash posts, pages, and custom types in the admin client. Front matter forms are
generated from content type schemas, alongside Markdown editing with live preview, taxonomy and
featured image pickers, local autosave, and search, filter, and bulk actions in content lists.

### 32. Revisions and history

Show the revision history of any content item or setting from Git. Compare any two revisions and
restore an earlier one as a new commit. This is the equivalent of WordPress revisions, with full
diff and audit.

### 33. Preview, staging, and publishing

Preview changes locally on a preview branch. Promote changes from preview to staging to main, and
synchronize with the remote (pull, merge, commit, push). Conflicts are detected, explained in
plain language, and resolved with guidance. Nothing publishes without an explicit commit.
*(X, XII)*

### 34. Media management

Upload and import media into the repository from the admin client, including from mobile
devices' photo libraries. The app provides a browsable media
library, alt text and caption metadata, and reports of unused media.

### 35. Extension management

Install extensions from Git sources, then enable, disable, upgrade, and remove them. Before any
change is committed, the app shows the capabilities the extension requests and the configuration
changes for review. This is the equivalent of the WordPress Plugins and Themes screens.
*(IX, XII)*

### 36. Theme switching and customizer

Switch the active theme and edit theme configuration (colors, logo, header, menus, widget
placement) with a live local preview, then commit. This is the equivalent of the WordPress
Customizer.

### 37. Declarative admin UI for extensions

Let extensions contribute settings pages, list views, and forms to the admin client through
declarative UI descriptors rendered by the host. Extensions never run arbitrary code in the
admin. This is the safe equivalent of WordPress plugin admin pages and meta boxes.

### 38. Site settings

Edit site-wide settings in the admin client: title, tagline, front page choice, posts per page,
permalink structure, discussion settings, media settings, timezone, and date formats. Every
change is validated and committed.

### 39. Admin user and role management

Manage admin identities and role assignments from the admin client, and view commit attribution per
user. This is the equivalent of WordPress Users for administrative roles. Visitor accounts are
out of core scope. *(IX)*

---

## Phase 4 — Operational Data and Visitor Interaction

### 40. Operational store

Introduce the authoritative operational store, owned by `adapter-ops`, for proposals, approvals,
the audit log, and operational settings. It is reached only through ports and comes with
backups, tested restores, forward-only migrations, and crash-safe durability. The plan chooses an
embedded engine and records why. *(IV)*

### 41. Proposal queue, approval, and audit log

Build the core proposal workflow: submit, validate against schema and policy, record the author
and reasoning, then approve or reject. Human approval is required by default. Narrowly scoped
auto-approval policies are possible and are logged. Approved changes are applied as attributed
Git commits, and the queue can be reviewed in the admin client. *(V)*

### 42. Visitor submissions

Let theme POST handlers accept validated visitor input (for example comments and form entries)
as proposals in a moderation queue. Rate limiting and spam-check proposals from plugins apply.
This is the primitive that comments, contact forms, and similar extensions build on. *(V, IX)*

### 43. Comments

Provide threaded comments on posts, building on visitor submissions. The feature includes
moderation (approve, spam, trash), per-post open and closed settings, and display through the
theme. Approved comments are committed and served from the index, like other content.

### 44. Privacy tools

Export and erase the personal data contained in visitor submissions and comments on request, with
an audit trail. This is the equivalent of WordPress's privacy export and erase tools.

---

## Phase 5 — Automation and Agents

### 45. Scheduled system events

Emit time-based system events that extensions can subscribe to outside the request path. Use
cases include digests, cleanup, and reindexing. Events run under budgets and are traced. This
covers what WP-Cron does, without being triggered by visitor requests. *(VI, XI)*

### 46. Agent runtime and model gateway

Host agentic extensions: agents are declared in manifests and scheduled as tasks outside the
request path, with execution and model-usage budgets and full traces. All model access goes
through `adapter-models` behind the gateway, with per-agent capability grants and credentials
the extensions never see. An acceptance suite runs with all model access disabled. *(V, VI)*

### 47. Agent work review

Route agent output into the proposal queue. The admin client shows each proposal with the agent's
trace: trigger, model interactions, reasoning, and diff. Administrators approve or reject agent
work like any other proposal. *(V)*

---

## Phase 6 — Ecosystem and Operations

### 48. WordPress import

Import a WordPress export (WXR) into Markdown content in Git. The import covers posts, pages,
custom post types, taxonomies, authors, media references, menus, comments, and redirects from old
permalinks. It is the migration path for existing WordPress sites.

### 49. Export and static snapshot

Export site content in portable formats (WXR and plain files), and produce a static HTML snapshot
of the site for archival or static hosting.

### 50. Headless read API

Ship a first-party theme that serves published content as read-only JSON, with filtering,
pagination, and taxonomy queries. This is the equivalent of the read side of the WordPress REST
API. It has no write endpoints. *(XII)*

### 51. Embeds

Resolve external embeds (oEmbed providers such as video and social posts) through an extension
outside the request path, and store the results as committed artefacts. Pages never fetch
remote embed data while serving a request. *(VI)*

### 52. Site health and diagnostics

Show health checks for configuration, repository integrity, index freshness, operational-store
backup status, quarantined extensions, and budget overruns. Results are available in the admin client
and through the CLI. This is the equivalent of WordPress Site Health.

### 53. Updates

Detect and apply updates to extensions (and notify about core releases) from the admin client. An
update shows its capability and configuration changes, is applied only after confirmation and a
commit, and can be rolled back through Git.

### 54. Extension marketplace

Let administrators discover extensions through an optional marketplace that runs as a federated
Git registry. Search, extension details, and capability summaries appear before installation.

### 55. Multiple sites per server

Serve several independent sites from one server process, each with its own repository, content index,
operational store, extensions, and policies. Sites are strictly isolated from each other. Cross-site
orchestration is out of scope.

---

## WordPress parity matrix

| WordPress capability | WhisperCMS |
| -------------------- | ---------- |
| Posts, pages, sticky posts, excerpts, featured images | 07, 28 |
| Categories, tags, custom taxonomies | 09 |
| Custom post types, custom fields | 10 |
| Permalinks, slug redirects | 11 |
| Themes, template hierarchy | 17, 18 |
| Child themes | 21 |
| Customizer, theme options | 20, 36 |
| Menus | 22 |
| Widgets, sidebars | 23 |
| Shortcodes, blocks, patterns | 24 |
| Plugins, actions, and filters | 14, 16, 19 |
| Settings API, plugin options | 20, 37 |
| Plugin admin pages | 37 |
| Media library | 25, 34 |
| Search | 26 |
| RSS/Atom feeds, sitemaps, robots.txt | 27 |
| Drafts, scheduled posts, private posts | 28 |
| Revisions | 32 |
| Preview | 33 |
| Users and roles (admin) | 04, 39 |
| General, reading, discussion, and permalink settings | 38 |
| Comments and moderation | 42, 43 |
| Privacy export and erase | 44 |
| WP-Cron | 45 |
| WP-CLI | 29 |
| Import and export | 48, 49 |
| REST API (read) | 50 |
| oEmbed | 51 |
| Site Health | 52 |
| Plugin and theme updates | 53 |
| Plugin and theme directory | 54 |
| Multisite (isolated sites) | 55 |
| AI features (via plugins) | 46, 47 |
| SEO plugins | Extension, using 19, 20, 27 |
| Contact forms | Extension, using 42 |
| E-commerce, membership | Extension, using 42 (out of core scope) |
| Multilingual plugins | Extension, using 10, 20 (core is locale-neutral) |
| Image resizing, thumbnails | Extension, using 25 |
| Analytics | External integration (out of core scope) |
| Page builders, visual block editor | Extension admin UI, using 24, 37 (live editors are out of core scope) |
| REST API writes, XML-RPC, application passwords | **Not provided.** Administration is local-first through Git (XII) |
| Visitor registration and login | **Not provided in core.** An extension can integrate an identity provider |
| Installing plugins at runtime, uploading PHP | **Not provided.** Extensions load only at startup, from Git (IX, XI) |
| Pingbacks and trackbacks | **Not provided in core.** Possible as an extension, using 42 |
| Network admin (cross-site management) | **Not provided.** Out of core scope |

## Open decisions to resolve during specification

These open points from arc42 §07.8 (and technical debts TD-11 and TD-13), and from constitution
Principles IV and V, affect several
features above. Resolve them with `/speckit-clarify` in the first spec that touches them.

- **Where the operational store lives, and how servers and admin clients share proposals
  (40–43).** Visitor submissions arrive at the server, but approval happens in local-first admin
  clients, and there is no remote admin API.
- **Where agent tasks run (46).** In admin clients only, or also on servers,
  and how redundant runs are avoided across multiple instances.
- **How image derivatives and embeds are stored (25, 51).** As committed files, or as derived
  artefacts that can be rebuilt from Git.
