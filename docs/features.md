# WhisperCMS Feature Roadmap

This document lists WhisperCMS features in the order they should be implemented. Each feature is
sized to be one Spec Kit specification: start it with `/speckit-specify`, using the title and
description below as the input, then continue through plan, tasks, and implement.

The order follows dependencies. Each feature builds only on features above it, so every spec can
be implemented, tested, and merged on its own. Features that are independent of each other within
a phase may be reordered.

Sources: `.specify/memory/constitution.md` (binding) and `docs/arc42/` (rationale). Principle
references such as *(I, IV)* point to the constitution.

## Sizing and ordering rules

- **One capability per feature.** A feature delivers one user-visible capability or one
  architectural building block, usually in one to three user stories, so its spec, plan, and pull
  request can each be reviewed in one sitting. A feature that grows beyond that during
  `/speckit-plan` is split, and this file is updated in the same change.
- **Build what is needed, when it is needed.** A feature adds the ports, adapters, CLI commands, and
  merge gates its own behavior needs, not those of later features. Gates that verify something not
  yet built switch on in the feature that builds it.
- **Later features extend earlier ones.** A feature that adds an extension-facing capability also
  adds it to the extension SDK (24), and a feature with visible site output also renders it in the
  default theme (32) once those exist. The `whisper` command line (01) gains each command in the
  feature that needs it.
- **Vertical before broad.** Each phase ends with something that can be run and demonstrated:
  content ingested and rendered (Phase 1), a site served with themes and plugins (Phase 2), a site
  edited and published from the admin client (Phase 3), and visitors taking part (Phase 4).

## Tracking progress

Each feature carries one status line, which is the only record of its progress:

| Status | Meaning |
| ------ | ------- |
| `**Status:** Planned` | Not started. |
| `**Status:** In progress — specs/0NN-short-name/` | Its branch and spec folder exist; the SDD cycle is under way. |
| `**Status:** Implemented — specs/0NN-short-name/` | Every task is done and the fast local checks pass. It reaches `main` only with every required CI check passing. |

The next feature to build is the first one in this file that is not Implemented. Features are built
in the order they are listed. A feature added later takes the next free number and is placed where
it belongs, so a number can be out of sequence: feature 81 comes after 26. A number that was given
up is not used again: 59 was a review branch for proposals of servers (AD-178). Each feature's
branch and spec folder use its number from this file (feature 14 → `014-short-name`), so the two
always match. The status is updated in the feature's own pull request, so it merges together with
the feature. It is set to Implemented before the pull request is pushed, once every task is done and
the fast local checks pass (*Local check* in `docs/contributing/engineering-standards.md`); the
required CI checks, which run every merge gate on every platform, must then pass before the pull
request merges, so the status reaches `main` only with CI's confirmation. A failing check is fixed
on the same branch. Within a feature, `specs/0NN-short-name/progress.md` records each finished SDD
step and the user's approvals of the spec and plan. Run `/next-feature` to start the next feature,
or to resume one in progress at the step where it stopped.

## How WordPress parity is reached

WhisperCMS reaches feature parity with WordPress in two ways:

1. **Core features:** what WordPress core does, the WhisperCMS core does too. Examples are posts,
   pages, taxonomies, menus, themes, plugins, revisions, feeds, and search.
2. **Extension capabilities:** what WordPress sites usually get from plugins (SEO, forms, comments,
   commerce, multilingual, page builders), WhisperCMS supports through the extension model. The core
   provides the typed primitives, and the feature itself ships as a sandboxed extension. For
   comments, which WordPress has in its core, WhisperCMS provides such an extension itself. The
   constitution keeps these out of core scope.

Some WordPress behaviors are deliberately **not** replicated because they conflict with the
constitution. Examples are a remote admin API, runtime code loading, and visitor accounts in core.
The parity matrix at the end lists each one and what replaces it.

---

## Phase 0 — Foundations

### 01. Workspace skeleton and local guardrails

**Status:** Implemented — specs/001-workspace-guardrails/

Create the Cargo workspace with the `domain`, `application`, and `testkit` crates and the `whisper`
binary (composition root) with a command-line entry point that later features extend. Pin the
toolchain and add the guardrails the constitution requires from the start, configured as
`docs/contributing/engineering-standards.md` describes, so that every one of them runs locally with
a single command:

- the workspace lint table, with panicking constructs allowed only in `#[test]` functions, and
  formatting checks
- the dependency-graph test, which fails on any disallowed dependency edge and on I/O crates in
  `domain` and `application`
- the `dyn` and `unsafe` allowlist checks against `allowlist.toml`
- dependency policy (advisories, licences, bans, duplicates) and the dependency audit
- the 100 % coverage check with no exclusions, and checks that fail on `#[cfg(test)]` modules in
  `src/` and on target-specific `cfg` in `domain` and `application`

Every later feature lands inside these guardrails. *(I, II, III, XIV, XV, XVI, XVII, XVIII)*

### 02. Continuous integration pipeline

**Status:** Implemented — specs/002-ci-pipeline/

Run the guardrails from 01 in GitHub Actions on every pull request, calling the same local
command, and make each one a required check on `main`:

- build and test every crate on macOS, Windows, and Linux, and merge their coverage before the
  100 % threshold is checked
- build the crates used by admin clients for Android, iOS, and iPadOS (their tests start running
  on those platforms in 41)
- Miri on any allowlisted `unsafe` crate
- scheduled mutation testing and dependency audits against `main`

It also proves that the local check passes on a fresh clone on each desktop platform (feature 01's
SC-001). *(XVI, XVII, XVIII)*

### 03. Observability and typed errors

**Status:** Implemented — specs/003-observability-errors/

Establish tracing (spans, structured logs, and metrics) and the typed, contextual error conventions
every crate follows. Later features add their own spans and metrics to this baseline. *(XIII)*

### 04. Site configuration and local instance settings

**Status:** Implemented — specs/004-site-configuration/

Define and load the two configuration layers:

- **Local instance settings:** which repository and site directory this instance uses.
- **Versioned site configuration:** human-readable, stored in Git.

Both are schema-validated and loaded once at startup with deterministic overrides. Invalid
configuration stops startup with an actionable error. Adds `whisper init` (create a new site
repository) and `whisper validate`. *(X, XI)*

### 05. Identities, roles, and policy engine

**Status:** Implemented — specs/005-policy-engine/

Model system, admin, and extension identities, and implement the declarative policy engine that
authorizes every privileged action. Policies are versioned in Git and attribute every action to an
identity. Ship default admin roles equivalent to WordPress's Administrator, Editor, Author, and
Contributor, expressed as policies. Adds `whisper policy validate`. Signer rules (08) and approval
policies (58) are later policy kinds evaluated by this engine. *(V, IX, X)*

### 06. Secrets store

**Status:** Implemented — specs/006-secrets-store/

Provide encrypted, per-environment secret storage for credentials such as Git remote credentials,
signing keys, and model credentials. It is reachable only by trusted components and never exposed
to extensions. *(IX)*

### 07. Git repository access

**Status:** Implemented — specs/007-git-repository-access/

Implement the read side of `adapter-git` behind application ports: open, clone, and pull a site
repository, verify its integrity, and read the branches that represent environments, as mapped in
site configuration. Adds `whisper integrity`. Writing commits arrives with the admin client (45).
*(I, X)*

### 08. Commit signer verification

**Status:** Implemented — specs/008-commit-signer-verification/

Verify that every commit a server would serve is validly signed by a signer that policy authorizes
for the paths it changes. An unauthorized commit is refused and reported, and the last verified
commit is checked out instead. This applies at startup and to every later pull. *(IX, X)*

---

## Phase 1 — Content Engine

### 09. Posts and pages

**Status:** Implemented — specs/009-posts-and-pages/

Define the core content entities: posts (dated, listed in archives) and pages (hierarchical,
standalone). Each is a Markdown file with schema-checked front matter covering title, slug,
status (draft or published), author, dates, excerpt, featured image reference, sticky flag, and
parent page. Invalid content is rejected with a precise error. *(X)*

### 10. Content ingestion and index

**Status:** Implemented — specs/010-content-index/

Scan the repository, split front matter from body, and build the derived content index through
`adapter-index`, behind the `IndexStore` port. Adds `whisper rebuild-index`, and switches on the
merge gate that verifies a rebuild produces an equivalent index. The plan chooses the index engine
and records why; a schema change may be applied by rebuilding. Incremental updates of a running
index arrive with live content updates (39). *(IV)*

### 11. Publishing states and scheduling

**Status:** Implemented — specs/011-publishing-states/

Support draft, published, scheduled (a future publish date, evaluated against the current time in a
deterministic, testable way), and private (visible only to signed-in admins) states, plus sticky
posts. Every later listing, archive, feed, sitemap, and search result respects these states.
Delivery stays deterministic for a given commit and clock value. *(I, XI)*

### 12. Taxonomies

**Status:** Implemented — specs/012-taxonomies/

Support WordPress-style classification: hierarchical categories, flat tags, and custom
taxonomies declared in site configuration. Term definitions (names, descriptions, parent terms) and
their assignment to content are versioned in the repository and indexed for archive and filter
queries. *(IV, X)*

### 13. Custom content types and fields

**Status:** Implemented — specs/013-custom-content-types/

Let site configuration declare additional content types and typed custom fields with validation
rules. This covers WordPress custom post types and custom meta fields. Ingestion, indexing, and
validation treat custom types exactly like posts and pages.

### 14. Permalinks and URL resolution

**Status:** Implemented — specs/014-permalinks-url-resolution/

Resolve public URLs to content through a configurable permalink structure (for example
`/{year}/{slug}/` or `/{category}/{slug}/`), with page hierarchy reflected in paths. Resolution is
deterministic and needs no repository scan per request.

### 15. Redirects

**Status:** Implemented — specs/015-redirects/

Support redirects declared in site configuration, and create a redirect from the old URL
automatically when ingestion finds that a slug or permalink changed between commits.

### 16. Content rendering pipeline

**Status:** Implemented — specs/016-content-rendering/

Convert Markdown (CommonMark/GFM) and permitted raw HTML into safe HTML. This step sanitizes
output, resolves internal links and asset references, and generates heading anchors. Other source
formats can be added later as extensions. *(III, VIII)*

### 17. Performance benchmark suite

**Status:** Implemented — specs/017-performance-benchmarks/

Add the benchmark harness and benchmarks for ingestion, URL resolution, and rendering, and switch
on the merge gate that fails on an unexplained performance regression. Later features add
benchmarks for their own hot paths. *(VII, VIII)*

---

## Phase 2 — Delivery, Themes, and Plugins

### 18. Server runtime

**Status:** Implemented — specs/018-server-runtime/

Build the web server in `adapter-http` and run the deterministic startup sequence: verify the
repository and its signers, load configuration, ingest content, then bind ports. The server runs
on macOS, Windows, and Linux and provides a health endpoint, static asset serving, a clear "no
theme installed" response, and graceful shutdown. Rendered content is kept and reused until the
served commit changes or an item's visibility does. Adds `whisper serve`, and switches on the
invariant tests that keep the request path free of model calls. *(VI, XI, XIII, XVIII)*

### 19. Ingress controller with HTTPS and HTTP/2

**Status:** Implemented — specs/019-ingress-controller/

Make the server safe to face the internet by itself. Put the ingress controller in front of the web
server: encrypt everything that leaves the machine, with the operator's own certificate or one
obtained and renewed automatically, and never serve other machines unencrypted unless a named proxy
encrypts for them; speak HTTP/2; validate methods and headers; enforce request size limits; apply
CORS rules and rate limits from site configuration; and reject invalid requests before any handler
runs. *(VII, IX, XIII)*

### 20. Extension packages and manifests

**Status:** Implemented — specs/020-extension-packages/

Define the extension package: a manifest, a WebAssembly module, and, for themes, templates and
assets. Validate manifests, check semver compatibility, and verify the publisher's signature on
install and on every load. Adds `whisper extension validate`, `whisper extension seal`, and
`whisper extension install`.
*(IX)*

### 21. Extension sandbox host

**Status:** Implemented — specs/021-extension-sandbox-host/

Implement the extension host as a runtime adapter behind application ports:

- isolated, bounded WebAssembly instances, loaded only at startup
- capability grants from the manifest and site policy
- execution budgets
- quarantine of failing extensions
- denial and logging of calls outside granted capabilities

*(I, II, IX)*

### 22. Event bus and request phases

**Status:** Implemented — specs/022-event-bus-phases/

Implement typed request, content, response, and system events. Request handling runs five
deterministic phases: observe, propose, answer (added by 25), apply, finalize. Subscriptions come
from manifests and are registered at startup. Phase rules prevent re-entrant dispatch, and every
handler runs under a budget. This replaces WordPress actions and filters. *(IX, XI)*

### 23. Template engine

**Status:** Implemented — specs/023-template-engine/

Implement the template engine as a runtime adapter: templates are precompiled when a theme is
loaded and rendered by the host with a context the theme supplies, with partials, layouts, and
automatic output escaping. *(VIII, IX)*

### 24. Extension SDK

**Status:** Implemented — specs/024-extension-sdk/

Publish the guest SDK that extension authors use, starting with Rust and AssemblyScript: the typed
events and commands, ergonomic handler registration, manifest generation, a local test harness that
runs an extension against a fake host, and a plugin starter template. Each later extension-facing
feature adds its API to the SDK. This is the WordPress plugin developer experience, without global
hooks.

### 25. Theme runtime

**Status:** Implemented — specs/025-theme-runtime/

Let a theme own routing and presentation: route handlers for `GET` and `HEAD` (forms of visitors
come with 61), rendering through the template engine, static assets, and response headers and
status. Exactly one active theme serves the site, selected in site configuration. Adds the theme API
to the SDK. *(IX)*

### 26. Plugins and response proposals

**Status:** Implemented — specs/026-plugin-response-proposals/

Let plugins subscribe to events and return typed response proposals, such as status suggestions,
header additions, and transform descriptors (for example, "insert this snippet before `</head>`").
The theme accepts or discards them and applies the accepted ones through host services. The
administrator can set the order in which plugins' handlers run in site configuration; plugins not
named keep the order of their full names. Development mode adds trace headers and a dry-run mode
for tuning plugins. This is the safe equivalent of WordPress filter and action hooks. *(IX)*

### 81. Plugin events

**Status:** Implemented — specs/081-plugin-events/

Let plugins define events of their own for other plugins: each declares its event types and their
typed data in its manifest, and emits them as commands. The host dispatches an emitted event after
the current dispatch ends, never inside it, and only one level deep: a handler of a plugin event
cannot emit another. Dispatches stay within the request's budget and in a fixed order. A plugin
that subscribes to another's events names it, and is validated against its manifest. Adds plugin
events to the SDK. This is the safe equivalent of the custom hooks that plugins such as WooCommerce
offer each other. *(IX, XI)*

### 27. Plugin endpoints

**Status:** Implemented — specs/027-plugin-endpoints/

Let plugins declare endpoint routes of their own in their manifest, such as webhooks, payment
callbacks, and media URLs, outside the active theme's page routes. Endpoints are registered at
startup, validated by ingress, dispatched through the event bus to the plugin's sandbox, and answer
within a budget. Keeping what they receive becomes possible with the data of plugins (60). *(V, IX)*

### 28. Outbound network capability

**Status:** Implemented — specs/028-outbound-network/

Provide a capability-gated network service that extensions can be granted for calling external
services (media services, email providers, spam checks, embed providers). Calls are restricted to
the hosts in the grant, time-bounded, circuit-broken, and traced. They run outside the request path
by default; request-path use needs an explicit grant and a strict time budget. A grant is honored
whatever the service is, one that is or uses a model included; the service is no way to the model
gateway. *(VI, IX, XIII)*

### 29. Extension configuration

**Status:** Implemented — specs/029-extension-configuration/

Let each extension declare a configuration schema in its manifest. Values live in versioned site
configuration and are validated at startup. Extensions read only their own configuration through
a granted capability. This is the equivalent of the WordPress Settings API and plugin options.

### 30. Site search

**Status:** Implemented — specs/030-site-search/

Provide full-text search over published content, using the index. A search route and query API
are available to themes. Ranking is basic: advanced recommendation is out of core scope and is
available to extensions through the index.

### 31. Feeds

**Status:** Implemented — specs/031-feeds/

Provide RSS and Atom feeds: site-wide, per taxonomy term, and per author, respecting publishing
states.

### 32. Default theme and template hierarchy

**Status:** Implemented — specs/032-default-theme/

Ship a first-party default theme. It implements the WordPress-equivalent template hierarchy:

- front page (latest posts or a static page)
- single post and page
- category, tag, custom taxonomy, author, and date archives
- pagination
- search results and the 404 page

It links the feeds, meets WCAG 2.2 AA, and doubles as the theme starter template in the SDK.

### 33. Child themes

**Status:** Implemented — specs/033-child-themes/

Allow a theme to declare a parent and override only selected templates, partials, assets, and
configuration defaults. Everything else is inherited. Inheritance is resolved at startup.

### 34. Navigation menus

**Status:** Implemented — specs/034-navigation-menus/

Define named menus in site configuration, with links to content, taxonomy archives, custom URLs,
and nested items. Themes declare menu locations and render the assigned menus; the default theme
provides a primary and a footer location.

### 35. Theme regions and widgets

**Status:** Implemented — specs/035-theme-regions-widgets/

Let themes declare regions, the equivalent of WordPress sidebars and widget areas. Site
configuration places widgets into them. Plugins provide widget content as response proposals, and
the theme decides what is rendered. Core widgets cover recent posts, category list, tag cloud,
search box, archives, and custom HTML, and the default theme provides a sidebar region.

### 36. Content components

**Status:** Implemented — specs/036-content-components/

Support typed, declarative components inside content: the equivalent of WordPress shortcodes,
blocks, and reusable patterns. Components are validated against the schemas of the extensions
that provide them and are rendered by the host from descriptors. Content stays portable
Markdown. *(VIII, X)*

### 37. Media references and media providers

**Status:** Implemented — specs/037-media-references/

Let content reference media through typed media references (featured images, galleries,
attachments), with alt text required for images. Media are files in the site's repository, which
the server delivers, or are kept, delivered, and transformed by an external media service, which a
media-provider plugin connects. The core defines the media-provider extension point and validates
references; adding media to a service, image variants, and other digital asset management stay with
the services and extensions. *(IX)*

### 38. Sitemaps, robots.txt, and discovery metadata

**Status:** Implemented — specs/038-sitemaps-discovery/

Provide an XML sitemap, robots.txt, a site icon, and canonical and discovery metadata that themes
render. These match what WordPress core provides. The sitemap is written when something it depends
on changes, and stored in the content index. Plugins can read published content, for the pages they
propose changes to, at their endpoints, and to filter the sitemap by code.

### 39. Live content updates

**Status:** Implemented — specs/039-live-content-updates/

Keep a running server's content in step with its repository. The server looks at its
own copy of the repository once a minute, and pulls when the Git host notifies it, if that is set
up; it never polls the remote. It verifies each new commit's signers (08), and re-ingests commits
that change only content into the running index incrementally, without a restart. *(X, XI)*

### 40. Blue-green configuration swaps

**Status:** Implemented — specs/040-blue-green-swaps/

Apply a pulled commit that changes configuration, extensions, or policies by starting a new
instance on that commit and switching traffic to it once it is ready. If the new instance fails to
become ready, the old one keeps serving and the failure is reported. *(XI)*

### 89. Repairs to pages and feeds

**Status:** Implemented — specs/089-page-feed-repairs/

Close the gaps in the guard of theme templates (23), with each case as a test: names of tags that
are split by a comment or `set` or put together by an `if`, `super()` in a nested block, a
`<script>` that a comment keeps open, `<script/>` inside `<svg>` and `<math>`, addresses in two
parts, and `<meta http-equiv="refresh">`. Values are also refused in attributes that HTMX runs as
code, such as `hx-on:click` and `hx-vals`, and addresses in those such as `hx-get` are checked as
links are, each also with `data-` before it. Cleaning of HTML (16) knows the comment end `--!>` and
the exact end of `<style>` and its like, and refuses an insertion whose comment never ends. The
index is built once after each update of WhisperCMS, as cleaning may have changed. A feed of content
with parents reads the full text only of the entries that it shows. The check that no document names
the former engine of the index goes, as it has done its work.

Two speeds come close to their limits on the machines of CI, and went over them at times: a feed to
which a plugin adds (50 ms), and building the index with categories and tags (a fifth longer than
without). The plan measures where their time goes and spares some of it; the limits stay. *(VII,
IX)*

### 88. One key file for secrets

**Status:** Implemented — specs/088-one-key-file/

Keep the protection key of the secrets store (06) in the same way on every system: in a file outside
the site directory, which is made with the first secret and readable by its owner only. WhisperCMS
says where it is when it is made, as nothing opens the store without it. A key in the environment
variable stays possible. Each store gets a permanent ID, so that its key is found again after the
site directory was moved. The keys in the Keychain, the Credential Manager, and the Secret Service
go at once, with their packages and their part of CI: nothing was released yet, so no command moves
old stores, and whoever has one is told to enter the secrets again. The encryption stays as it is.

There is no passphrase: admin clients rely on what their devices bring, such as disk encryption, the
screen lock, the separation of apps, and the device's own backup, which may hold the key as well.
Where a server's key is backed up is up to the operator; the guide says that a backup with both the
store and its key is as secret as what is in the store. The key file does not protect a server
process that was taken over; that a server cannot write to the repository (V.2), and features 85 and
87, limit what such a process could give away. The plan replaces what AD-047 says of the key.

Choosing, making, and changing the key happen under the same lock as writing the store, and after a
crash the pending key is tried too. A key file that belongs to `root` and that its group may only
read is accepted, as Kubernetes provides it; one that everybody can read is refused. On Windows,
WhisperCMS makes the key file readable by its owner only, and warns if others can read it (TD-39). A
key in the site directory gives a warning. *(III, IV, IX, XVIII)*

### 117. 600 requests a second on the reference machine

**Status:** Planned

One complete site answers 600 requests a second on the reference machine, which has two processors,
so that most sites that run on WordPress today never need a second server. The site has everything
at once: HTTPS, the default theme, menus, a sidebar, components, feeds, search, and a sitemap, over
10,000 posts, and ten plugins: three that help authors, three for statistics, three for what a page
shows, such as comments, and one for the single visitor. 95 % of the answers begin within 50 ms,
measured where they leave the machine while other computers ask. A reference test checks this from
before the feature on, and reports the memory each time. Before the feature, about 200 a second are
answered in that time. The processors are nearly full then and the memory is not.

The work itself gets cheaper. Nothing new is kept between requests: finished pages and what plugins
say of them are made each time, as it is hard to be sure when something kept is outdated. The plan
measures each of these, and takes those that save the most:

- Plugins run only where they can matter, so not for a picture; starting one, handing over what it
  reads, and running its code take less.
- A plugin's code is ready before the first visitor comes. Now its first call prepares it, takes much
  longer, and may be cut off.
- What plugins add goes into a page without reading the whole page again.
- The fingerprint of a page or a feed, the check of a feed, and the plain text of a post take less.
- Less memory is taken and given back for each request.
- The queue for new connections is long enough for many at the same moment.

Only if all of this together is not enough is it decided anew whether anything is kept.

These reference tests also failed on the machine on 31 December 2026, and pass after the feature. The
times are those within which 95 % of the answers to 50 visitors began, where 50 ms are allowed:

| What was asked for | Time |
| --- | --- |
| Feeds of a theme | 53 to 59 ms |
| Feeds with what a plugin adds | 61 to 66 ms |
| Searches | 65 ms |
| Pages for which 20 plugins read their settings | 63 to 67 ms |
| The feed of 10,000 items with parents | some readers were refused with 503 |

| What was done | Time | Allowed |
| --- | --- | --- |
| Plugins that use all the time they may hold a request up | 50.2 ms | 50 ms |
| 20 extensions make a start longer | 0.43 s | 0.2 s |
| The index of 10,000 posts with links is rebuilt | 69 s | 60 s |

On the complete site, 95 % of the answers began within 1.6 s at 600 requests a second, with 200 MB of
memory. In an earlier run the sitemap was refused with 503 once.

The limits and the load of the tests stay as they are. *(VII, IX)*

### 90. Slow and greedy visitors

**Status:** Planned

No visitor can keep the others out. What one visitor has not read yet takes at most a quarter of the
memory for pages, a connection without real progress ends after 30 seconds, and over HTTP/2 the
server hands over only as much as the visitor can receive. A request that waits for a free place to
make a page gives up after about 10 seconds with 503 and `Retry-After`. A visitor's place stays
taken until the page is finished, also when they cancel. There are 4,000 connections in place of
1,000; once half are taken, 25 for each visitor. The log names a proxy that is not trusted, and
reminds daily of visitors whom a proxy does not name. The plan measures the memory first and
compares slow readers with Pingora (AD-071).

A trusted proxy may keep a connection without requests open for longer than the 15 seconds of today,
as some load balancers use one again after a minute, and would answer with 502. The test of attacks
over HTTP/2 gets one that mixes cancelled requests with requests for the health address, and what it
shows is fixed. With `behind_proxy = true`, the base address must begin with `https://`, also when
the proxy is on the same machine. *(VII, XIII)*

### 91. Repairs for plugins

**Status:** Planned

A plugin that waits for a service takes its place back in an order that cannot block the others.
Only the part that fails is paused, such as one endpoint, route, or event handler, and the whole
extension only when several parts fail (IX.8; this changes AD-080). Extensions are translated when
an instance is prepared, not at the first call. That makes a start slower, so the plan measures
where its time goes and shortens it: 20 extensions still add less than 200 ms. One lookup runs for
each name of a host, a plugin has at most four at a time, and some places stay free for other
plugins. Behind an outgoing proxy, a plugin cannot tell which ports are open. The AssemblyScript SDK
puts long JSON texts together without running out of memory, and `assert` stops a plugin as the
guide says. The guide shows how to answer when there is no room to wait. *(IX, XIII)*

### 92. Publishing does not get stuck

**Status:** Planned

A mistake in one place no longer holds up the rest:

- A missing branch of another environment is a warning, and `whisper pull` can always fetch a
  repair, also when `site.toml` in the working copy is faulty.
- A faulty draft is left out with a warning. A mistake in what is published blocks as before.
- A file that was edited on the server is a warning, and a configuration change checks only the
  objects that are new since the running version.
- A swap that failed is not tried again once its commit was taken back.
- A policy is valid only if an active administrator with a key may change `policy/`.
- A commit with names that some systems take for the same, such as `Post.md` and `post.md`, is
  refused.
- The Git token goes only to the configured server, never to where that one redirects.
- Notices of new commits (39) cannot be blocked: 32 places in place of 4, two for each visitor, and
  10 seconds to arrive, and HTTP/2 lets in no more than really arrives. A server with notices set up
  also asks its remote every 15 minutes whether there is something new. This changes AD-162 and
  R-49.
- A content file of the largest permitted size (16 MB) renders on the reference machine without using
  up its memory. Such a file took about 6 GB, more than the machine has, and Linux ended the process:
  one author could stop the whole site. The reference test
  `complexity_reference::the_largest_body_takes_time_in_step_with_its_size` shows it.

The guide explains how to repair a reversed merge, how several people work together, and what to do
with `trusted_commit` after somebody was removed. *(IX, X, XI)*

### 93. Certificates, index files, and the log

**Status:** Planned

A server whose certificate is still valid for the site's main address starts with it at once, and
gets one with the missing names meanwhile; the log names the hosts that do not work yet. It asks for
a new one only if a name is missing, keeps the old one, and notes a commit as served only once it
can answer. Folders that others on the machine can read give a warning, lock files are opened in a
way that network drives accept, and failures while tidying the index are logged, counted, and tried
again. `whisper serve` logs its important events without any setting, but not every request. *(XI,
XIII)*

### 82. Nothing leaves an instance out of turn

**Status:** Planned

Close the gaps around the exchange of a blue-green swap (40). What plugins of a new instance hand
over for services waits until that instance serves the site, and is dropped if it never does
(AD-177). The old instance gets a short time to finish the calls that wait, except those that the
new policy no longer allows. A server that stops before the exchange does not note the new commit as
served, nor count the swap as done. Plugins need no change.

A new instance must also show a sample page without an error status that the present one does not
have, and a listing with content, so a theme cannot take a whole site down with "503".
`ops/told.toml` moves on only once telling the plugins worked, or the old state is gone. If what
follows the branch crashes, that is an error in the log, and it looks again a minute later. A
preparation that was given up stops at its next step, and `serve.lock` is kept until the program has
ended. *(IX, XI)*

### 94. Allowed hosts of scripts

**Status:** Planned

Pages run script files only, from the site itself and from hosts that an administrator allowed by
name. Scripts written into templates do not run, and neither does text as code (`eval`). This
changes FR-016 of feature 25, and is what plugins need that bring in an outside service, such as one
for comments. *(IX)*

### 115. Permissions for headers, cookies, and the visitor's address

**Status:** Planned

An extension receives and sets standard headers that are known to be safe without asking, and any
other only with a permission, as for everything else (AD-186).

- Safe to receive are `accept`, `accept-language`, `content-length`, `content-type`,
  `if-modified-since`, `if-none-match`, and `origin`. Safe to set are those that themes and plugins
  may set today, with the same checks. The guide lists them.
- Any other, such as `HX-Request-Type`, is named in the manifest, as required or optional and with
  what it is for. The site's policy grants it by name, or does not. One that is not granted is not
  passed on or not sent, and the log and `whisper validate` say so. `referer` and `user-agent` are
  among these from then on, as they say something about a visitor (R-27).
- This holds for themes, for plugins that hear of requests or propose headers, and for endpoints
  (27). As it asks more of some extensions than today, it comes before the test version (116).
- The visitor's address has a permission of its own. WhisperCMS gives the address that it checked
  itself, as anybody can forge the headers that name one, and these stay hidden. Before the grant it
  is said that the address is personal data.
- Cookies are requested and granted one by one, by name, to read or to set. An extension never sees
  another cookie, nor the one that signs people in to the online area (63). WhisperCMS sets the safe
  options, such as sending it only encrypted. An answer that depends on a cookie is not kept in
  shared caches, and neither is one that depends on the address.
- Never granted is what would let an extension act as the visitor or break the answer: to receive
  sign-in details and proofs, and to set what the server itself answers for, such as the type and
  the length. A content policy can still only become stricter, and a header that leads elsewhere
  stays on the site, as redirects do.
- Before a grant, `whisper extension install` says in plain words what a header tells about visitors
  or can change for them. An answer that depends on a header says so to caches by itself. *(V, IX)*

### 116. Ready-made programs and a test version

**Status:** Planned

For each version, CI builds the server program for Linux, macOS, and Windows, tests what it built,
and publishes it with checksums and a signed proof of its origin. The feature settles who signs
releases and the default theme (TD-60).

The first such version is a test version, for a few people who know Git well. It comes this early
because, as far as we know, nobody from outside has used WhisperCMS yet, and what they find is
cheaper to change now than after the import and the app. It is clearly marked as neither ready for production nor stable:
anything may still change, and each version says what did (AD-184). A short guide leads from the
download to a first site and a first signed post, and says how to report what goes wrong.
`SECURITY.md` says how to report a hole in private. The program sends nothing home. *(III, IX,
XVIII)*

### 114. Interactive themes

**Status:** Planned

Let themes be built with HTMX, with Svelte, and with similar frameworks for the browser. A template
still makes each page, so that it can be read without scripts (AD-185).

- Themes and plugins get the headers of a framework, such as `HX-Request-Type`, and set those of its
  answers, such as `HX-Trigger`, with the permissions of feature 115. So caches keep a fragment and
  the whole page of one address apart, without the theme's doing.
- What plugins insert into whole pages does not get into fragments by mistake.
- A guide page and two small example themes, one with HTMX and one with Svelte, which are tested in
  a browser under the rules for scripts (94). Neither library is part of WhisperCMS, and authors run
  the build of Svelte themselves. What needs `eval` in the browser does not work. *(VII, IX)*

### 95. Roles for each commit

**Status:** Planned

For content and media, a server compares each file before and after a commit, and checks whether the
signer's role allows to create, edit, publish, or delete it. The rules for paths stay as an outer
limit, and a rule that names a person works whatever their roles. New sites let contributors,
authors, and editors sign for content only with this. *(IX, X)*

### 105. Working with agents and other programs

**Status:** Planned

Make it easy and safe for a program from outside, such as an AI tool or a CI job, to work on a site
through Git (V.8). Much of it helps people too.

- **A check before pushing.** A command says whether a server would accept the commits that are not
  pushed yet, and if not, which commit, file, and rule are the reason, for people and as JSON. It
  uses the same code as the server.
- **An identity of its own.** The policy gets a kind of identity for programs, with a signing key,
  roles, and the person who is responsible for it. It can be told from people in the history, and
  can never change the policy, whatever its roles say. A command writes the entry for a new program,
  which an administrator commits.
- **Instructions in the site.** `whisper init` and `whisper extension new` write an `AGENTS.md`,
  which many coding agents read by themselves: where things are, which commands to run, and to write
  drafts on a branch. It is a help only; what protects the site is the check of the server.
- **Content types for programs.** `whisper type list` says as JSON all that is needed to write a
  valid item without trying.

A guide page shows how to set up an agent that may write drafts on a branch of its own and not
publish, and tests show that its commits which publish or change settings are refused. There is no
MCP server: agents that work with files and Git need none, and one on a server could not write
content anyway (V.2). *(V, IX, X)*

### 96. Repositories with SHA-256

**Status:** Planned

WhisperCMS works with Git repositories in the newer object format, which new repositories will have
by default from Git 3.0 on. IDs of commits and objects hold both lengths, and until everything
works, the message says what is wrong in place of "cannot reach the repository". *(X)*

### 97. Lasting IDs of content

**Status:** Planned

Every item has an ID. It is the path of its file, unless the file names another one, so nobody has
to write it. Automatic redirects, the identity of feed entries, revisions, and what plugins keep
about an item follow the ID, also when a file is renamed and edited in one commit. Two items with
the same ID are an error. Where WhisperCMS renames a file, it writes the old ID into it. Entries of
feeds stay the same for readers (AD-182). *(X)*

### 98. Author profiles

**Status:** Planned

A site lists its authors with a name and, if wanted, a short text, a picture, and the admin they
belong to. Guests need no admin in the policy. Pages, feeds, and archives show the name; without a
profile, the name of the admin as today. *(X)*

### 99. One bundle of ports

**Status:** Planned

Use cases take one type that names all ports, by a trait with associated types, in place of up to 12
type parameters. Behavior does not change, and dispatch stays static. *(I, II)*

### 70. WordPress import: content

**Status:** Planned

`whisper import` turns a WordPress export (WXR) into files of a site: posts, pages, custom post
types, taxonomies with their parents, authors (98), media with their descriptions, and menus. It
writes files only; the owner checks, commits, and signs them.

- A dry run reports what comes over and what does not fit, such as shortcodes, missing pictures, or
  files that are too large. Nothing is left out silently, and what an export never holds, such as
  groups of translations, is named too.
- Each item keeps its WordPress number. An import can be run again: what came over before is found
  by that number, nothing is there twice, and files that the owner has changed since are not
  overwritten.
- Scheduled posts keep their dates, with the right time zone.
- E-mail addresses are never written into the site's files. Private and password-protected posts are
  left out unless the owner asks for them, as everybody with access to the repository could read
  them.

The export is untrusted input. Comments follow with feature 71. *(IX, X)*

### 111. WordPress import: old addresses

**Status:** Planned

Visitors and search engines still find what they knew. The import (70) writes redirects (15) from
the old permalinks, and links inside the content lead to the new addresses. `/?p=123` and
`/?page_id=45` lead to the item with that WordPress number. The dry run shows which old address
leads where, and lists those that lead nowhere, such as links to categories by number. *(X)*

### 101. Merges made by a hosting service

**Status:** Planned

A site can turn on merges made with the button of its hosting service, such as GitHub. A server
accepts one only if every commit in it is signed and allowed, it changes only content and media, and
each file comes unchanged from one of the two sides (X.8, AD-183). Edits made on the service's
website and squashed commits stay refused. The guide says that whoever may merge there decides when
signed content goes live. *(X)*

### 108. A plugin for search engines and link previews

**Status:** Planned

Provide a plugin of WhisperCMS's own that gives each page a description, and what social networks
show for a link: title, text, and picture. An author can keep a page out of search engines and the
sitemap. It grows out of the example in the tests of the SDK, is signed and offered by the project,
and no site gets it unasked. *(VII, IX)*

### 112. WordPress import: custom fields and search details

**Status:** Planned

The import (70) takes over custom fields where a content type (13) has a field for them, and titles
and descriptions for search engines from Yoast SEO and Rank Math, for the plugin of feature 108. The
dry run names the fields that have no place yet, so that the owner can declare them and import
again. *(X)*

### 113. Guide for moving a WordPress theme

**Status:** Planned

A guide page shows how to move a WordPress theme: which template becomes which, as the names are the
same (32), and what takes the place of PHP functions, hooks, and shortcodes. It is written so that
an AI tool can follow it too (105), and is tried on a real theme. *(IX)*

### 106. A preview version

**Status:** Planned

Publish a version for more testers than the test version (116) had, with what was learned from them,
the import, and what an author of extensions needs. Both SDKs are published with it, under version
tags that `whisper extension new` uses, and a table shows which SDK fits which version of WhisperCMS
(AD-090). The guide says plainly that the host interface may still break during the preview, and
that each break is announced with what to change (AD-184).

The preview is for technical people who work with Git already and need no app. It is clearly marked
as not ready for production, and says what is missing. Its purpose is to learn from them before the
app is built. The guide shows the way from the download to a first site and a first signed post.
`whisper init` offers to make a signing key for who has none, and sets up Git for this one site to
sign with it. It never changes a key that exists.

- 5 to 10 testers try it, at least three of whom run a WordPress site today. We note how long the
  first site and the first signed post take, and where they get stuck. They tell us themselves; the
  program sends nothing home.
- The import (70, 111, 112) is tried on at least five real WordPress sites. Their owners run it on
  their own machines and send only the report, as an export holds private data.
- A public page says what WhisperCMS protects against and what it does not. *(III, IX, XVIII)*

---

## Phase 3 — Administration

### 100. Choosing the interface of the admin client

**Status:** Planned

Decide by trial, not from documentation, how the admin client is shown on macOS, Windows, and Linux
(AD-181). Each system needs a good solution, not necessarily the same one, so native interfaces and
mixes count as much as one technology for all. The requirements come first: screen readers,
right-to-left text and Asian input methods, long texts without delay, work without a network, a
secure link to the Rust core, and automated tests. Reports of real faults rule candidates out. Two
or three then get the same small piece on the real core: a list of posts, the Markdown editor, a
form, and a separate preview, tried on real devices. A small test on an iPhone and an Android phone
shows that the link to the core works there too.

The same trial finds out how to push to a Git remote over HTTPS, which `gix` cannot do yet (TD-78).
The result is a decision in arc42 section 09; the code is thrown away. *(III, XII, XVIII)*

### 42. Admin client shell on desktop

**Status:** Planned

Build the admin client for macOS, Windows, and Linux with the interface that feature 100 chose. A
trusted Rust backend (the same `domain` and `application` crates as the server) holds all filesystem
and Git access, and the UI reaches it only through a single bridge. As much as possible is in the
shared core: what a screen shows, which actions there are, checks, and messages. One list of
expected behaviors is tested against every interface.

The first-run flow opens or clones a site repository, creates a signing key, and shows its public
half, which an administrator adds to the policy. The app shows a dashboard of the site's state,
works fully offline, meets WCAG 2.2 AA, and has layouts for small screens from the start. Running
extensions is a part of its own, and CI builds and tests the app without it too (XVIII.4). *(XII,
XVI, XVIII)*

### 44. Admin client localization

**Status:** Planned

Make the admin client translatable, with right-to-left layouts and a language setting, so that
every later admin screen is built translatable from the start. Multilingual content stays out of
core scope. *(XII)*

### 45. Committing and synchronizing changes

**Status:** Planned

Add the write side of `adapter-git`: create signed, attributed commits, and synchronize with the
remote (pull, merge, and push). Conflicts are detected, explained in plain language, and resolved
with guidance. Nothing publishes without an explicit commit. The app never makes a reversed merge.
*(X, XII)*

Administrators commit to a branch, which is then merged into an environment. The push over HTTPS is
our own, as found in feature 100; where it does not work, an installed `git` takes its place on
desktop systems.

### 46. Content lists

**Status:** Planned

Browse posts, pages, and custom types in the admin client, with search, filters, and bulk actions
including moving to and restoring from trash.

### 47. Content editor

**Status:** Planned

Create and edit posts, pages, and custom types. Front matter forms are generated from content type
schemas, alongside Markdown editing with a rendered preview, taxonomy pickers, a media reference
field, and local autosave. The policy gets actions for each content type, so that an editor can be
let to change recipes but not pages (TD-27).

### 48. Local preview

**Status:** Planned

Preview the site with unpublished changes from the admin client, running the site's theme and
plugins in the extension sandbox. The preview is strictly separate from the administration: nothing
that a theme or a plugin puts on a page can reach the functions of the app. Without the sandbox, the
app shows the text on the built-in pages (AD-096), and the exact preview comes from a server that
serves a preview branch. *(IX, XII, XVIII)*

### 50. Revisions and history

**Status:** Planned

Show the revision history of any content item or setting from Git. Compare any two revisions and
restore an earlier one as a new commit. This is the equivalent of WordPress revisions, with full
diff and audit.

### 51. Media management

**Status:** Planned

Add media to the site's `media/` folder from the admin client or, where a media-provider plugin
offers it, to its service, and later from the photo libraries of phones (43). The app provides a
browsable media library that the editor's media field uses, alt text and caption metadata, and
reports of unused media.

### 102. Packages without code

**Status:** Planned

A theme or a plugin that declares nothing which needs code, such as a plugin with components only,
is a package without `module.wasm`, as child themes are. Its author needs no compiler (TD-65).
*(IX)*

### 52. Extension management

**Status:** Planned

Install extensions from Git sources, then enable, disable, upgrade, and remove them. Before any
change is committed, the app shows the capabilities the extension requests and the configuration
changes for review. This is the equivalent of the WordPress Plugins and Themes screens.

The settings that an extension declares in its manifest (29) get a form, made by the app from their
types, labels, and order, so nobody has to write TOML (TD-54). Screens that a plugin designs itself
come with feature 53. *(IX, XII)*

### 54. Theme switching and customizer

**Status:** Planned

Switch the active theme and edit theme configuration (colors, logo, header, menus, widget
placement) with a live local preview, then commit. This is the equivalent of the WordPress
Customizer.

### 55. Site settings

**Status:** Planned

Edit site-wide settings in the admin client: title, tagline, front page choice, posts per page,
permalink structure, media settings, timezone, and date formats. Every change is validated and
committed.

### 56. Admin user and role management

**Status:** Planned

Manage admin identities and role assignments from the admin client, and view commit attribution per
user. This is the equivalent of WordPress Users for administrative roles. Visitor accounts are out
of core scope. *(IX)*

---

## Phase 4 — Operational Data and Visitor Interaction

What servers create stays on servers and never enters Git (V.2, X.6). The core has no comments;
plugins have them.

### 57. Operational store

**Status:** Planned

Introduce the authoritative operational store, owned by `adapter-ops`, for all that servers create:
the data of plugins, what visitors send, visitor personal data, the audit log, and operational
settings. It is reached only through ports and comes with backups, tested restores, forward-only
migrations, and crash-safe durability. The plan chooses an embedded engine, most likely SQLite, and
records why. *(IV)*

The plan also has to meet these requirements:

- The server opens the store once, when it starts, and migrates it only then. Both instances of a
  blue-green swap (40) use the same open store.
- A site that keeps such data runs on one server, unless its operator really shares the store
  between servers (AD-174). The guide says so where it introduces the store.
- It holds data of the site only. The notes `ops/told.toml` and `ops/served.toml` belong to one
  server and stay files (AD-175).
- It does not open for another environment than its own, such as a copy of staging in production.
- Related records are saved together or not at all, and no transaction stays open during network
  calls, Git work, or extension code.
- IDs are stable: the same request again gives the first result, and other content under the same ID
  is refused.
- Failures are told apart: busy, full disk, damaged, too new, wrong environment. Half-migrated data
  is never served.
- Crashes, interrupted migrations, and restores are tested. A backup is not a copy of the live file.
- At shutdown, saved work is finished or left safely in the store before the store closes.

### 60. Data of plugins

**Status:** Planned

Give each plugin a place in the operational store for what is not content, such as comments, form
entries, subscriber lists, and counters. A plugin reads and writes its own data directly, with a
capability that an administrator granted, within limits on size and number, and never sees that of
another (V.3). An entry can say which person it belongs to, so that it is found when that person
asks for it (64). None of it ever enters Git. Until automations can be approved (58), a plugin
changes its data only while it answers a request, never by itself (V.4).

What a plugin keeps carries a version of its own. While a swap (40) runs, the old and the new
version of a plugin work on the same data, so both must be able to read it. If an update of a plugin
cannot be undone because of its data, that is said before an administrator approves it (AD-184).
*(IV, V, IX, X)*

### 58. Approved automations

**Status:** Planned

Whatever a plugin changes on a server by itself, it declares in its manifest as an automation: what
sets it off and what it changes. An administrator approves automations in the signed policy, and
reports say in plain words what will happen without asking. What is not declared or approved does
not run, and what an update adds stays off until it is approved (V.4). An automation can change only
operational data. The feature also takes the four actions `proposal.*` out of the policy's catalog,
as a server applies nothing to Git any more (AD-178). *(V, IX)*

### 83. Calls that must arrive

**Status:** Planned

Calls to services (28) stay best effort unless the plugin says that one must arrive. Such a call is
saved in the operational store, survives restarts, is retried for longer, and ends as delivered,
failed, or unknown. The rights in force are checked before each attempt (AD-177). It can still
arrive twice after a crash, so the plugin sends the service something to know it by. *(IV, IX, XIII)*

### 61. Forms of visitors

**Status:** Planned

Let themes accept forms and hand the checked input to a plugin, and let plugins offer forms in a
plain form that a theme can give its own look, as components have it (36). Forms are protected
against being sent from other sites and against floods. They work without scripts, and also when a
framework such as HTMX sends them and gets a fragment as the answer (114). A plugin can judge
whether an entry is spam. What visitors send is kept as data of the plugin (60). This is what
comments, contact forms, and similar extensions build on. *(V, IX, X)*

### 103. Pages of plugins

**Status:** Planned

Let a plugin with a capability for it answer an address with a whole page made of its own data, such
as an event of a calendar. The plugin gives the data and a plain form, and a theme decides how the
page looks. The plan settles whether such pages can be in the search, in feeds, and in the sitemap,
as they are not in Git. The screens of the online area (63) work in the same way. *(IX, XI)*

### 63. The online area

**Status:** Planned

Offer an area on the server in which people work with the data that plugins keep there, such as
moderating comments, also from a phone. It is off by default, is reached only under a host name of
its own and encrypted, and can show the settings of a plugin but not change them (XII.5, AD-180).

- The core signs people in with passkeys, whose public half is in the policy, and checks each action
  against the policy. Admins add that half in the user management of the admin client (56). No
  password is stored.
- It looks as its **management theme** says, which is not the site's theme. WhisperCMS provides one,
  and a child theme can adapt it. Plugins bring their screens in a plain form, so they work in any.
- What people do there is in the audit log.
- Tests try what went wrong in other systems: what a plugin or a visitor supplies never runs as
  script there, a plugin cannot act with the session of the person who is signed in, and no other
  page can show the area inside itself to win a click. *(V, IX, XII, XIII)*

### 62. The comments plugin

**Status:** Planned

Provide a comments plugin of WhisperCMS's own, outside the core, signed and offered by the project:
no site gets it unasked. It does what WordPress does: threaded comments, holding them for approval,
spam, trash, notifications, and settings for the site and for single posts. People moderate in the
online area (63). It uses only what every plugin can use, and so shows whether that is enough. A
site can take a service or another plugin in its place. *(IX, X)*

### 71. WordPress import: comments

**Status:** Planned

Import the comments of a WordPress export into the comments plugin (62), with the personal data of
commenters only in the operational store.

### 109. A contact form plugin

**Status:** Planned

Provide a plugin of WhisperCMS's own with a contact form: an author puts it on a page, entries are
kept as data of the plugin (60) and read in the online area (63), and somebody can be told of a new
one through a service. It is protected against spam as forms are (61), is offered as the default
theme is, and no site gets it unasked. *(IX, X)*

### 64. Privacy tools

**Status:** Planned

`whisper privacy` exports or erases on the server all that is kept about a person, across all
plugins, with an entry in the audit log that does not name them. Plugins that use a service are
told, so that they can erase it there too (83). The guide says how long backups keep what was
erased. This is the equivalent of WordPress's privacy export and erase tools. *(IV, X)*

### 65. Several servers for one site

**Status:** Planned

A guide page for operators who run one site on several servers, and no code for it: scaling out is
their concern (AD-174). It says what WhisperCMS does and does not do: each server builds its own index
from Git; which data belongs to the site and which to one server; that nothing is forwarded or
replicated; and that each server emits its own events. It begins with what follows from that: a site
without data of plugins runs on as many servers as wanted, but one with comments, forms, or an online
area belongs on one server, as what is sent to one does not appear on another. That changes only if
the operator shares the store with a tool that lets every server write, which most tools for SQLite
do not. It also tells authors of plugins how to deal
with an event that comes on more than one server. Scheduled events (66) and agents (67) add their
part to the page when they are built. A test shows that servers on
one commit give the same answers. *(IV, XI)*

---

## Before the first public launch

What a site on the open internet needs besides its features. The findings come from the reviews of
December 2026.

### 84. Limits for media

**Status:** Planned

A media file may have at most 100 MiB: `whisper validate` reports a larger one, and the server does
not read it into memory. Larger media belong with a media-provider extension (37). Requests for
files hold no place meant for pages while they wait. *(VII, XI)*

### 85. Health on the command line

**Status:** Planned

`whisper health` says on the server's own machine which commit is served, which is the newest known
one, and why they differ, for people and as JSON, with an exit status for scripts. It also shows a
trusted proxy that does not say who the visitor is, as visitors are then not limited, and warns of a
server that runs as root, and of a protection key that comes from the environment variable or lies
in the site directory. The health address stays as it is: a commit that is refused is no reason to
restart a server that works. Feature 76 adds further checks.

It also lists addresses that visitors asked for and that were not found, the most frequent first, so
that missing redirects (15) can be added, above all after a move from WordPress. Only the address
without its query and a count are kept, nothing about visitors, and only for a limited number of
addresses, so that nobody can fill the disk. *(XI, XIII)*

### 104. Compression and versioned pictures

**Status:** Planned

Pages, feeds, sitemaps, and text files are sent compressed. What plugins answer is not, as its size
could give away secrets. Pictures in posts have a version in their address, as style sheets have, so
browsers keep them. *(VII)*

### 86. Updates and backups of a server

**Status:** Planned

A guide page covers updates, going back a version, backups, and restoring them. It names every part
of a backup, and that the first start after an update takes longer, as the index is built again.
Tests go through an update, a way back, and a restore with the programs that CI built (116). How
servers are hosted stays the operator's concern, so there are no templates for particular hosts.
*(III, IV, XVIII)*

Before an update, the guide has the operator run `whisper validate` of the new program on the site:
it reports extensions that the new version does not load (AD-184).

The page also gives advice on where a server runs well: the index on a fast local disk, as a network
drive that fails can end the program; enough open files; a site directory that outlives a container;
and no automatic certificate on several servers behind one load balancer, where the balancer should
encrypt instead. It is advice, not a rule about where data may be (AD-174).

### 77. Configuration versioning and migration

**Status:** Planned

Upgrade a site's configuration to a newer version of its format, which `schema` names, with `whisper
config upgrade` and from the admin client, as a change that the administrator reviews and commits. A
program reads the format before its own too, and says that an upgrade is due, so that a server can
be updated first and the file later. *(X, XI)*

### 110. A host interface that lasts

**Status:** Planned

The host interface becomes version 1.0 with the first public launch, and from then on only grows
(AD-184). What was learned from the preview (106) is put right before that, as mistakes stay for
long afterwards. A part that is outdated keeps working, and `whisper extension build` tells the
author what to use in its place. `whisper validate` warns of extensions that need a version of the
interface, or use a part of it, that is going out. A set of plugins and themes that were built for
1.0 is kept as packages, and a test loads and runs them in every later version, as a merge gate. The
guide states the promise, and what counts as a break. *(IX, XVI)*

### 87. Trial on a small server

**Status:** Planned

One measured trial, not a CI job: a production and a staging server side by side on one small Linux
machine, with visitors, swaps, a full disk, and a restore. A limit gets a setting only if the
trial shows that one is missing. Guide pages say how to give each server its share of a machine
with systemd or containers, and how to keep staging apart: its own folders, users, secrets, and
service accounts, and a real barrier, as keeping search engines out keeps nobody out.

Another guide page says how to limit what an attacker gets who takes over the server: a user of its
own, no crash dumps, a system that it can only read but for its own folders, a Git token for this one
repository that can only read, a key file rather than the variable, and what to replace after a
break-in. *(IX, XIII)*

Before the launch, a person also goes through the five checks of the default theme's accessibility
that no program can do (32).

### 107. Evidence before the launch

**Status:** Planned

What is said about WhisperCMS in public is backed by what others can check.

- **Speed.** A comparison that anybody can repeat, with WordPress and a cache, Ghost, EmDash, and a
  static site, made after compression (104). The results are published also where WhisperCMS is
  slower.
- **Safety.** An audit by somebody from outside, of the check of templates, the sandbox, the web
  server, the check of commits, and the online area with its sign-in. What is found is fixed before
  the launch, and the report is published. If it has to be smaller, it covers the sandbox and the
  check of commits, and it is said in public what was not looked at.
- **Use.** WhisperCMS is called "not ready for production" until at least three sites that are not
  ours have run for 60 days without a serious problem.

Targets for the times of the preview (106) are set only once they were measured. *(VII, IX)*

---

## After the first public launch — phones, tablets, and more of the app

### 41. Mobile build and test pipeline

**Status:** Planned

Run the test suites of every crate used by admin clients on Android, iOS, and iPadOS in CI, on
devices, emulators, or simulators, and merge any coverage of platform-specific code into the
workspace coverage gate. Until this feature, those crates only build for the mobile targets (02).
Confirm that coverage can be collected for mobile platform-specific code, or record how the gap is
closed (R-24). *(XVII, XVIII)*

### 43. Admin client on mobile

**Status:** Planned

Bring the admin client to Android, iOS, and iPadOS with the same local-first workflow, adapting
layouts to touch and small screens, and with all that the desktop app can do by then. Its interface
is chosen by trial as in feature 100. Every later admin feature ships on all six platforms. *(XII,
XVIII)*

The goal is the full preview with our own interpreter, as on desktop systems. Early in this feature,
a small test version asks Apple and Google whether their stores permit it (R-23). Where one refuses,
the app leaves the sandbox out, and the exact preview opens in the browser from a preview server
(48). New extensions are installed on a desktop system at first.

### 49. Environment promotion

**Status:** Planned

Promote changes from preview to staging to production along the environment branches mapped in
site configuration, with a summary of what each promotion publishes. *(X, XII)*

### 53. Plugins and agents in the admin client

**Status:** Planned

Let extensions contribute settings pages of their own, beyond the form of feature 52, and forms and
actions to the admin client through declarative UI descriptors that the host renders, using
translatable strings from the SDK. They can prepare changes to content and configuration, which the
app checks and shows among the administrator's own changes, with their origin. Nothing of it is kept
before the administrator commits it (V.5). What a plugin keeps on a server is administered in the
online area (63). *(V, IX, XII)*

---

## Phase 5 — Automation and Agents

### 66. Scheduled system events

**Status:** Planned

Emit time-based system events that extensions can subscribe to outside the request path, on a
server. Use cases include digests, cleanup, and reindexing. What they set off is an automation (58).
Events run under budgets and are traced. This covers what WP-Cron does, without being triggered by
visitor requests. With several servers, each emits them (AD-174), and the guide tells authors of
plugins what that means. *(VI, XI)*

### 67. Agent runtime

**Status:** Planned

Host agentic extensions: agents are declared in manifests and run as tasks outside the request path,
with execution budgets and full traces. They run in the admin client first, where they prepare
changes that the administrator reviews and commits (53). On a server they come second, and change
only operational data that an approved automation names (58), for example to sort out spam. With
several servers, which of them run agents is the operator's to arrange (AD-174). *(V, VI)*

### 68. Model gateway

**Status:** Planned

Give agents model access only through `adapter-models` behind the model gateway, with per-agent
capability grants, model-usage budgets, and credentials the extensions never see. Switches on the
acceptance suite that runs with all model access disabled. *(V, VI)*

### 69. Agent work review

**Status:** Planned

Show what agents prepared in the admin client, with the agent's trace: trigger, model interactions,
reasoning, tokens used, and diff. Show in the online area what agents did with operational data.
*(V)*

---

## Phase 6 — Ecosystem and Operations

### 72. Content export

**Status:** Planned

Export site content in portable formats: WXR and plain files.

### 73. Static snapshot

**Status:** Planned

Produce a static HTML snapshot of the site for archival or static hosting.

### 74. Headless read API

**Status:** Planned

Serve published content as read-only JSON, with filtering, pagination, and taxonomy queries. This
is the equivalent of the read side of the WordPress REST API. It has no write endpoints. *(XII)*

### 75. Embeds

**Status:** Planned

Resolve external embeds (oEmbed providers such as video and social posts) through an extension in
the admin client (53), whose results the administrator commits with the content. Pages never fetch
remote embed data while serving a request. *(VI)*

### 76. Site health and diagnostics

**Status:** Planned

Show health checks for configuration, repository integrity, index freshness, operational-store
backup status, quarantined extensions, refused commits, pending configuration swaps, and budget
overruns. `whisper health` (85) shows the state of a server on its machine; the admin client shows
what can be checked in the repository, as it reaches servers only through Git (XII.1). This is the
equivalent of WordPress Site Health.

### 78. Updates

**Status:** Planned

Detect and apply updates to extensions (and notify about core releases) from the admin client. An
update's publisher signature is verified, it shows its capability and configuration changes, it is
applied only after confirmation and a commit, and it can be rolled back through Git.

A version is offered only once it is 48 hours old, so that a hijacked one may be noticed first. An
administrator can change that time, and can take an urgent repair at once.

### 79. Extension marketplace

**Status:** Planned

Let administrators discover extensions through one or more optional registries. Search, extension
details, and capability summaries appear before installation.

### 80. Multiple sites per server

**Status:** Planned

Serve several independent sites from one server process, each with its own repository, content
index, operational store, extensions, and policies. Sites are strictly isolated from each other.
Cross-site orchestration is out of scope.

---

## WordPress parity matrix

| WordPress capability | WhisperCMS |
| -------------------- | ---------- |
| Posts, pages, sticky posts, excerpts, featured images | 09, 11 |
| Categories, tags, custom taxonomies | 12 |
| Custom post types, custom fields | 13 |
| Permalinks, slug redirects | 14, 15 |
| Themes, template hierarchy | 23, 25, 32 |
| Child themes | 33 |
| Customizer, theme options | 29, 54 |
| Menus | 34 |
| Widgets, sidebars | 35 |
| Shortcodes, blocks, patterns | 36 |
| Plugins, actions, and filters | 20, 21, 22, 26 |
| Action hooks of core, including `shutdown` at the end of each request | 22 |
| Hook priorities | 22 (the order of full names), 26 (an order set by the administrator) |
| Custom hooks that plugins define for each other | 81 |
| Removing another plugin's hooks (`remove_action`) | **Not provided.** One extension cannot change another (IX); the administrator removes it or withdraws its grant |
| Plugin REST routes, webhooks | 27 |
| HTTP API for plugins (`wp_remote_*`) | 28 |
| Plugin data (options, custom tables) | 29, 60 |
| Plugin and theme integrity | 20, 78 (signed packages) |
| Settings API, plugin options | 29, 52, 53 |
| Plugin admin pages | 52 and 53 for settings, 63 for the data that a plugin keeps on the server |
| Media library | 37, 51 (storage and delivery by media-provider plugins) |
| Search | 30 |
| RSS/Atom feeds, sitemaps, robots.txt | 31, 38 |
| Drafts, scheduled posts, private posts | 11 |
| Pending review, editorial workflow | Git branches and promotion (49), with roles from 05 and 95 |
| Password-protected posts | **Not provided in core.** Extension, using 27 (visitor identity is out of core scope) |
| Revisions | 50 |
| Preview | 48 |
| Users and roles (admin) | 05, 56 |
| General, reading, and permalink settings | 55 |
| Discussion settings | Settings of the comments plugin (62) |
| Author names, descriptions, and pictures | 98 |
| Admin languages, right-to-left layouts | 44 |
| Accessibility | 32, 42 (WCAG 2.2 AA) |
| Comments and moderation | Extension provided by WhisperCMS (62), using 60, 61, 63 |
| Privacy export and erase | 64 |
| WP-Cron | 66 |
| WP-CLI | The `whisper` command line (01), extended by each feature |
| Import and export | 70–73, 111, 112 |
| REST API (read) | 74 |
| oEmbed | 75 |
| Site Health | 76 |
| Plugin and theme updates | 52, 78 |
| Automatic background updates | **Not provided.** Every update is reviewed and confirmed (XII) |
| Plugin and theme directory | 79 |
| Multisite (isolated sites) | 80 |
| Scale-out, high availability | The operator's concern, with tools of their choice; 65 is the guide |
| AI features (via plugins) | 67–69; AI tools from outside work through Git (105) |
| SEO plugins | Extension provided by WhisperCMS for descriptions and link previews (108); more by others, using 26, 29, 38 |
| Contact forms | Extension provided by WhisperCMS (109), using 60, 61, 63 |
| Email (`wp_mail`) | Extension, using 28, 66 |
| E-commerce, membership | Extension, using 60, 61, 103 (out of core scope) |
| Multilingual plugins | Extension, using 13, 29 (core is locale-neutral) |
| Image resizing, thumbnails | Extension (media provider), using 37 |
| Analytics | External integration (out of core scope) |
| Page builders, visual block editor | Extension admin UI, using 36, 53 (live editors are out of core scope) |
| REST API writes, XML-RPC, application passwords | **Not provided.** Administration is local-first through Git (XII); other programs publish through Git too (105) |
| Plugins that create posts by themselves | **Not on a server.** In the admin client (53), by a program outside (105), or as pages of the plugin's own data (103) |
| Visitor registration and login | **Not provided in core.** An extension can integrate an identity provider |
| Installing plugins at runtime, uploading PHP | **Not provided.** Extensions load only at startup, from Git (IX, XI) |
| Pingbacks and trackbacks | **Not provided in core.** Possible as an extension, using 27, 60 |
| Network admin (cross-site management) | **Not provided.** Out of core scope |

## Open decisions to resolve during specification

No point is open. How the admin client is shown is decided by trial (100, 43).

Earlier open points are decided and recorded in the constitution and in arc42 section 09: servers
hold the operational store and never write to Git (57, 58); agents run in admin clients first (67);
how a site runs on several servers is the operator's concern (65); what visitors send stays out of
Git (60–64); media is handled by media-provider extensions (37, 51); content changes are applied
live while configuration changes use a blue-green swap (39, 40); and servers verify commit signers
before serving (08).