# 12 Glossary
**Purpose:**
This glossary defines important terms and concepts used throughout WhisperCMS architecture, ensuring consistency and clarity for all contributors.

## 12.1 Core Concepts

| Term | Definition |
| ---- | ---------- |
| **WhisperCMS** | A modern, Rust-based content management engine designed with a *Safety → Performance → UX → DX* priority model. Its goal is to be the safest and fastest CMS by enforcing strong boundaries and deterministic behavior. |
| **Content Engine** | The foundational runtime that models, stores, and publishes structured content. It is not a framework or page builder but a composable architecture for content-driven systems. |
| **Core (Kernel)** | The trusted, pure part of WhisperCMS: domain, application services, and the event bus rules, reaching everything else through ports. Runtime services such as the extension host are adapters. The core contains no agents of its own. |
| **Zero-Cost Abstractions** | A design rule stating that abstractions are only acceptable if they add negligible runtime, memory, or security cost compared to a direct implementation. |
| **Priority Model** | The guiding hierarchy for all design decisions: **1) Safety → 2) Performance → 3) User Experience → 4) Developer Experience**. No lower priority may override a higher one. |
| **Clean Architecture** | WhisperCMS's layering: concentric circles of crates (`domain`, `application`, adapters, binaries) whose source-code dependencies point inward only. |
| **Hexagonal Architecture** | Also known as Ports & Adapters; inner layers define port traits and outer layers implement them. WhisperCMS applies it at the boundaries of its Clean Architecture. |
| **Port** | A trait defined in `application` describing what a use case needs from the outside world, e.g. `SiteRepository`, `IndexStore`, `Sandbox`, `Metrics`. |
| **Composition Root** | A binary crate — the only place where concrete adapters are chosen and wired together. |
| **Domain Layer** | The inner layer defining core business rules, content models, and policies, independent of delivery or infrastructure. |
| **Adapter Layer** | Interfaces connecting the domain to the outside world — includes web routes, CLI commands, plugins, and admin client UI interactions. Each external concern has its own adapter crate. |
| **Runtime Adapter** | An adapter crate implementing application ports for a stateful runtime service: the extension host, the template engine, or the agent runtime. |
| **Infrastructure Layer** | Provides persistence, network, filesystem, and runtime integrations (e.g., Git, embedded data stores, the WebAssembly runtime). |

## 12.2 Persistence and Data Terms

| Term | Definition |
| ---- | ---------- |
| **Git Repository** | Canonical system-of-record storing configuration, content, and extensions. Provides audit trails, branching, and rollback. |
| **Data Store** | An embedded store outside Git (never a separately operated database service), classified as derived or authoritative and owned by one adapter crate. Its engine is chosen per store. |
| **Derived Store** | A data store fully rebuildable from Git; a disposable cache that is never backed up. |
| **Authoritative Store** | A data store holding data that cannot be rebuilt from Git; backed up, with tested restores. |
| **Content Index** | The derived store a runtime builds from the Git repository for queries and search. A `rebuild-index` command recreates it at any time. |
| **Indexed Item** | A post or page in the content index, with its body, as checked from the commit the index was built from. |
| **Index Schema Version** | The version of the content index's layout, recorded in each index; an index of another version must be rebuilt, never migrated. |
| **Index Snapshot** | The answers of every query of a content index, used to decide that two indexes are equivalent. |
| **Operational Store** | The authoritative store of the site, held by servers, for change proposals, decisions, the audit log, visitor personal data, and operational settings. |
| **Extension Data Store** | The authoritative store for host-provided per-extension data. Extensions write to it only through change proposals decided by policy. |
| **Visitor Personal Data** | Names, email addresses, and IP addresses of site visitors. Held only in the operational store and never committed to Git. |
| **Data of the Site, Data of One Server** | The two owners that data in an authoritative store can have. Servers may share the first, if the operator arranges it; the second says what one server did or holds, and is never shared (AD-175). |
| **Pseudonymous Identifier** | An identifier that stands in for a visitor in Git; resolvable to personal data only through the operational store, so erasure needs no history rewrite. |
| **Content Item** | A post, a page, or an item of a content type: a Markdown file under `content/posts/`, `content/pages/`, or `content/<type slug>/` whose front matter is valid for its kind (AD-050, AD-054). |
| **Content Type** | A kind of content a site declares in `site.toml`, such as `recipes`, named by its slug, which is also its folder; posts and pages are content types too (AD-054). |
| **Kind** | What an item is: a post, a page, or an item of a declared type. It is part of the item's identity. |
| **Shape** | How a kind's items are arranged: dated, as posts are, newest first and possibly sticky, or hierarchical, as pages are, with parents (AD-054). |
| **Custom Field** | A typed field a kind declares in `site.toml`, whose value an item gives under `fields` in its front matter, checked against the field's rules. |
| **Queryable Field** | A custom field declared `queryable`, which the index holds by value so items can be found and sorted by it (AD-055). |
| **Permalink** | The public address of an item, archive, or listing, from the site's permalink settings (AD-056). |
| **Structure** | A pattern of tokens and words, such as `/{year}/{month}/{slug}/`, from which an item's address is computed. |
| **Canonical Address** | The one way an address is written: percent-encoded, in composed form, with a trailing `/`. A request written otherwise is redirected to it. |
| **Front Page** | What is at the home address: the latest posts, or the page that `[front_page]` names (AD-130). |
| **Posts Page** | The page at whose address the latest posts are when another page is at the front, with its title and text above them (AD-130). |
| **Address Key** | An address folded to lowercase composed form, by which addresses are compared and stored (AD-056). |
| **Archive Base** | The first segment of a term, author, or date archive's address, such as `category`; an item may not take it (AD-057). |
| **Listing** | The items of one kind, newest first or depth first; the posts' listing is the home address. |
| **Numbered Page** | One page of `per_page` items of an archive or listing, at `…/page/<n>/`. |
| **Resolution** | What a request names at a moment: found, a redirect to its canonical or present address or to a declared one, or not found. |
| **Declared Redirect** | A redirect in `site.toml`, from one address or everything below it, to a path on the site or an `https://` address (AD-059). |
| **Automatic Redirect** | A redirect from a former address to the present one of the item, term archive, or listing that had it (AD-058). |
| **Former Address** | An address visitors could see in an earlier commit that no longer names the same item, archive, or listing. |
| **Holder** | What had a former address, with the commit since which it has another (AD-058). |
| **Content Link** | A link in a body written as the path of another item's file, resolved to the item's address when rendered (AD-061). |
| **Permitted HTML** | The elements and attributes content may hold: the built-in list and what `[html]` in `site.toml` adds (AD-062). |
| **Sanitizer** | The last step of rendering, which keeps only permitted HTML, on the tree a browser would build (AD-060). |
| **Anchor** | The `id` of a heading, made from its text, to which a link with `#` leads. |
| **Outline** | An item's headings in order, each with its level, text, and anchor. |
| **Field Query** | Up to 8 conditions on a kind's queryable fields, each equal to a value, a list containing a value, or a range, with an optional sort by one of them (AD-055). |
| **Content Identity** | An item's kind and its path in its kind's folder without `.md`, such as the post `2026/hello`. Paths are compared in Unicode composed form. |
| **Front Matter** | The fields at the start of a content file, in TOML between `+++` lines or YAML between `---` lines. The rest of the file is the body. |
| **Publishing Status** | Whether and when visitors see a post or page: `draft` (never), `published` or `scheduled` (from its date), or `private` (only signed-in admins) (AD-052). |
| **Visible From** | The moment from which visitors see an item, from its status, its date, and the pages above it: always, from an instant, or never (AD-052). |
| **Moment** | The instant a visitor query is answered for. It is always given to the code that decides, never read inside it, so one commit and one moment always give the same answers. |
| **Sticky Post** | A post marked `sticky`, shown before the others in the main listing of the latest posts while it is visible. |
| **Next Change** | The first instant after a moment at which an item becomes visible; until then, every visitor answer stays the same. |
| **Content Set** | The items of a site that fit together: unique slugs and paths, known authors, and a page hierarchy without loops, at most 10 levels deep. |
| **Taxonomy** | A way to classify posts or pages: the built-in hierarchical `categories` and flat `tags`, or one a site declares in `site.toml`. Its slug is the front-matter field that lists an item's terms (AD-053). |
| **Term** | One class of a taxonomy, such as the category `guides/rust` or the tag `release`, with a name and an optional description, defined in `content/taxonomies/<taxonomy>.toml`. |
| **Term Path** | A term's slugs from the top of its taxonomy, separated by `/`; it identifies the term within its taxonomy. |
| **Assignment** | An item's listing of a term in its front matter; a term holds the items assigned to it or to a term below it. |
| **Archive** | The visible items holding a term at a moment: posts newest first, pages by path. |
| **Default Category** | The category, named by `site.default_category`, that a post listing no category is filed under. |
| **Media Reference** | What content names as a medium: a file in `media/`, a medium of a library, or an `https://` address (AD-149). |
| **Medium** | A picture, a sound, a video, or another file that content shows or offers, with its text, caption, or name. |
| **Library** | A place outside the site where media are kept, such as a photo service, under a name that the site chooses: `library:photos/…` (AD-149). |
| **Media Provider** | A plugin that declares how the names of media with a service become addresses (AD-150). |
| **Variant** | A picture in another width, which a service offers, so that a small screen loads fewer bytes. |
| **Decorative** | Said of a picture that tells a reader nothing and therefore has no text (AD-151). |
| **Sitemap** | The files at `/sitemap.xml` that list the address of everything that visitors can read, for search engines (AD-153). |
| **Public Environment** | The one environment of a site that search engines may list (AD-154). |
| **Canonical Address** | The one complete address of a page, by which search engines know it, whatever address led there. |
| **Filter of the Sitemap** | A function of a theme or a plugin that is asked about each entry before the sitemap is written, and that can add addresses (AD-155). |
| **System-of-Record** | The authoritative data source. For content, configuration, and extension state it is always Git, and changes are durable only once committed. Operational data that cannot live in Git is held in the authoritative operational store. |
| **Commit** | A verifiable change recorded in Git that captures a snapshot of content and configuration state. |
| **Branch** | A named timeline of commits (e.g., *main*, *staging*, *preview*) representing different environments or lifecycles. |
| **Environment Branch** | The branch `site.toml`'s `[environments]` maps an environment to, such as `production = "main"`; what that environment serves. |
| **Fast-Forward** | Moving a branch to a commit whose history contains the branch's current commit. Pulls only fast-forward, so a rewritten remote history is refused. |
| **Working-Copy Record** | `.git/whisper/checkout`, written before WhisperCMS changes any file of the working copy and removed after; if it remains, the update was interrupted and the next pull finishes it. |
| **Review Branch** | A dedicated branch in the site repository, never served, on which servers push pending change proposals (without visitor personal data) and administrators commit their approve or reject decisions. |
| **Commit Signer Verification** | The server check, before serving a commit, that every new commit is validly signed and that its signer is authorized by policy for the paths it changes. |
| **Trusted Commit** | The commit the operator names in an instance's settings. It and its history are trusted; every later commit is verified. |
| **Verified Record** | The instance's own note, inside `.git`, of the last verified commit of each environment branch. |
| **Blue-Green Swap** | Applying a commit that changes configuration, extensions, or policies by making a second instance of the site in the running server and exchanging it for the present one once it is ready (AD-167). Content-only commits are taken up by the present instance instead. |
| **Configuration Files** | Human-readable files defining instance behavior and extension state: local instance settings and the site configuration. |
| **Site Configuration** | `site.toml` at the root of the site repository: the site's title, description, base address, time zone, and environments. Versioned in Git and shared by every instance of the site. |
| **Site Time Zone** | `site.time_zone`, an IANA name such as `Europe/Paris`: the rules by which dates, which are stored in UTC, are shown as local time (AD-114). |
| **Local Instance Settings** | A TOML file belonging to one machine that names the site directory and, optionally, the remote repository. Never committed; found through `--settings`, `WHISPER_SETTINGS`, or the platform's default location. |
| **Site Directory** | The directory an instance works in for one site; the site repository is its `repository/` subdirectory. |
| **Configuration Fingerprint** | A SHA-256 hash of a canonical encoding of the site configuration's values, written `sha256:<hex>`. Formatting and comments never change it, so instances can show they run the same configuration. |

## 12.3 Execution and Runtime Concepts

| Term | Definition |
| ---- | ---------- |
| **Server Runtime** | The deployed instance that hosts the ingress controller, web server, and extension sandboxes to serve public content. |
| **Admin Client Runtime** | The native admin application on macOS, Windows, Linux, Android, iOS, or iPadOS for local-first authoring, configuration, change-proposal review, and publishing via Git. |
| **CLI** | Command-line interface for administration, initialization, and maintenance tasks. |
| **Ingress Controller** | Edge layer validating HTTP requests before they reach the web server; enforces rate limits, allowed methods, and safety checks. Nothing else can make a request that the web server answers (AD-068). |
| **Visitor** | For limits, an IPv4 address or a 64-bit network of IPv6 that requests come from (AD-069). |
| **Allowance** | What one visitor may still ask for: full after a rest, less with each request, and refilled steadily (AD-069). |
| **Trusted Proxy** | A machine whose `X-Forwarded-For` says who the visitor is, named in `server.trusted_proxies` (AD-069). |
| **Way of Serving** | Who a server answers and who encrypts: this machine only, one's own certificate, an automatic certificate, or behind a proxy (AD-070). |
| **Automatic Certificate** | A certificate that the server obtains from a certificate authority and renews by itself (AD-072). |
| **Certificate Authority** | Who confirms that a host name leads to a server, by default Let's Encrypt (AD-072). |
| **Proof** | What the server shows on its own ports so that the authority sees that a host name leads to it. |
| **Additional Host** | Another host name that leads to the site, and whose visitors are sent to its base address. |
| **Web Server** | HTTP server routing page requests to Theme handlers and endpoint routes to Plugins, and triggering event dispatch to Plugins. |
| **Startup Flow** | Deterministic initialization sequence: read local instance settings → open or clone the Git repository and verify commit signers → validate site configuration and policy → check and try the extensions → open the content index, or rebuild it → register the extensions → start the web server. |
| **Delivery Flow** | Request-handling lifecycle: ingress validation → resolution to a page kind → plugin events → the theme's handler → template rendering → response streaming. |
| **Request/Response Cycle** | The response-time-sensitive handling of a single visitor request, from ingress to the completed response. No page request performs or waits for a model interaction. |
| **Request Path** | The code that executes within the request/response cycle, including the plugin and theme handlers invoked for a request. |
| **Sandbox** | Isolated execution context for untrusted plugin or theme code, provided by WebAssembly. |
| **WebAssembly (WASM)** | A portable binary format executed in a sandbox with isolated memory and no ambient access to the host. WhisperCMS uses it to isolate all extension code. |
| **WebAssembly Module** | The compiled unit containing an extension's executable logic. |
| **Host Interface** | What the core offers to extension modules across the sandbox boundary: functions, each available only with the corresponding capability. It has a semantic version of its own, which grows with each addition ([docs/guide/extensions.md](../guide/extensions.md) names today's), and each manifest says which versions its extension works with. |
| **Execution Budget** | Host-enforced limits on the memory and execution time of an extension invocation. The handlers of a request share one budget of 40 million units and 50 ms of processor time (AD-081). By the clock there is only a limit of 1 s, which is nobody's failure (AD-158). |

## 12.4 Extensions and Event System

| Term | Definition |
| ---- | ---------- |
| **Extension** | External module extending or modifying system behavior — either a Plugin (behavior) or Theme (presentation). Delivered as a publisher-signed package containing a WebAssembly module and a manifest. |
| **Plugin** | An extension that changes behavior by answering structured events with response proposals, and that may declare endpoint routes of its own. Plugins do not write page responses or modify presentation. |
| **Theme** | An extension that owns the site's page routes, request handling (including form submissions), and presentation. It may turn validated visitor input into change proposals but never writes directly. |
| **Active Theme** | The one theme that `site.theme` names. It shows the site; other installed themes are checked and never run. |
| **Page Kind** | What the host found at an address: `home`, `post`, `page`, an item or the listing of a declared type, an archive, or *not found* (AD-091). |
| **Route** | A line of a theme's manifest that binds a handler to a page kind or to an address of the theme's own, such as `GET post` or `GET /projects/{name}/`. |
| **Lookup** | A question of a theme's handler for more published content, answered for the request's moment, under the capability `read-content` (AD-093). |
| **Asset** | A file in a theme's `assets/`, served at `/assets/` as it was signed (AD-095). |
| **Built-in Pages** | WhisperCMS's own plain pages, which show the content when the active theme gives no page or there is none (AD-096). |
| **Template** | A file of a theme in `templates/`, HTML with places for values, named by its path without `.html`, such as `parts/nav` (AD-084). |
| **Template Language** | The language of a theme's templates, which its manifest names in `template_language` and the host renders; this version has `jinja`. |
| **Context** | The values a template is rendered with: text, numbers, true or false, lists, fields, and cleaned HTML. |
| **Layout** | A template with blocks that other templates build on with `{% extends %}`, such as the page around every post. |
| **Block** | A named part of a layout that a template fills, `{% block name %}`. |
| **Partial** | A template that others include, such as a menu, `{% include "parts/nav" %}`. |
| **Escaper** | What makes a value safe for its place in HTML: entities in text and attributes, a scheme check and percent-encoding in addresses (AD-085). |
| **Template Guard** | The host's check of every template before the engine compiles it: it refuses what is not listed, and gives each output the escaper of its place. |
| **Endpoint** | An address at which a plugin itself answers, declared in `endpoints` of its manifest, for example for a webhook, a callback, or a calendar; also *endpoint route*. It is below `/_whisper/plugins/`, registered at startup, and needs `serve-endpoints` (AD-105). |
| **Caller** | Whoever sends a request to an endpoint: a service, a program, or a script. It is no identity of WhisperCMS. |
| **Message** | The body of a `POST` to an endpoint. It is read in full before the plugin runs (AD-106), and can come twice. |
| **Service** | A host outside WhisperCMS that a plugin calls, declared in `services` of its manifest and granted by the policy (AD-109). It may be or use a model (AD-112). |
| **Setting** | What an extension lets a site choose, declared in `settings` of its manifest with a type and rules, and read by the extension as a checked value (AD-115, AD-116). |
| **Settings File** | A file below `settings/<publisher>/<name>/` of the site's repository with values for one extension: `settings.toml` for every environment, `settings.<environment>.toml` for what differs in one (AD-115). |
| **Search** | What a visitor types to find items, and the page that shows what was found, at `/search/` unless the site says otherwise. |
| **Stem** | What forms of one word share by the published rules of a language: `boat` and `boats` have one (AD-120). |
| **Common Word** | A word such as `the` that a search in the site's language leaves out, unless it is in quotes or there is no other. |
| **Feed** | A file in RSS or Atom with the newest items of a page that lists some, which programs read again and again to tell what is new, at `…/feed/` and `…/feed/atom/` unless the site says otherwise (AD-124). |
| **Entry** | One item in a feed, with its title, address, date, and text or summary. |
| **Reader** | A program that subscribes to feeds, such as a feed reader or a podcast app; also who uses it. |
| **Identity (of an entry)** | What a reader knows an entry by, a UUID made of the site's host and the item's file (AD-125). It is no identity of the policy. |
| **Built-In Feed** | The feed that WhisperCMS makes itself: when the theme has no route for feeds, and when the theme's feed fails (AD-126). |
| **Call** | What a plugin sends to a service, made by WhisperCMS after the handler that hands it over. It can take several attempts, be lost, and arrive twice. |
| **Outcome** | What came of a call: an answer, or the kind of its failure. The plugin is told in the phase of that name. |
| **Proof** | What shows that a message comes from who has the shared secret: a signature of the message, or a token in a header. WhisperCMS checks it (AD-107). |
| **Extension Host** | The runtime adapter managing package verification, sandbox lifecycle, capability enforcement, host services, and communication with extensions. |
| **Capability** | The right to use one part of what the host interface offers (e.g., writing to the log or calling external services, and later extension data storage or model access; [5.5](05_building_block_view.md#capability-manifests) lists them). An extension has it only if its manifest requests it and the policy grants it (AD-079). |
| **Grant** | What the policy of a site gives an extension, by its full name, in a file of the kind `grants`. |
| **Invocation** | One call of an extension by the host, in a new instance, with limits on work, time, and memory. |
| **Quarantine** | The time in which an extension that failed repeatedly is not invoked; it ends with a trial that succeeds (AD-080). |
| **Outbound Network Service** | The capability-gated host service through which extensions make outbound requests: time-bounded, circuit-broken, outside the request path unless explicitly granted with a strict time budget. A grant is honored whatever the service is; it is no way to the model gateway. |
| **Extension Package** | A folder with everything an extension consists of: manifest, module, a theme's templates and assets, the list of the files with their SHA-256, and the signature over that list (AD-074). |
| **Package Fingerprint** | The SHA-256 of a package's list of files, written `sha256:<hex>`. It identifies the package with all its contents. |
| **Package Signature** | The publisher's signature over an extension package's list of files, verified on install and on every load; an unsigned or mismatched package is not loaded. |
| **Package Folder** | The folder that `whisper extension build` writes a plugin's package to, `package/` in its project by default: `extension.toml` and `module.wasm`, and, once sealed and signed, the list of files and the signature. It belongs to the build, which removes a seal that no longer matches (AD-088). |
| **Publisher** | Who makes and signs extensions. Their name begins the names of their extensions, `publisher/name`, and the policy of a site says which publishers it trusts, with their keys (AD-075). |
| **Default Theme** | `whispercms/default`: the theme that comes with WhisperCMS and that a new site is shown with. It is built from the starter of themes and signed by the project (AD-132). |
| **Child Theme** | A theme without code that names another one, its **parent**, and has only the templates, assets, and values of settings that differ (AD-136). |
| **Resolved Theme** | What a child theme and its parent are together, made once when a server starts (AD-135). |
| **Menu** | A named list of entries in a site's configuration, each with a label, a target, or entries below it (AD-138). |
| **Location** | A place where a theme can show a menu, declared in its manifest and assigned to a menu by the site, such as `primary` (AD-138). |
| **Region** | A place where a theme can show widgets, declared in its manifest and filled by the site, such as `sidebar` (AD-141). |
| **Widget** | A small block in a region: a kind of WhisperCMS, such as the newest posts, or one that a plugin offers. The owner places it (AD-141). |
| **Plain Form** | The HTML that WhisperCMS makes of a widget without its title (AD-142), or of a component from its declaration (AD-145), so that a theme can show what it does not know. |
| **Component** | A piece of a text that an author writes as a tag with values, such as a notice. A plugin declares it, the host checks and shows it, and a theme can give it a form of its own (AD-145). |
| **Inside** | What stands between the two tags of a component: Markdown that visitors always get (AD-146). |
| **Pattern** | A text in a file of its own, without an address, that several items show with `<use-pattern>` (AD-148). |
| **Template Hierarchy** | The names of templates that fit a page, from the most to the least specific, as WordPress has them. The host shows the page with the first that the theme has (AD-131). |
| **Offered Template** | A template that a theme lets authors choose for an item, such as `landing`. |
| **Manifest** | A metadata file describing an extension's type, version, required host interface, capabilities, event subscriptions, page or endpoint routes, and agents. |
| **Event** | Something that happens in WhisperCMS and that plugins may handle: `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, `system.stopping`, or `content.changed`, and, for themes too, `sitemap.entries` or `sitemap.additions`. Its data is canonical JSON (AD-082). |
| **Event Bus** | `EventBus` in `application`: takes each request through its phases and dispatches each event to its handlers, in order and within a budget; the extension host runs them. |
| **Event Type** | One of the standardized event categories: Request, Content, Response, or System. |
| **Subscription** | An event that an extension lists in `events` in its manifest. One to an event of requests is kept only with `observe-requests` (AD-083). `listens` has those to events of other plugins (AD-103). |
| **Plugin Event** | An event that a plugin declares in `emits`, with typed values, and sends to others through the host, such as `acme/shop:product.viewed`. It is handled after the current event, and its handlers can cause no other (AD-102). |
| **Emitter** | The plugin that declares an event and alone can emit it. What its handler leaves of its share pays for the handlers of the event (AD-104). |
| **Subscriber** | A plugin that handles an event. For a plugin event, it gets only the values that its manifest names (AD-103). |
| **Handler** | Extension code invoked by the host for an event (plugins) or a route (themes). For an event the host calls the export `whispercms_event`; with the SDK, a handler is an ordinary function of the author's that takes its event's data as a typed value, registered by event name with `plugin!` in Rust, or exported under its event's name in AssemblyScript. |
| **Phase** | One of the steps of a request, each once and in this order: observe, propose, answer, apply, finalize; *endpoint* in the place of *answer* for a request to an endpoint; and start, system, and outcome outside requests. Each allows some host calls (AD-081). |
| **Dispatch** | Running the handlers of one event, one after another, those that `site.plugin_order` names first and in its order, then the others in the order of their names (AD-101), each within its share of the budget. |
| **Response Proposal** | A suggestion a plugin makes for the response being served: a status, a redirect, a header, or an insertion. The host checks it when it is made, the theme accepts or discards it, and it never persists (AD-097). |
| **Insertion** | A response proposal that puts an entry of the head, HTML, or a script at one of four places of a page, or an element or HTML into a feed (AD-128), perhaps only under conditions (AD-097). |
| **Acceptance Rules** | The table `accepts` of a theme's manifest, which says what the theme refuses of plugins' response proposals (AD-098). |
| **Development Mode** | `whisper serve --development`: answers show in headers which plugins ran and what became of their proposals; with `--dry-run`, none is applied. |
| **Change Proposal** | A request to change content, configuration, or stored data, submitted to the core by extension code — a plugin, a theme handling visitor input, or an agent. The core validates and records it in the operational store, and the policy engine decides it. |
| **Approval Policy** | A declarative rule, versioned in Git and created or changed only by humans, by which the policy engine decides change proposals: apply automatically, require human approval, or reject. A change proposal that no policy covers requires human approval. Every decision is recorded with the policy or person that made it. |
| **SDK** | The extension SDK: the library and tools an author writes, tests, and packages a plugin with. The guest libraries are `whispercms` for Rust and `@whispercms/sdk` for AssemblyScript, with the same events and commands; the tools are `whisper extension new`, `build`, and `test` (AD-087). |
| **Harness** | `whisper extension test`: it runs a built plugin through the server's own package check, sandbox, invocation, and budgets, with the grants each test gives, and compares what happened with what is expected. Rust tests reach it through `whispercms-test` (AD-089). |
| **Test File** | A TOML file, the same for every language, that describes tests of a plugin without code: the grants, the events to send with their inputs, and the outcomes, lines, and denials expected. |
| **Starter** | The new, ready-to-build plugin project in Rust or AssemblyScript that `whisper extension new` writes: a handler that logs each request's path, and a test file that expects it. With `--kind theme`, the default theme under another name (AD-132). |

## 12.5 Agents and Models

| Term | Definition |
| ---- | ---------- |
| **Agent** | Extension logic that carries out a task by interacting with a model and then submitting change proposals. It has no write access of its own. |
| **Agentic Extension** | An extension whose manifest declares one or more agents. It is subject to the same isolation and capability rules as any other extension. |
| **Agent Task** | A single execution of an agent, run by the core outside the request/response cycle. |
| **Agent Runtime** | The runtime adapter that schedules and supervises agent tasks. |
| **Model** | An AI model an agent interacts with. External to the core and optional. |
| **Model Gateway** | The outbound adapter (`adapter-models`) that is the only route from an agent to a model. It applies capability, policy, credential, and usage controls and is not available on the request path. |
| **Model-Free Request Path** | The invariant that neither the core nor a handler of a page request performs or waits for a model interaction. A plugin's endpoint may wait for a service that an administrator granted it to wait for. |

## 12.6 Security and Policy Concepts

| Term | Definition |
| ---- | ---------- |
| **Policy Engine** | Outbound adapter providing declarative authorization evaluation (policy-as-code) and deciding every change proposal. |
| **Secrets Store** | An instance's encrypted, authoritative store of credentials, one file in `secrets/` in the site directory, never in Git. Each secret belongs to one environment, and only trusted readers read values. |
| **Protection Key** | The 256-bit key that seals the secrets store, kept apart from it in the platform's credential store, a key file, or the `WHISPER_SECRETS_KEY` variable. |
| **Key Check** | A SHA-256 hash of a fixed label and the protection key, kept in the secrets store's header, that tells a wrong key from an altered store. |
| **Trusted Reader** | One of the core components allowed to read a secret's value, such as the Git remote or the certificate keeper. [8.2](08_crosscutting_concepts.md#82-safety-and-isolation) lists them all. Extensions are never trusted readers. |
| **Policy** | A declarative rule controlling what identities can perform which actions under which conditions. |
| **Identity** | A verified actor — admin user, system process, or extension instance — written `admin:<name>`, `system:<name>`, or `extension:<publisher>/<name>`. |
| **Action Catalogue** | The list of privileged actions, each with its scope and the identity kinds that may ever be allowed it. |
| **Role** | A named set of grants, which may include other roles, held by identities. |
| **Grant** | Permission in a role to perform one action, optionally only on owned items and on some kinds and statuses. |
| **Decision** | The outcome of an authorization question: allowed or denied, why, the deciding rule, and the policy fingerprint. |
| **Signer Rule** | A rule in a `signers` policy file that lets the holders of roles, or named admins, change the paths matching its patterns. |
| **Policy Fingerprint** | A SHA-256 hash of the policy's canonical form, which comments, formatting, and order never change. |
| **Authorization** | The process of verifying whether an identity may perform an action, enforced by the policy engine. |
| **Ingress Boundary** | Network layer boundary that filters and validates all external requests. |
| **Extension Boundary** | Sandbox boundary ensuring no untrusted code escapes its declared capability scope. |

## 12.7 User and Workflow Concepts

| Term | Definition |
| ---- | ---------- |
| **Administrator** | Trusted user managing content, configuration, themes, plugins, and change proposals through an admin client. |
| **Site Visitor** | End-user accessing published web content from the server. |
| **Admin Console** | Admin client UI providing configuration, plugin management, theme control, and change-proposal review. It meets WCAG 2.2 AA and is localizable, including right-to-left layouts. |
| **Marketplace** | Optional external Git repository indexing publicly available extensions. |
| **Local-First** | Design approach prioritizing offline functionality with deferred Git synchronization. |
| **Preview Branch** | Temporary Git branch used to test configuration before publishing to main. |

## 12.8 Observability and Maintenance Terms

| Term | Definition |
| ---- | ---------- |
| **Tracing** | Structured logging and span tracking mechanism providing runtime observability. |
| **Span** | A timed unit of work recorded for performance or debugging analysis. |
| **Telemetry** | Aggregated metrics (requests, latency, extension duration, agent tasks) collected from tracing layers. |
| **Typed Error** | An error carrying its type and context, used for all error propagation. |
| **Circuit Breaker** | Mechanism that stops calls to a failing external dependency to prevent cascading failures. |
| **Audit Trail** | Historical record of all state changes via Git commits and logs. |

## 12.9 Architectural Boundaries

| Boundary | Description |
| -------- | ----------- |
| **Git Boundary** | Separates admin and server runtimes; all synchronization, including change-proposal review, occurs through Git commits, never direct API calls. |
| **Ingress Boundary** | Separates external HTTP world from the trusted server runtime. |
| **Extension Boundary** | Isolates untrusted plugin and theme execution in WebAssembly sandboxes. |
| **Model Boundary** | Separates models from the system; crossed by agent tasks only through the model gateway, and by plugins only as calls to a granted service. |
| **Admin Client Boundary** | Enforces separation between the admin UI and the trusted backend. |
| **Secret Boundary** | Restricts sensitive data (keys, tokens) to trusted components only. |

## 12.10 Engineering Practice Terms

| Term | Definition |
| ---- | ---------- |
| **Safe Rust** | Rust without `unsafe`. Required everywhere except reviewed, allowlisted crates; never relaxed in `domain` or `application`. |
| **Miri** | An interpreter that detects undefined behavior in Rust; used to test allowlisted `unsafe` code. |
| **Static Dispatch** | Resolving trait calls at compile time through generics. The default; `dyn` is used only where it is impossible. |
| **Functional Core, Imperative Shell** | Pure, immutable domain and application logic, with side effects confined to adapters. |
| **Total Function** | A function defined for every value of its input types; failure is returned as `Result` or `Option`, never as a panic. |
| **Contract** | A public trait or public function signature together with its documented behavior; for binaries, their external interfaces: CLI, HTTP, and an admin client's bridge commands and UI behavior. |
| **Contract Test** | A test that exercises code only through contracts, so it keeps passing when the implementation changes but the contract holds. |
| **Conformance Suite** | A reusable set of contract tests for a port; every implementation of that port, including fakes, must pass it. |
| **Engineering Standards** | `docs/contributing/engineering-standards.md`: the tools, lints, configuration, and CI that enforce the constitution (AD-040). |
| **Fake** | A test double that implements a port trait and honors its contract. |
| **Test Kit** | The `testkit` crate: port fakes and conformance suites, used by other crates only as a dev-dependency (AD-035). |
| **Coverage** | The share of lines, regions, and functions executed by tests. Must be 100 %, reached only through contract tests, with no exclusions. |
| **Benchmark** | A program that does the work of one hot path a fixed number of times and checks its result, so that its cost can be compared between commits. |
| **State Fingerprint** | What `whisper serve` reports of the state it serves: a hash of the environment, the commit, the configuration, the policy, the loaded extensions, and the content of the index. Servers with the same one give the same answers at the same moment (AD-064). |
| **Served Commit** | The verified commit that a server answers from at the moment: the one it started on, or a later one that it took up. Each request is answered from one (AD-064, AD-161). |
| **Taking Up** | What a running server does with a new verified commit that changes only content: it brings the index to it and exchanges the state that it serves (AD-160, AD-161). |
| **Notice** | A message by which the host of the repository says that something was pushed. It proves who sent it, and makes the server fetch; nothing else in it is read (AD-162). Not to be confused with the notices of `whisper validate`. |
| **Validity** | The interval in which rendered content stays the same: between two changes of what visitors see of the item or of those it links to (AD-066). |
| **Health Address** | `/_whisper/health`, which says whether the server accepts requests. |
| **Cost** | The number of instructions a round of a benchmark takes in a release build, counted by Valgrind (AD-063). |
| **Regression** | A benchmark that costs more than its tolerance over the commit a change starts from; it needs an explanation in `benchmark-explanations.toml`. |
| **Mutation Testing** | Deliberately altering code to check that tests fail, revealing tests that cover code without asserting on it. |
| **Supported Platform** | A platform on which CI builds and tests a component: macOS, Windows, and Linux for the server; those plus Android, iOS, and iPadOS for admin clients. |

## 12.11 Acronyms and Abbreviations

| Acronym | Meaning |
| ------- | ------- |
| **CMS** | Content Management System |
| **DX** | Developer Experience |
| **UX** | User Experience |
| **I18N / L10N** | Internationalization / Localization |
| **WASM** | WebAssembly |
| **AI** | Artificial Intelligence |
| **CLI** | Command-Line Interface |
| **API** | Application Programming Interface |
| **TOML** | Tom’s Obvious, Minimal Language (configuration format) |
| **YAML** | Yet Another Markup Language |
| **JSON** | JavaScript Object Notation |
| **HTTP** | HyperText Transfer Protocol |
| **HTTPS** | HTTP over an encrypted connection (TLS) |
| **TLS** | Transport Layer Security |
| **ACME** | Automatic Certificate Management Environment, the protocol of certificate authorities |
| **HSTS** | HTTP Strict Transport Security, the instruction to browsers to use only HTTPS |
| **FFI** | Foreign Function Interface |
| **JIT** | Just-In-Time compilation |
| **OS** | Operating System |
| **WCAG** | Web Content Accessibility Guidelines |

## 12.12 Summary
**Summary:**
The glossary consolidates WhisperCMS terminology across architecture, implementation, and user domains.
Consistent use of these terms ensures clarity in design discussions, documentation, and code reviews.

**Result:**
A unified vocabulary that reinforces WhisperCMS’s identity as a *secure, deterministic, and extensible content engine* built around explicit boundaries and verifiable behavior.
