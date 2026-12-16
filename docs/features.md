# WhisperCMS Feature Roadmap

This document lists WhisperCMS features in the order they should be implemented. Each feature is
sized to be one Spec Kit specification: start it with `/speckit-specify`, using the title and
description below as the input, then continue through plan, tasks, and implement.

The order follows dependencies. Each feature builds only on features above it, so every spec can
be implemented, tested, and merged on its own. Features that are independent of each other within
a phase may be reordered.

Sources: `.specify/memory/constitution.md` (binding) and `docs/arc42/` (rationale). Principle
references such as *(I, IV)* point to the constitution.

## Tracking progress

Each feature carries one status line, which is the only record of its progress:

| Status | Meaning |
| ------ | ------- |
| `**Status:** Planned` | Not started. |
| `**Status:** In progress — specs/0NN-short-name/` | Its branch and spec folder exist; the SDD cycle is under way. |
| `**Status:** Implemented — specs/0NN-short-name/` | Merged with every applicable merge gate passing. |

The next feature to build is the first one that is not Implemented. Each feature's branch and spec
folder use its number from this file (feature 14 → `014-short-name`), so the two always match.
The status is updated in the feature's own pull request, so it merges together with the feature.
Within a feature, `specs/0NN-short-name/progress.md` records each finished SDD step and the user's
approvals of the spec and plan. Run `/next-feature` to start the next feature, or to resume one
in progress at the step where it stopped.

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

**Status:** Planned

Create the Cargo workspace with the `domain`, `application`, and `testkit` crates and a server
binary (composition root) with a command-line entry point that later features extend. Pin the
toolchain and add the CI gates the constitution requires from the start, configured as
`docs/engineering-standards.md` describes:

- a `cargo metadata` test that fails on any disallowed dependency edge
- the `dyn` and `unsafe` allowlist checks against `allowlist.toml`, with Miri for any
  allowlisted `unsafe` crate
- dependency policy covering advisories, licences, bans, and duplicates, and the ban on I/O
  crates in `domain` and `application`
- the workspace lint table, with panicking constructs allowed only in `#[test]` functions
- a coverage gate: 100 % of lines, regions, and functions, merged across platforms, with no
  exclusions; a check that fails on `#[cfg(test)]` modules in `src/`; scheduled mutation testing
- a platform matrix that builds and tests every crate on macOS, Windows, and Linux, and builds
  the crates used by admin clients for Android, iOS, and iPadOS (their tests start running on
  those platforms in 33)
- formatting and dependency audit checks
- GitHub Actions workflows that run every gate as a required check on `main`

Every later feature lands inside these guardrails. Merge gates that verify something not yet built
(benchmarks, the index-rebuild test, request-path invariants, the model-disabled suite) are switched
on by the feature that creates it. *(I, II, III, XIV, XV, XVI, XVII, XVIII)*

### 02. Observability, typed errors, and benchmark harness

**Status:** Planned

Establish tracing (spans, structured logs, metrics), the typed error conventions, graceful
shutdown, and a benchmark suite that CI runs to catch performance regressions. Later features add
their own spans and benchmarks to this baseline. *(VIII, XIII)*

### 03. Site configuration and local instance settings

**Status:** Planned

Define and load the two configuration layers:

- **Local instance settings:** which repository and site directory this instance uses.
- **Versioned site configuration:** human-readable, stored in Git.

Both are schema-validated and loaded once at startup with deterministic overrides. Invalid
configuration stops startup with an actionable error. *(X, XI)*

### 04. Identities, roles, and policy engine

**Status:** Planned

Model system, admin, and extension identities, and implement the declarative policy engine. It
authorizes every privileged action, decides which signers may change which paths of the repository,
and evaluates approval policies for change proposals (apply automatically, require human approval,
or reject). Ship default admin roles equivalent to WordPress's Administrator, Editor, Author, and
Contributor, expressed as policies. Every action is attributed to an identity. *(V, IX, X)*

### 05. Secrets store

**Status:** Planned

Provide encrypted, per-environment secret storage for credentials such as Git remote
credentials, signing keys, and model credentials. It is reachable only by trusted components and
never exposed to extensions. *(IX)*

### 06. Git repository adapter

**Status:** Planned

Implement `adapter-git` behind application ports:

- open, clone, and pull a site repository
- verify repository integrity at startup
- create signed, attributed commits
- read the branches that represent environments, as mapped in site configuration

This is the system of record for everything that follows. *(I, X)*

---

## Phase 1 — Content Engine

### 07. Posts and pages

**Status:** Planned

Define the core content entities: posts (dated, listed in archives) and pages (hierarchical,
standalone). Each is a Markdown file with schema-checked front matter covering title, slug,
status (draft or published), author, dates, excerpt, featured image reference, sticky flag, and
parent page. Invalid content is rejected with a precise error. *(X)*

### 08. Content index and content ingestion

**Status:** Planned

Scan the repository, split front matter from body, and populate the derived content index through
`adapter-index`, behind the `IndexStore` port. Ingestion is incremental, and a `rebuild-index`
command of the server binary recreates the index from Git. CI verifies that a full rebuild matches
the incrementally maintained index. The plan chooses the index engine (for example, a full-text
search engine) and records why; a schema change may be applied by rebuilding. *(IV)*

### 09. Publishing states and scheduling

**Status:** Planned

Support draft, published, scheduled (a future publish date, evaluated against the current time in a
deterministic, testable way), and private (unlisted) states, plus sticky posts. Every later
listing, archive, feed, sitemap, and search result respects these states. Delivery stays
deterministic for a given commit and clock value. *(I, XI)*

### 10. Taxonomies

**Status:** Planned

Support WordPress-style classification: hierarchical categories, flat tags, and custom
taxonomies declared in site configuration. Term definitions (names, descriptions, parent terms) and
their assignment to content are versioned in the repository and indexed for archive and filter
queries. *(IV, X)*

### 11. Custom content types and fields

**Status:** Planned

Let site configuration declare additional content types and typed custom fields with validation
rules. This covers WordPress custom post types and custom meta fields. Ingestion, indexing, and
validation treat custom types exactly like posts and pages.

### 12. Permalinks, routing rules, and redirects

**Status:** Planned

Resolve public URLs to content through a configurable permalink structure (for example
`/{year}/{slug}/` or `/{category}/{slug}/`). Page hierarchy is reflected in paths. Redirects are
declared, and when a slug changes, a redirect from the old URL is created automatically.
Resolution is deterministic and needs no repository scan per request.

### 13. Content rendering pipeline

**Status:** Planned

Convert Markdown (CommonMark/GFM) and permitted raw HTML into safe HTML. This step sanitizes
output, resolves internal links and asset references, and generates heading anchors. Other source
formats can be added later as extensions. *(III, VIII)*

---

## Phase 2 — Delivery, Themes, and Plugins

### 14. Server runtime

**Status:** Planned

Build `adapter-http`, which contains the ingress controller and the web server, and run the
deterministic startup sequence: verify the repository, load configuration, ingest content, then
bind ports. The server runs on macOS, Windows, and Linux. Ingress validates method, headers,
CORS, and rate limits. The server also provides a health endpoint, static asset serving, and a
clear "no theme installed" response. *(VI, XI, XIII, XVIII)*

### 15. Extension packages, manifests, and sandbox host

**Status:** Planned

Define the extension package: a manifest, a WebAssembly module, and, for themes, templates and
assets. Implement the extension host as a runtime adapter behind application ports:

- publisher signature verification on install and on every load
- manifest validation and semver compatibility checks
- capability grants
- isolated, bounded WebAssembly instances
- execution budgets
- startup-only loading
- quarantine of failing extensions
- denial and logging of calls outside granted capabilities

*(I, II, IX)*

### 16. Event bus and request phases

**Status:** Planned

Implement typed request, content, response, and system events. Request handling runs four
deterministic phases: observe, propose, apply, finalize. Subscriptions come from manifests and
are registered at startup. Phase rules prevent re-entrant dispatch, and every handler runs under
a budget. This replaces WordPress actions and filters. *(IX, XI)*

### 17. Theme runtime

**Status:** Planned

Let a theme own routing and presentation:

- route handlers for HTTP methods
- precompiled templates rendered by the host with a context the theme supplies
- template partials and layouts
- static assets and response headers and status

Exactly one active theme serves the site, selected in site configuration. *(IX)*

### 18. Plugins and response proposals

**Status:** Planned

Let plugins subscribe to events and return typed response proposals, such as status suggestions,
header additions, and transform descriptors (for example, "insert this snippet before `</head>`").
The theme accepts or discards them and applies the accepted ones through host services. Development
mode adds trace headers and a dry-run mode for tuning plugins. This is the safe equivalent of
WordPress filter and action hooks. *(IX)*

### 19. Plugin endpoints

**Status:** Planned

Let plugins declare endpoint routes of their own in their manifest, such as webhooks, payment
callbacks, and media URLs, outside the active theme's page routes. Endpoints are registered at
startup, validated by ingress, dispatched through the event bus to the plugin's sandbox, and
answer within a budget. Anything they want to persist becomes a change proposal. *(V, IX)*

### 20. Outbound network capability

**Status:** Planned

Provide a capability-gated network service that extensions can be granted for calling external
services (media services, email providers, spam checks, embed providers). Calls are restricted to
the hosts in the grant, time-bounded, circuit-broken, and traced. They run outside the request path
by default; request-path use needs an explicit grant and a strict time budget. The service never
reaches a model. *(VI, IX, XIII)*

### 21. Extension configuration

**Status:** Planned

Let each extension declare a configuration schema in its manifest. Values live in versioned site
configuration and are validated at startup. Extensions read only their own configuration through
a granted capability. This is the equivalent of the WordPress Settings API and plugin options.

### 22. Extension SDK

**Status:** Planned

Publish the guest SDK that extension authors use, starting with Rust. It provides the typed events
and commands, manifest generation, ergonomic handler registration, a local test harness, and starter
templates for a plugin and a theme, with support for translatable strings. This is the WordPress
plugin and theme developer experience, without global hooks.

### 23. Site search

**Status:** Planned

Provide full-text search over published content, using the index. A search route and query API
are available to themes. Ranking is basic: advanced recommendation is out of core scope and is
available to extensions through the index.

### 24. Default theme and template hierarchy

**Status:** Planned

Ship a first-party default theme. It implements the WordPress-equivalent template hierarchy:

- front page (latest posts or a static page)
- single post and page
- category, tag, custom taxonomy, author, and date archives
- pagination
- search results and the 404 page

The theme meets WCAG 2.2 AA and is the reference implementation for theme authors.

### 25. Child themes

**Status:** Planned

Allow a theme to declare a parent and override only selected templates, partials, assets, and
configuration defaults. Everything else is inherited. Inheritance is resolved at startup.

### 26. Navigation menus

**Status:** Planned

Define named menus in site configuration, with links to content, taxonomy archives, custom URLs,
and nested items. Themes declare menu locations and render the assigned menus.

### 27. Theme regions and widgets

**Status:** Planned

Let themes declare regions, the equivalent of WordPress sidebars and widget areas. Site
configuration places widgets into them. Plugins provide widget content as response proposals, and
the theme decides what is rendered. Core widgets cover recent posts, category list, tag cloud,
search box, archives, and custom HTML.

### 28. Content components

**Status:** Planned

Support typed, declarative components inside content: the equivalent of WordPress shortcodes,
blocks, and reusable patterns. Components are validated against the schemas of the extensions
that provide them and are rendered by the host from descriptors. Content stays portable
Markdown. *(VIII, X)*

### 29. Media references and media providers

**Status:** Planned

Let content reference media through typed media references (featured images, galleries,
attachments), with alt text required for images. Storing, delivering, and transforming media is
done by media-provider plugins, which can use local files or an external media service. The core
defines the media-provider extension point and validates references; image variants and other
digital asset management stay with extensions. *(IX)*

### 30. Syndication and discovery

**Status:** Planned

Provide RSS and Atom feeds (site-wide, per taxonomy, and per author), an XML sitemap, robots.txt,
a site icon, and canonical metadata hooks for themes. These match what WordPress core provides.

### 31. Live site updates

**Status:** Planned

Keep a running server in step with its repository. Each pulled commit is verified first: it must
be validly signed by a signer that policy authorizes for the paths it changes, or it is refused and
reported while the last verified commit keeps serving. A commit that changes only content is
re-ingested into the running instance. A commit that changes configuration, extensions, or policies
starts a new instance on that commit, and traffic and ownership of the site's authoritative stores
switch to it once it is ready (blue-green).
*(X, XI)*

---

## Phase 3 — Administration

### 32. CLI administration

**Status:** Planned

Provide the `whisper` CLI with these commands:

- `init`, `validate`, `serve`, `rebuild-index`
- integrity check
- extension validate and install
- policy validate
- configuration upgrade and migration

The CLI is the scriptable admin surface, the equivalent of WP-CLI.

### 33. Mobile build and test pipeline

**Status:** Planned

Run the test suites of every crate used by admin clients on Android, iOS, and iPadOS in CI, on
devices, emulators, or simulators, and merge any coverage of platform-specific code into the
workspace coverage gate. Until this feature, those crates only build for the mobile targets (01).
Confirm that coverage can be collected for mobile platform-specific code, or record how the gap is
closed (R-24). *(XVII, XVIII)*

### 34. Admin client shell

**Status:** Planned

Build the native admin client for macOS, Windows, Linux, Android, iOS, and iPadOS, meeting WCAG 2.2
AA. A trusted Rust backend (the same `domain` and `application` crates on every platform) holds all
filesystem and Git access, and the UI reaches it only through a single bridge. The first-run flow
opens or clones a site repository, and the app shows a dashboard of the site's state. It works fully
offline on every platform. The extension sandbox used for previews runs without a JIT on iOS and
iPadOS, and its use is checked against the app stores' rules on downloaded code (R-23).
*(XII, XVIII)*

### 35. Content editor

**Status:** Planned

Create, edit, and trash posts, pages, and custom types in the admin client. Front matter forms are
generated from content type schemas, alongside Markdown editing with live preview, taxonomy and
featured image pickers, local autosave, and search, filter, and bulk actions in content lists.

### 36. Revisions and history

**Status:** Planned

Show the revision history of any content item or setting from Git. Compare any two revisions and
restore an earlier one as a new commit. This is the equivalent of WordPress revisions, with full
diff and audit.

### 37. Preview, staging, and publishing

**Status:** Planned

Preview changes locally on a preview branch. Promote changes from preview to staging to main, and
synchronize with the remote (pull, merge, commit, push). Conflicts are detected, explained in
plain language, and resolved with guidance. Nothing publishes without an explicit commit.
*(X, XII)*

### 38. Media management

**Status:** Planned

Upload and import media through the site's media provider from the admin client, including from
mobile devices' photo libraries. The app provides a browsable media library, alt text and caption
metadata, and reports of unused media.

### 39. Extension management

**Status:** Planned

Install extensions from Git sources, then enable, disable, upgrade, and remove them. Before any
change is committed, the app shows the capabilities the extension requests and the configuration
changes for review. This is the equivalent of the WordPress Plugins and Themes screens.
*(IX, XII)*

### 40. Theme switching and customizer

**Status:** Planned

Switch the active theme and edit theme configuration (colors, logo, header, menus, widget
placement) with a live local preview, then commit. This is the equivalent of the WordPress
Customizer.

### 41. Declarative admin UI for extensions

**Status:** Planned

Let extensions contribute settings pages, list views, and forms to the admin client through
declarative UI descriptors rendered by the host. Extensions never run arbitrary code in the
admin. This is the safe equivalent of WordPress plugin admin pages and meta boxes.

### 42. Site settings

**Status:** Planned

Edit site-wide settings in the admin client: title, tagline, front page choice, posts per page,
permalink structure, media settings, timezone, and date formats. Every
change is validated and committed.

### 43. Admin client localization

**Status:** Planned

Make the admin client translatable, with right-to-left layouts and a site language setting, and
let extension admin UI use translatable strings from the SDK. Multilingual content stays out of
core scope. *(XII)*

### 44. Admin user and role management

**Status:** Planned

Manage admin identities and role assignments from the admin client, and view commit attribution per
user. This is the equivalent of WordPress Users for administrative roles. Visitor accounts are
out of core scope. *(IX)*

---

## Phase 4 — Operational Data and Visitor Interaction

### 45. Operational store

**Status:** Planned

Introduce the authoritative operational store, held by the site's primary server instance and owned
by `adapter-ops`, for change proposals, their decisions, the audit log, visitor personal data, and
operational settings. It is reached only through ports and comes with backups, tested restores,
forward-only migrations, and crash-safe durability. The plan chooses an embedded engine and records
why. *(IV)*

### 46. Change proposals, policy decisions, and review

**Status:** Planned

Build the core change-proposal workflow. Extensions submit change proposals; the core validates
each one against schema and policy and records its author and reasoning. The policy engine then
decides: apply automatically, require human approval, or reject. A proposal that no policy covers
waits for a human. Proposals waiting for a human are pushed, without visitor personal data, to the
review branch, where administrators approve or reject them in the admin client. Approved changes
become attributed Git commits, and every decision, automatic or human, is recorded in the audit
log with the policy or person that made it. *(V, X, XII)*

### 47. Extension data storage

**Status:** Planned

Give each extension a host-provided data store for data that is not content, such as counters,
subscriber lists, and form entries. It is an authoritative store under Principle IV, owned by one
adapter crate, backed up, and isolated per extension. Extensions read their own data through a
granted capability and change it only through change proposals, which approval policies usually
apply automatically. *(IV, V, IX)*

### 48. Visitor submissions

**Status:** Planned

Let theme POST handlers turn validated visitor input (for example comments and form entries) into
change proposals. Visitor personal data is kept in the operational store and referenced by a
pseudonymous identifier, never committed to Git. Rate limiting applies, and plugins can contribute
spam verdicts that approval policies use. This is the primitive that comments, contact forms, and
similar extensions build on. *(V, IX, X)*

### 49. Comments

**Status:** Planned

Provide threaded comments on posts, building on visitor submissions. The feature includes moderation
(approve, spam, trash), discussion settings (site-wide defaults and per-post open and closed), and
display through the theme. An approved comment's text is committed with a pseudonymous submitter
identifier and served from the index like other content; the commenter's display details are joined
from the operational store when rendering.

### 50. Privacy tools

**Status:** Planned

Export and erase a visitor's personal data on request, with an audit trail. Because personal data
lives only in the operational store, erasure never rewrites Git history. This is the equivalent of
WordPress's privacy export and erase tools. *(X)*

---

## Phase 5 — Automation and Agents

### 51. Scheduled system events

**Status:** Planned

Emit time-based system events that extensions can subscribe to outside the request path. Use
cases include digests, cleanup, and reindexing. Events run under budgets and are traced. This
covers what WP-Cron does, without being triggered by visitor requests. *(VI, XI)*

### 52. Agent runtime and model gateway

**Status:** Planned

Host agentic extensions: agents are declared in manifests and scheduled as tasks outside the
request path, with execution and model-usage budgets and full traces. All model access goes
through `adapter-models` behind the gateway, with per-agent capability grants and credentials
the extensions never see. An acceptance suite runs with all model access disabled. *(V, VI)*

### 53. Agent work review

**Status:** Planned

Route agent output into the change-proposal workflow, where approval policies decide it like any
other change proposal. Proposals that need a human appear in the admin client with the agent's
trace: trigger, model interactions, reasoning, and diff. *(V)*

---

## Phase 6 — Ecosystem and Operations

### 54. WordPress import

**Status:** Planned

Import a WordPress export (WXR) into Markdown content in Git. The import covers posts, pages,
custom post types, taxonomies, authors, media references, menus, comments, and redirects from old
permalinks. It is the migration path for existing WordPress sites.

### 55. Export and static snapshot

**Status:** Planned

Export site content in portable formats (WXR and plain files), and produce a static HTML snapshot
of the site for archival or static hosting.

### 56. Headless read API

**Status:** Planned

Serve published content as read-only JSON, with filtering,
pagination, and taxonomy queries. This is the equivalent of the read side of the WordPress REST
API. It has no write endpoints. *(XII)*

### 57. Embeds

**Status:** Planned

Resolve external embeds (oEmbed providers such as video and social posts) through an extension
outside the request path, and store the results as committed artefacts. Pages never fetch
remote embed data while serving a request. *(VI)*

### 58. Site health and diagnostics

**Status:** Planned

Show health checks for configuration, repository integrity, index freshness, operational-store
backup status, quarantined extensions, refused commits, pending configuration swaps, and budget
overruns. Results are available in the admin client
and through the CLI. This is the equivalent of WordPress Site Health.

### 59. Updates

**Status:** Planned

Detect and apply updates to extensions (and notify about core releases) from the admin client. An
update's publisher signature is verified, it shows its capability and configuration changes, it is
applied only after confirmation and a commit, and it can be rolled back through Git.

### 60. Extension marketplace

**Status:** Planned

Let administrators discover extensions through one or more optional registries. Search, extension
details, and capability summaries appear before installation.

### 61. Multiple sites per server

**Status:** Planned

Serve several independent sites from one server process, each with its own repository, content
index, operational store, extensions, and policies. Sites are strictly isolated from each other.
Cross-site orchestration is out of scope.

---

## WordPress parity matrix

| WordPress capability | WhisperCMS |
| -------------------- | ---------- |
| Posts, pages, sticky posts, excerpts, featured images | 07, 09 |
| Categories, tags, custom taxonomies | 10 |
| Custom post types, custom fields | 11 |
| Permalinks, slug redirects | 12 |
| Themes, template hierarchy | 17, 24 |
| Child themes | 25 |
| Customizer, theme options | 21, 40 |
| Menus | 26 |
| Widgets, sidebars | 27 |
| Shortcodes, blocks, patterns | 28 |
| Plugins, actions, and filters | 15, 16, 18 |
| Plugin REST routes, webhooks | 19 |
| HTTP API for plugins (`wp_remote_*`) | 20 |
| Plugin data (options, custom tables) | 21, 47 |
| Plugin and theme integrity | 15, 59 (signed packages) |
| Settings API, plugin options | 21, 41 |
| Plugin admin pages | 41 |
| Media library | 29, 38 (storage and delivery by media-provider plugins) |
| Search | 23 |
| RSS/Atom feeds, sitemaps, robots.txt | 30 |
| Drafts, scheduled posts, private posts | 09 |
| Pending review, editorial workflow | Git branches and promotion (37), with roles from 04 |
| Password-protected posts | **Not provided in core.** Extension, using 19 (visitor identity is out of core scope) |
| Revisions | 36 |
| Preview | 37 |
| Users and roles (admin) | 04, 44 |
| General, reading, discussion, and permalink settings | 42, 49 |
| Admin languages, right-to-left layouts | 43 |
| Accessibility | 24, 34 (WCAG 2.2 AA) |
| Comments and moderation | 48, 49 |
| Privacy export and erase | 50 |
| WP-Cron | 51 |
| WP-CLI | 32 |
| Import and export | 54, 55 |
| REST API (read) | 56 |
| oEmbed | 57 |
| Site Health | 58 |
| Plugin and theme updates | 59 |
| Automatic background updates | **Not provided.** Every update is reviewed and confirmed (XII) |
| Plugin and theme directory | 60 |
| Multisite (isolated sites) | 61 |
| AI features (via plugins) | 52, 53 |
| SEO plugins | Extension, using 18, 21, 30 |
| Contact forms | Extension, using 48, 19, 47 |
| Email (`wp_mail`) | Extension, using 20, 51 |
| E-commerce, membership | Extension, using 48 (out of core scope) |
| Multilingual plugins | Extension, using 11, 21 (core is locale-neutral) |
| Image resizing, thumbnails | Extension (media provider), using 29 |
| Analytics | External integration (out of core scope) |
| Page builders, visual block editor | Extension admin UI, using 28, 41 (live editors are out of core scope) |
| REST API writes, XML-RPC, application passwords | **Not provided.** Administration is local-first through Git (XII) |
| Visitor registration and login | **Not provided in core.** An extension can integrate an identity provider |
| Installing plugins at runtime, uploading PHP | **Not provided.** Extensions load only at startup, from Git (IX, XI) |
| Pingbacks and trackbacks | **Not provided in core.** Possible as an extension, using 48 |
| Network admin (cross-site management) | **Not provided.** Out of core scope |

## Open decisions to resolve during specification

This point is still open. Resolve it with `/speckit-clarify` in the first spec that touches it.

- **Whether agent tasks may also run in admin clients (52).** On servers they run only on the
  site's primary instance.

Earlier open points are decided and recorded in the constitution and in arc42 section 09: the site's
primary server instance holds its operational store, other instances forward to it, and it exchanges
change proposals with admin clients through a review branch (45, 46); visitor personal data stays
out of Git (48–50); media is handled by media-provider extensions (29, 38); content changes are
applied live while configuration changes use a blue-green swap (31); and servers verify commit
signers before serving (31).