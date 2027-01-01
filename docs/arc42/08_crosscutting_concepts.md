# 08 Cross-Cutting Concepts
## 8.1 Overview
**Summary:** WhisperCMS applies explicit, system-wide concepts to ensure safety, performance, determinism, and extensibility.

Crosscutting concepts are consistent patterns implemented across all system layers — server, admin client, and extension environments.
They reinforce WhisperCMS’s priorities: **Safety → Performance → UX → DX**, governed by the **Zero-Cost Abstractions** rule.

Concepts are described by mechanism. Technology selections are recorded in sections 04 and 09.

## 8.2 Safety and Isolation
**Summary:** Safety is enforced through process, capability, and trust boundaries.

- **Sandboxed Extensions:**
  - All plugins and themes execute as WebAssembly modules inside sandboxes run by the extension host, a runtime adapter.
  - A module has no ambient authority: no filesystem, network, or environment access without a declared and granted capability. Network access goes only through the outbound network service: time-bounded, circuit-broken, outside the request path unless explicitly granted with a strict time budget, and only to the services that are granted, whatever they are (AD-112).
  - A server creates only operational data, and extensions there change only data of their own, with an approval (8.5).
  - Each instance has isolated, bounded memory and a bounded execution time.
  - Capabilities validated at load time and logged for audit.

- **Signed Inputs:**
  - Extension packages are signed by their publisher; the signature is verified on install and on every load, and an unsigned or mismatched package is not loaded.
  - The policy names the publishers that a site trusts, with their keys, in files of the kind `publishers`. A new site trusts only the WhisperCMS project, for the default theme, unless `whisper init` is told otherwise; `whisper theme add` writes the same into a site that exists. No command adds another: an administrator does. Either way trust begins with a signed commit (AD-075, AD-133). A signature says who made a package, and nothing here calls one safe.
  - Packages are untrusted until they are checked: names, numbers, and sizes of files are limited before they are read, and the work of checking a module is counted before it is done (AD-076). Each file is compared with its digest again when it is used.
  - What an extension may use is granted by name in the policy, in files of the kind `grants`, and no command adds a grant but those of the default theme (AD-133). It has what it requests and is granted, never more; a use of anything else is denied and logged (AD-079). An extension's identity says what it may do there.
  - What runs extensions is an interpreter without vector instructions, so no memory is ever writable and executable (AD-077). It gets random modules and modules made to break out in tests, on every platform.
  - Before serving a commit, a server verifies that every new commit is validly signed and that its signer is authorized by policy for the paths it changes. An unauthorized commit is refused and reported, and the last verified commit keeps serving, so a direct push to the remote cannot bypass roles.
  - Trust starts at the `trusted_commit` in the instance settings, never at something the remote says. Each later commit is judged by the policy of its first parent, so a commit cannot authorize itself, and a branch follows only its own first-parent line, so a removed admin cannot lead it around the commit that removed them (AD-049).
  - Only SSH signatures are accepted. Admins' public keys and the signer rules, which say who may change which paths, are part of the versioned policy; removing a key refuses later commits and keeps earlier ones.
  - To recover from a refused commit, take it out of the branch, or name a later commit as `trusted_commit` after reviewing everything up to it.

- **Model Isolation:**
  - Agents reach models only through the model gateway. A plugin may call a granted service that is or uses a model, without the gateway, its credentials, or its budgets (AD-112).
  - The request/response cycle has no access to the model gateway.
  - Model output is untrusted data.

- **Ingress Safety:**
  - The ingress controller validates every external request (rate limits, host, headers, sizes, CORS, method), with the limits and the CORS rules of the site configuration (AD-068).
  - Rejects unsafe input before it reaches web server routes: the routes take only a type that the ingress controller alone can make.
  - A visitor's address is kept in memory only, as long as their allowance is not full or a connection is open, and is never logged, measured, or shown (AD-069).
  - What extensions learn of a request: only with `observe-requests`, and only the method, the path, the query, and listed headers. The data of an event has no cookie, credential, visitor's address, or body; it is at most 16 KiB, each value at most 4 KiB and cut at a character, and `cut` names what was cut (AD-082, AD-083). A million random requests are tested for it.

- **Encryption:**
  - Nothing that visitors exchange with the server leaves the machine in plain text. The settings name one of four ways, and the type that the server is built from has no fifth (AD-070).
  - TLS 1.3 and 1.2, only with forward secrecy and authenticated encryption; no setting weakens them (AD-071).
  - Every answer of a site with an `https://` address tells browsers to use nothing else for a year.
  - Keys of automatic certificates are only in the encrypted secrets store; keys in files must be closed to others, or the server does not start. No key, proof, or account is in an output, log, metric, or error.

- **Feeds:** Readers show what is in a feed on pages of their own, so a feed that a theme made, or that a plugin added to, is checked as a whole before it is sent (AD-126): it is well-formed, without a document type or instructions; it has no element of XHTML, SVG, or MathML and no script; the HTML in its texts has only what content may have; every address is whole; and each entry is one that visitors may see. Texts that WhisperCMS gave are known again and not parsed, and after a plugin only what it added and what is around it is checked again. A feed shows nothing that its page would not.

- **Policy Enforcement:**
  - The policy engine, an outbound adapter, evaluates authorization policies declaratively: for every path that a commit changes, before a server takes the commit. Commands that change only the user's own machine or working copy ask no policy ([5.8](05_building_block_view.md#58-cli-subsystem)).
  - From feature 58 on, it holds which automations of extensions an administrator approved. What is not approved does not run.
  - Fine-grained roles for admin, system, and extension identities, including which signers may change which paths.

- **Secret Management:**
  - Each instance keeps its credentials in its own secrets store, `secrets/store` in the site directory. The store is never in Git and never copied to another instance; each secret belongs to one of the site's environments (AD-047).
  - The store is one file sealed with XChaCha20-Poly1305 under a 256-bit protection key, with a new random nonce for every write. Its header, including a key check, is authenticated with the contents, so a change to any byte is detected before any secret is used, and a wrong key is told apart from an altered file.
  - The protection key is in a file outside the site directory that only its owner can read, which WhisperCMS makes with the first secret and finds by the store's ID. An operator can supply it in a key file or the `WHISPER_SECRETS_KEY` variable instead, as the `[secrets]` instance settings choose (AD-191). Settings and site configuration never hold a key.
  - Changes are written atomically under a lock, and a re-key is crash-safe. Re-keying replaces the key, so the old key no longer opens the store.
  - Only trusted components read values, through `read_secret` with a trusted reader. There are eight: the **Git remote**; the **check of notices** of new commits (AD-162); the **certificate keeper**, for the automatic certificate; the **check of messages** to endpoints of plugins; the **keys of services** that plugins call; the **outbound proxy**, for its password; and, once they exist, the **commit signer** (feature 45) and the **model gateway** (feature 68). Secrets never reach extension contexts, including model credentials: no adapter may depend on another, so the extension host cannot reach the store's adapter.
  - A value is `Sensitive`, cannot be compared, cloned, or serialized, and is wiped from memory when dropped. No command prints a value, and no log, metric, trace, or error contains one. The reference is [docs/guide/secrets.md](../guide/secrets.md).

- **Deterministic Execution:**
  - No native dynamic linking or runtime reflection; a server loads extension modules only at startup. Admin clients may reload their preview sandbox.
  - All request-handling paths reproducible from versioned configuration and content, and from the operational data that plugins show.

## 8.3 Performance and Zero-Cost Abstractions
**Summary:** Every abstraction must add negligible runtime, memory, or security overhead.

- **Language Choice:** Safe Rust guarantees predictable performance without garbage collection.
- **Static Dispatch:** Ports are consumed through generics resolved at compile time; `dyn` is used only where static dispatch is impossible, and every use is on a reviewed allowlist.
- **Async and Streaming I/O:** Non-blocking request handling and streaming transformations.
- **Pay-for-What-You-Use:** Optional features compiled conditionally; unused modules incur no cost. With no agentic extension installed, the agent runtime and model gateway impose near-zero overhead.
- **Limits for Extensions:** An invocation may take 20 million units of work, 100 ms of processor time, 1 s by the clock, and 16 MiB of memory (AD-078, AD-158). Events, the theme, endpoints, the sitemap, and what is told of calls to services have places of their own, so that none takes those of another; no more of each run at once than there are processors, and at most 16. All together never take more than 320 MiB with 4 processors, and 800 MiB with 16 or more. A loaded extension of ordinary code keeps about the size of its module in memory.
- **Budget of a Request:** The handlers of a request's events share 40 million units and 50 ms of processor time before it is answered, in equal shares, however many they are. When they take longer by the clock, as the computer is busy, they go on, and the log warns; after 1 s they end, which is nobody's failure (AD-158); `response.sent` has a budget of the same size of its own, after the answer (AD-081). A site without subscriptions to requests' events gathers nothing for them: it costs under 2 % (reference test `events_reference`, benchmark `extensions/dispatch`).
- **Sandbox Boundary Cost:**
  - Modules are validated and prepared at startup, so per-request work is limited to running handlers.
  - Extensions exchange small typed values and descriptors with the host; bulk and streaming work stays in the host.
  - The cost of crossing the boundary is measured against the latency targets in section 10.
- **Model-Free Request Path:** Model interaction is the slowest and least predictable work in the system, so it is kept out of the request/response cycle entirely.
- **Local Reasoning:** Functions and abstractions are small, explicit, and testable in isolation.
- **Benchmark Verification:** Benchmarks of the hot paths (building the index, resolving addresses, rendering, answering, and policy decisions) run for every pull request, which fails when one takes over 5 % more instructions than at the commit the change started from, unless the change explains it (AD-063).
- **Reuse of Rendered Content:** The index stores the final HTML of each item, made when it is built, with the moment from which it is right (AD-123). A server renders an item only before that moment. It keeps at most 4 MiB of what it read or made in memory, for as long as it is right, dropping what was not used for longest (AD-066). A result over 512 KiB is not kept. The files of the index are mapped into memory, and the system keeps of them what is used and what it has room for (AD-118).
- **New Content in a Running Server:** The work for a commit follows what it changes, but for the rules between all items, which take less than a second for 10,000 items, and for tidying, for which nobody waits (AD-160). Items that a commit cannot have changed stay prepared in memory; a new state has a store of its own, so that a request that still runs puts nothing old into it.
- **Places for Searches:** At most half of the processors search at the same moment, and never more than eight; at most 48 searches wait, for one second, and get their places in the order in which they came (AD-122). A search counts at most 200 characters and 10 words. With 10,000 posts of 10 KB, its bounds are 50 ms for 95 % of searches by 50 visitors at once and 200 ms for the costliest (reference test `search_reference`, benchmark `search/words`). A site that turns searching off pays nothing for it.
- **Feeds:** A feed is made for each request, from texts that the index has ready. All texts of one take at most 2 MiB as they are written, and a whole feed 4 MiB. It holds one of the places for searches while it is made (AD-129). With 50 readers at once, 95 % get the feed in under 50 ms, and pages beside them stay as fast (`feeds_reference`, benchmark `serving/feed`). A site that turns feeds off pays nothing for them.
- **Told Once:** What templates and handlers are told of the site as a whole, such as its title and the addresses of its search and feeds, is made once for each server, and shared by all pages.
- **Limits for Each Visitor:** A request's head may take 16 KiB and 15 seconds, and an unread answer 30 seconds. After an answer that did not wait for the whole request, as when it is refused, the server ends its side and throws away what still comes for at most 2 seconds, because a connection that is closed at once can be reset before the visitor has read the answer. One visitor may send 600 requests at once and 1,200 a minute, unless the site says otherwise, and have 100 connections, 16 answers in preparation, and 200 begun and not wholly sent (AD-069, TD-36). Over HTTP/2, a connection that cancels, sends without a purpose, or leaves answers unread beyond fixed bounds is closed (AD-071). All visitors together have 1,000 connections and, for each processor, four answers in preparation at the same moment, at most 64; more wait (AD-065, AD-144).
- **Policy Evaluation:** Policy is compiled once when it is loaded, and the policies that could apply are prepared per role set and per action, so a decision evaluates only those. A decision takes a few microseconds; its time is held to SC-003 of feature 05 by a reference test, and its cost to that of earlier commits by the benchmarks.

## 8.4 Configuration and Environment
**Summary:** Configuration is explicit, versioned, and human-readable.

- **Two layers:** the site configuration (`site.toml` at the root of the site repository: title, description, base address, time zone, environments) is versioned in Git and shared by every instance of the site. The local instance settings file (the site directory, an optional remote repository address, and where the secrets protection key comes from) belongs to one machine and is never committed. A site setting in the local file, and a credential in any address, are refused (AD-044).
- **Format and schema:** both files are TOML and carry a `schema` version; a version this release does not support is refused with a message saying so. The schema is data in `application`, which validates a format-neutral document, so `domain` holds the value rules and only `adapter-config` knows TOML. Validation reports every problem in a file in one run (at most 50), each with its position, what was expected, and a suggestion for a misspelled name.
- **Settings of extensions (AD-115):** an extension declares in its manifest what a site can choose, and the site gives it values in `settings/<publisher>/<name>/settings.toml`, and in `settings.<environment>.toml` beside it what differs in one environment. All files are in every branch, so a merge takes no value to where it is not meant. Each value takes the place of the one below it as a whole. `whisper validate`, an install, and a start check them with one function; a mistake never stops the site, only the extension in the environments that it concerns, and no message, log, or trace has a value.
- **Deterministic overrides:** for each local setting, a command-line option beats an environment variable, which beats the file, which beats the default. An empty variable counts as unset. Relative paths resolve against the current directory for options and variables and against the file's directory for the file.
- **Fingerprint:** a SHA-256 hash of a canonical encoding of the site configuration's values. Formatting, comments, key order, and equivalent spellings never change it, and it is the same on every platform.
- **File safety:** files over 1 MiB (`site.toml`: over 4 MiB), files that are not UTF-8, files with a byte-order mark, and links in the site repository are refused. New files are written so they never replace an existing one, and `whisper init` removes what it created if a later step fails.
- The complete reference is [docs/guide/configuration.md](../guide/configuration.md), which a test keeps in step with the schema.
- **Immutable Startup:** A server loads configuration once, at startup; a running instance never changes it. A commit that changes configuration, extensions, or policies is applied by making a second instance of it in the same process and exchanging it for the present one once it is ready (blue-green; AD-167). Content-only commits are re-ingested by the running instance.
- **Cross-Environment Consistency:** Git branches separate staging, preview, and production states.

## 8.5 Persistence and Data Integrity
**Summary:** Git provides immutability for content and configuration; classified embedded stores provide performance and operational state.

- **Layered Persistence Model:**
  - **Git:** canonical system-of-record for content, configuration, and extension state; audit trail and deployment channel. Servers only read from the remote.
  - **Derived stores:** fully rebuildable from Git, never backed up, deletable whenever no running program uses them. The content index is derived, and CI verifies that a `rebuild-index` from Git matches the incrementally maintained index.
    - A derived store is rebuilt atomically: the new contents replace the old in one commit, so a failed or interrupted rebuild leaves the previous store readable, and a reader keeps the snapshot it opened.
    - A derived store's schema changes by rebuilding, never by migration: the store records its schema version, and a store of another version, or one that cannot be read, is reported as needing a rebuild and then replaced whole. So is a content index that another version of WhisperCMS built (AD-189).
    - Equivalence is defined by queries: two indexes are equivalent when every query of the `ContentIndex` port gives the same answer (an index snapshot), so the test holds whatever the engine stores inside.
  - **Authoritative stores:** hold data that cannot be rebuilt from Git; backed up and restore-tested. The operational store, held by servers, holds the data of extensions, isolated per extension, what visitors send, visitor personal data, the audit log, and operational settings. The secrets store holds one instance's credentials; it belongs to the instance rather than the site, so each instance keeps its own and it is backed up with its protection key kept apart (AD-047).

- **Store Rules:**
  - Each store is owned by one adapter crate and reached only through ports; its engine never leaks into inner crates.
  - Engines are embedded — never a separately operated database service — and chosen per store according to its access pattern.
  - No cross-store queries or transactions.
  - An authoritative store holds data of the site, in one environment, or of one server, never both ([7](07_deployment_view.md#all-stored-data-and-to-whom-it-belongs), AD-175).
  - The core prescribes nothing about how several servers share or replicate stores (AD-174).
  - Authoritative stores use versioned, forward-only migrations and crash-safe durability; a derived store may apply a schema change by rebuilding from Git.
  - Data derivable from Git is never the source of truth in an authoritative store.

- **Synchronization:**
  - Admin commits changes locally → pushed to remote Git → server pulls, verifies commit signers, and re-ingests content-only commits; a commit that changes configuration, extensions, or policies is served by a new instance (blue-green).
  - No direct remote database writes.

- **Data Validation:**
  - Schema-checked parsing of front matter, content, and configuration.
  - Invalid data rejected before persistence.

- **Content Files (AD-050):**
  - Posts and pages are Markdown files under `content/posts/` and `content/pages/`, known by their kind and their path without `.md`, compared in Unicode composed form so two paths that differ only in case or composed form are refused.
  - Front matter is TOML between `+++` lines or YAML between `---` lines. Both are read into one document tree and checked by one schema per kind, so the same fields mean the same thing in either format. YAML is limited to what TOML can say: anchors, aliases, tags, merge keys, duplicate keys, and further documents are refused.
  - Limits: 16 MiB a file, 64 KiB of front matter, 16 levels of YAML nesting, and 10 levels of pages. Items are written back with the fields that differ from their defaults, in schema order, and read back equal in either format.
  - Dates are stored in UTC only; the site's time zone holds the rules for showing them (AD-114). A day, a local time, or another offset is refused.

- **Time and Publishing States (AD-052):**
  - Time is an input: code that decides what visitors see takes the moment as an argument, and only the binary reads the clock. The same commit at the same moment always gives the same answers.
  - Each item's visible-from moment is computed from its status, its date, and the pages above it when the index is built; a query compares it with the moment. A hidden item is answered exactly as a missing one, everywhere a visitor looks.
  - Sticky posts come first in the main listing of the latest posts only; every other listing keeps date order.

- **Taxonomies (AD-053):**
  - Every site has hierarchical `categories` and flat `tags` for posts; a site may declare its own taxonomies in `site.toml`, for posts, pages, or both. A taxonomy's slug is the front-matter field that lists an item's terms.
  - A term is identified by its taxonomy and its path, such as `guides/rust`; front matter may name it by its last slug when no other term ends with it. Terms are defined in `content/taxonomies/<taxonomy>.toml`; every term of a hierarchical taxonomy must be defined, while a flat one's may be used without a definition.
  - A post with no category is filed under `site.default_category`, when set.
  - A term holds the items that list it and those of the terms below it, each once; counts and archives include only what visitors see at the moment.

- **Content Types and Custom Fields (AD-054, AD-055):**
  - A site may declare content types in `site.toml`, each dated, as posts are, or hierarchical, as pages are, with items in `content/<slug>/`. A type's items have the fields, statuses, visibility, and checks of their shape; only the kind in their identity differs, and every listing, count, archive, and query takes a kind.
  - Every kind may declare typed fields: text, long text, integer, decimal, boolean, date, choice, address, media, or a reference to another item, each optionally a list, required, defaulted, labelled, and limited by rules. Values are given under `fields` in front matter, parsed once by type, and checked against their declarations; references are checked against the whole content set.
  - A query sees each item with its kind's defaults applied. Queryable fields are indexed by value, and a field query is checked against the kind's fields before it reaches the index, which answers it at a moment like every other visitor query.
  - The types and their fields are listed by `whisper type list`, in JSON as `docs/schemas/content-types.schema.json` describes, for templates, extensions, and the admin editor.

- **Permalinks and Addresses (AD-056, AD-057):**
  - Every post, page, custom item, term archive, date and author archive, and listing has one public address, computed from `site.toml`'s `[permalinks]` and each type's and taxonomy's `base` and `permalink`, with WordPress's settings as the defaults. Pages are at their parents' slugs, and every archive and listing has numbered pages.
  - Addresses are written percent-encoded in Unicode composed form and compared without capitals or how accents are stored. A request written otherwise than its target's canonical address is redirected there.
  - The content check reports every collision and reserved shape before publishing, and the rebuild stores each fixed address by key; archives of dates and authors are recognized by shape.
  - Resolution answers from a moment like every other visitor query: a hidden item, an empty archive or listing, a page beyond the last, and a malformed request are not found alike. `whisper address resolve` shows it for administration, and themes build on it (AD-091).

- **Redirects (AD-058, AD-059):**
  - An address that changed redirects to the present one by itself. The old addresses come from the site's Git history at each rebuild, never from a file the system keeps, so any index of one commit answers alike.
  - A site declares its other redirects in `site.toml`, from one address or everything below it, to a path on the site or an `https://` address. Loops, duplicates, and a redirect that content hides are problems found before publishing.
  - Content wins over a declared redirect, and that over an automatic one. A redirect to something hidden is not found, exactly as if the item had never been, so an old address reveals nothing.
  - The answer says where to send the visitor, why, and whether for good; the server (feature 18) turns it into an HTTP status. `whisper redirect list` shows every redirect and where it leads.

- **Content Rendering and Safety (AD-060, AD-061, AD-062):**
  - A body is CommonMark with GitHub's extensions and the HTML that text needs. Whatever made the HTML, the sanitizer runs last, on the tree a browser would build, and nothing changes its output. So no body can run script, load anything over `http://`, or close an element of the theme around it.
  - What the sanitizer would remove is a content problem found before publishing, so authors never lose text without being told. Messages name elements and attributes that HTML has, never text of the body.
  - Limits on nesting, attributes, unclosed formatting, and `&` in text are checked before the sanitizer, so the time to render grows in step with a body's size, whatever the body holds.
  - A link is written as the path of a content file and resolved when the item is rendered, at a moment, like every other visitor query: an item visitors do not see is never linked or hinted at.
  - A site may permit more elements and attributes in `site.toml`, never those that run script or change the page as a whole. `whisper content render` shows the result for administration.

- **Repository Integrity (AD-048):**
  - Pulls only fast-forward. A branch whose remote history was rewritten is refused and reported, and the other branches still move; all branches that move do so in one reference transaction.
  - `whisper integrity` checks that each environment branch exists, that every object in their histories is present, hashes to its id, and decodes, that each branch is at a verified commit, and that the working copy matches the checked-out commit. It never writes.
  - The working copy belongs to WhisperCMS: it is written from Git objects through temporary files and renames, a record makes an interrupted update finishable, and a file changed by hand stops the update instead of being overwritten. An update reads only files whose size or times differ from what the index of the repository says of them, as Git does; `whisper integrity` reads all.
  - A process that is killed while it changes references leaves Git's lock files behind. A record of what each process is changing, locked by the operating system while it lives, tells them from the locks of a running `git`, so the next fetch or pull removes only them.
  - Reads of an environment's files come from its branch's commit, never from the working copy, and are limited to 16 MiB.

- **Durability Guarantees:**
  - Git commits atomic and cryptographically signed.
  - Authoritative stores are crash-safe and backed up; derived stores are recoverable by rebuilding from Git.

- **What Visitors Send:**
  - Comments, form entries, names, email addresses, and IP addresses are never committed to Git. They are held only in the operational store (AD-179).
  - An entry can say which person it belongs to, so that all about a person can be exported or erased across plugins (feature 64). Backups keep what was erased until they expire.

- **Discovery:**
  - What is hidden changes nothing: neither the entries of the sitemap, nor their number, their dates, or its version. It passes the same `Visitors` as every page.
  - The sitemap is written when something changes that it depends on, never because of a request or a restart (AD-153). Its key is a fingerprint of the commit's content, the configuration, the extensions with their settings and grants, and what visitors see.
  - One environment is public. All others ask search engines to stay away, without a setting (AD-154). This is no protection, and the guide says so.
  - Extensions decide about entries, and never write a file (AD-155). One that fails has decided nothing.
- **Media:**
  - A medium is a file in the site's `media/`, a medium of a library, or an `https://` address, in the text, the front matter, a field, a component, or a setting of an extension. One rule reads them all (`domain::media`).
  - Every picture has a text, or is said to be decorative. One that is neither is an error of `whisper validate`, with its line and column (AD-151). Themes get the text with the picture, and the filter `picture` writes both.
  - A file in `media/` that content names must exist. A medium with a service cannot be checked, as nothing calls the service (R-45).
  - Media with a service are loaded by visitors from its hosts, which the policy grants. Each host sees the network addresses of the visitors. No reference can lead to a host that is not granted (AD-150).
  - A library that cannot be used costs its media, never a page. It is told of when a server starts, and by `whisper validate`.

- **Extension-Originated Changes (including agents):**
  - On a server: only operational data of the extension, through the host, within limits; by itself only through approved automations.
  - In an admin client: prepared, validated by the core, shown with their origin, and durable only once the administrator commits them.
  - Recorded with the extension identity that made or prepared them ([5.5](05_building_block_view.md#changes-by-extensions)).

## 8.6 Eventing and Messaging
**Summary:** Event-driven communication decouples core, plugins, and themes.

- **Event Bus:** `EventBus` in `application` takes every request through its phases and dispatches events to the handlers that subscribe to them; the extension host, a runtime adapter, runs them behind the `Sandbox` port. Names, data, phases, and shares of the budget are pure rules in `domain` (AD-081).
- **Event Types:** request, content, response, and system events: `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, `system.stopping`, `content.changed`, `sitemap.entries`, and `sitemap.additions`. The last two are for themes as well as plugins (AD-155). Their data is canonical JSON, the same for the same facts on every platform (AD-082).
- **Events of Plugins:** a plugin declares events of its own in `[emits]`, with typed values, and emits them with the capability `emit-events`. Another names one in `[listens]`, with the values it uses. Whether the two fit is decided when a server starts, and reported by `whisper validate` before (AD-103). They are commands of the emitting handler: the bus sends them after the current event, one level deep (AD-102), and the emitter pays for them (AD-104).
- **Messages from Outside:** a service reaches a plugin through one of its endpoints. The bus asks the handler in a phase of its own, `endpoint`, in the place of the theme, with a budget and places apart from those of events (6.10). It gets a whole message whose sender WhisperCMS has checked (AD-106, AD-107). A message can come twice, and handlers are told to expect it.
- **Calls to Outside:** a plugin hands a call over, and is told what came of it in a phase of its own, `outcome`, on one thread and in a sandbox apart from those of visitors (6.11). It names a host that it declared and the policy grants, never an address. A call can be lost or arrive twice, and what a service answers, a model too, is as untrusted as anything else from outside.
- **Changed Content:** Plugins with the capability `follow-content` are told in `content.changed` what visitors find published, changed, or taken away, once they can see it, and never of anything hidden (AD-164). It runs in the phase of system events, in which plugins can read published content and call services. It can come twice, and handlers are told to expect it.
- **Dispatch Model:**
  - Core emits typed events.
  - Extensions declare their subscriptions in their manifests (`events`); subscriptions are registered at startup. Those to requests' events need `observe-requests` (AD-083).
  - The extension host invokes each subscribed handler inside its sandbox.
  - Plugins answer with response proposals, which the theme accepts or discards and which never persist; themes answer with render and write commands.
- **Two Execution Contexts:**
  - Request, content, and response events dispatched for a visitor request are handled on the request path.
  - Agent tasks are triggered by events and commands outside the request path.
- **Safety:**
  - Handler timeouts and resource limits enforced by the host; the handlers of a request share one budget (8.3).
  - Event order deterministic: the handlers of an event run one after another, in the order of `site.plugin_order`, then of the extensions' names (AD-101). An event of a plugin is handled after the current one, never inside it, and its handlers can emit none (AD-102). A host call not allowed in its phase returns −1.
- **Transparency:**
  - All events logged for observability via tracing: a span `whisper.extension.dispatch` for each dispatch, the counter `whisper.extension.handled` with the event and outcome, the histogram `whisper.extension.dispatch.duration`, and the counter `whisper.extension.out_of_phase`.

## 8.7 Extensibility and Plugins/Themes
**Summary:** Extensibility is strictly bounded and declarative.

- **Extension Types:**
  - **Plugins:** change behavior: answer events with response proposals and may declare endpoints of their own (for example webhooks and callbacks) in a fixed place outside the theme's page routes (AD-105). These answer with data of listed types, which browsers never run (AD-108).
  - **Themes:** own page routes, request handling (including form submissions), and presentation; may hand validated visitor input to plugins.

- **Packaging:** Each extension is a package containing a manifest, a WebAssembly module, and, for themes, templates and static assets, signed by its publisher. It is a folder, installed as it is in the site repository ([docs/guide/extensions.md](../guide/extensions.md)).

- **Templates:** A theme's templates are written in the template language its manifest names in `template_language`; this version has `jinja`, the language of Jinja and Twig, which the host renders with `minijinja` behind a guard of its own (AD-084, [docs/guide/templates.md](../guide/templates.md)).
  - The guard accepts only the listed tags, filters, tests, and calls; layouts, partials, and blocks are named in quotes, so a theme is checked whole: missing templates, circles, and chains deeper than 32 are problems.
  - Every output is escaped for its place, chosen when compiling by an HTML state machine: entities in text and quoted attributes; a scheme check at the start of an address and percent-encoding later in it; each address of `srcset`. Values inside scripts, styles, comments, event attributes, `style`, unquoted attributes, and names are refused. Branches, loops, and blocks end where they begin in the HTML. Templates cannot mark a value as safe: only HTML the host cleaned is shown as it is, and only in text (AD-085).
  - **Hierarchy:** With `templates = { hierarchy = true }`, the host shows a page with the most specific template by its name, such as `category-news`, then `category`, `archive`, and `index` (AD-131). Slugs in other scripts are written as domain names write them. Only names of compiled templates are compared: nothing of a request or of content reaches a file.
  - **Inheritance:** The templates of a child theme and of its parent are compiled together, the child's in place of those of the same name. `parent:` before a name means the parent's own; no file can have such a name. Only originals that a template of the child names are compiled a second time (AD-137).
  - **Recursion:** A loop that is marked `recursive` can show itself again with `loop(…)`, only as an output of its own, directly in that loop and at the same place of the HTML as where it begins (AD-140).
  - Limits: 1 MiB a template, 1,000 templates, 64 nested tags, 32 nested layouts and partials, 8 MiB a page, and a work budget that is counted, not timed, so every machine stops a template at the same point.
  - Templates are compiled when a package is checked, in validate, install, and serve alike, and a loaded theme keeps them for the life of the server (AD-086).

- **Theme runtime** ([docs/guide/themes.md](../guide/themes.md)):
  - The manifest lists a theme's routes: page kinds, such as `GET post`, and addresses of its own. `GET fallback` is always there.
  - A handler reads the request without the visitor's address, cookies, or credentials, and only the headers that events pass (AD-083). Its lookups need `read-content`, and find only what visitors see at the request's moment.
  - An answer is checked whole before anything is sent: 1 MiB, 32 levels, 20 headers with 8 KiB, all from a fixed list without `Set-Cookie`.
  - Every page has `X-Content-Type-Options: nosniff` and a `Content-Security-Policy` against framing, plug-ins, and a changed base address. A theme's own policy is a second header, so it can only forbid more. Pages are `no-cache` unless the theme says otherwise.
  - Assets come from the served commit, whose package was checked, at addresses with a version made of their SHA-256 (AD-095). For a child theme, each comes from the package of the theme whose file it is, and its address does not say which.
  - Settings of a parent have, in this order, the value of the environment's file, of the shared file, of the child's `[defaults]`, and of the declaration.

- **Menus** ([docs/guide/menus.md](../guide/menus.md)): a menu belongs to the site, a location to the theme (AD-138).
  - An entry names an item by its file, a term, or a listing, so its address and title follow the content. Visitors never see an entry whose target they cannot open, and neither themes nor plugins learn that there is one.
  - Labels are text of one line without control characters. Addresses are paths of the site, or `https`, `http`, `mailto`, or `tel`. Limits: 32 menus, 500 entries and 5 levels in each, 16 locations.
  - An entry that leads to nothing is an error of `whisper validate` and a warning of the server, which goes on without it (R-42).
  - Plugins only add entries, before or after those of the owner, and the theme can refuse them.

- **Widgets** ([docs/guide/widgets.md](../guide/widgets.md)): a widget belongs to the site, a region to the theme (AD-141).
  - Lists, numbers, and months come only from what visitors see at the moment of the request, so nothing tells of hidden content. A widget with nothing to show is left out, with its title.
  - HTML of the owner and of plugins is cleaned by the rules of content, and refused if it has an `id`, as a page may show it twice. The plain forms of WhisperCMS have no `id`, `class`, or landmark, and mark its own words with their language.
  - What names a missing term or plugin, or has HTML that is not permitted, is an error of `whisper validate` and a warning of the server, which goes on without it (R-43).
  - A plugin declares each widget that it offers. Only the owner places one. A theme can refuse those of plugins, and a plugin is told neither where its widgets are nor whether they are shown.
  - Limits: 16 regions with 32 widgets each, 16 KiB for the HTML of one, 500 categories, and 16 widgets for a plugin.

- **Components and patterns** ([docs/guide/components.md](../guide/components.md)): what an author writes belongs to the content, what it means to a plugin, and how it looks to the theme (AD-145).
  - A component is a tag in Markdown with values as attributes. No code of the plugin runs for it, so it needs no grant and gives the plugin nothing.
  - Values are text wherever they are shown, and addresses are answered as links are: one of a hidden item leads nowhere and tells nothing. The sanitizer comes last, after every component and pattern.
  - A wrong use is an error of `whisper validate` with its line and column. A server shows the rest of the item, always with what stands inside the component, and says once at its start how many it could not show (AD-146).
  - Limits for an item: 1,000 components and patterns, 16 components and 4 patterns inside each other, and 1 MiB of text that they add. The forms of a theme write at most 8 MiB for a page.
  - Pages being made or sent take at most 64 MiB together; a page waits until there is room.
  - A failure is one of the theme, not of the site: visitors get the content on built-in pages (AD-096).

- **Feeds** ([docs/guide/themes.md](../guide/themes.md#feeds)): feeds have the same three layers as pages (AD-126).
  - WhisperCMS has a built-in feed for each format. A theme takes over with the routes `feed`, `feed:rss`, and `feed:atom`, also at addresses of its own, such as a podcast's.
  - Its templates end in `.xml`. Every value is escaped for its place in XML (AD-127).
  - Plugins add elements from a fixed table to the feed and to entries, and HTML at the start or the end of texts (AD-128). `[accepts.feeds]` of the theme's manifest says what it accepts there, where that differs from pages.
  - A failure of the theme gives the built-in feed.

- **Response proposals** ([docs/guide/extensions.md](../guide/extensions.md#proposals)):
  - A plugin proposes with `propose` of `whispercms:response`, under `propose-responses`, or of `whispercms:script`, under `add-scripts`. A proposal is JSON of a closed form, read into a type that can hold only what is permitted (AD-097).
  - Refused at once: a status or header that is not listed, a redirect to another site, HTML with anything that content may not have, and a script from an address that the grant does not name (AD-099). Reasons are numbers that never change.
  - Limits: 16 proposals and 128 KiB for a handler, 16 KiB for an insertion, 128 KiB for a page, and 20 entries of menus for a plugin and page. Cleaning HTML is charged to the handler's work.
  - A header cannot take the place of the theme's. `Content-Security-Policy` is a further header, so it only forbids more; `Cache-Control` takes the place of `no-cache` only; and `Link` has only listed relations.
  - The manifest of a theme refuses kinds, headers, policies, scripts, or places with `[accepts]` (AD-098). Whatever is not refused is accepted.
  - Proposals never persist, and never reach a built-in page. They reach a built-in feed only while the active theme works. So a plugin's status is no way to withdraw content; unpublishing it is.
  - Log lines, metrics, and trace headers name plugins, kinds, and decisions, never what was proposed.

- **Manifest-Driven:** Each extension declares in its manifest what it needs and offers. What a manifest does not know is refused:
  - Capabilities ([5.5](05_building_block_view.md#capability-manifests) lists them). None gives access to files. Those for extension data and for models come with features 60 and 68.
  - Version compatibility and required host interfaces.
  - Settings, with their types and limits.
  - Event subscriptions, and the events that a plugin emits and listens to.
  - Of a theme: page routes, its parent, templates, menu locations, regions, and what it refuses of plugins.
  - Of a plugin: endpoints, services, widgets, components, media, and the addresses of its scripts.
  - What crawlers may not read.
  - From feature 67 on, agents.

- **Host Services:** Capability-gated services the extension host offers: content queries; plugin endpoint routes registered at startup; an outbound network service (time-bounded, circuit-broken, outside the request path by default); and extension points for media providers. Planned are data of the extension in the operational store (60); forms and pages of plugins (61, 103); and translatable strings in the SDK (53). Features such as email and media handling are extensions built on these services, not core functions.
- **Settings:** An extension reads the checked values of its own settings, by name, in every phase; there is no function that writes or that names another extension (AD-116). The templates of a theme have them as `settings`, and the filter `css` shows a colour or a number in a style (AD-117).

- **Lifecycle:**
  1. Installed via Git or marketplace; publisher signature verified.
  2. Checked again completely, signature included, and loaded at every startup.
  3. Executed through event subscriptions, routes, and, for agents, agent tasks.
  4. Disabled or removed via Git commit.

- **No Live Mutation:** A running server never changes its loaded extensions; a new or changed extension is activated by a second instance that takes the place of the present one (blue-green). Admin clients may reload their local preview sandbox when the administrator changes extensions or configuration.

- **Extension Development (AD-087 to AD-090):** Authors write plugins with the extension SDK, in Rust (`whispercms`) or AssemblyScript (`@whispercms/sdk`), and `whisper` starts, builds, and tests them for both ([docs/guide/extensions.md](../guide/extensions.md)).
  - **Handlers:** a handler is an ordinary function that takes its event's data as a typed value; Rust also gives it a `Host` for the commands. Rust registers handlers with `plugin!`, by event name; AssemblyScript exports them from the entry file, named after their events. An event that does not exist, a second handler of one event, or the data of another event is a compile error. The SDK writes the entry points and decodes the data; a failure to read it is written to the log, and ends only that invocation, as any fault does.
  - **Commands:** both SDKs offer exactly the commands of the host interface, with typed results: a denial or a call out of phase is a value the handler sees, never a panic. They add nothing the host interface lacks.
  - **Generated Manifests:** `whisper extension build` writes `extension.toml` from the code and the project's settings: the events from the handlers, the capabilities from the module's imports, `observe-requests` for events of requests, and the events of plugins from the types that the code emits and handles. In Rust, `event!` declares such a type; in AssemblyScript, the settings do, and the build writes its class (AD-103). Endpoints are declared alike: with `endpoint!` in Rust, and in the settings in AssemblyScript. Whether a capability is required or optional is the author's decision, in the settings. Both SDKs write failure messages through `log`, so every SDK plugin requests it. The manifest is written in a fixed order and checked as validation checks it, so a plugin never requests less or more than its module uses.
  - **The Harness:** `whisper extension test` runs a built package through the server's own package check, sandbox, invocation, quarantine, and budgets, with one plugin and the grants each test chooses. It runs unsigned packages, but only there: `serve` and `install` still require the signature. Rust tests use it through `whispercms-test`, which runs the same command.
  - **Test Files:** TOML with `format = 1`, the same for every language: each test names its grants, an expectation of `start`, and steps, each an event with the inputs a server takes from a request, and what is expected: an outcome, lines, lines left out, denials, calls out of phase, proposals, and events emitted. A step may also be an event of another plugin, or a call to an endpoint, whose message the harness can sign with a secret made up for the test, and which it judges as a server does. Only what a step expects is compared. `over-budget` matches running out of work or of time, so a test of a runaway handler gives the same result on every machine. Errors name the file, line, and column; `docs/schemas/extension-test.schema.json` describes the format.
  - **Cost:** reading and handling a 16 KiB event with either SDK takes at most 2,000,000 units, 10 % of an invocation's work: Rust takes about 0.46 million and AssemblyScript about 0.92 million. A starter's module is at most 256 KiB. Both are ordinary tests, as work is counted, not timed.

## 8.8 Agents and Model Interaction
**Summary:** WhisperCMS hosts agents that belong to extensions. Agents interact with models only in their tasks, and no page request waits for a model.

- **Agentic Extensions:** An extension that declares agents. Agents are extension code: same module, same sandbox, same capability rules, no additional trust.
- **Hosting, Not Intelligence:** The agent runtime (a runtime adapter) schedules agent tasks, the model gateway (an outbound adapter) mediates model access, and the extension host enforces limits. The core contains no agents and no AI features of its own.
- **Model-Free Request Path:**
  - Request-path handlers cannot reach the model gateway.
  - No request waits for an agent task.
  - A plugin's endpoint may wait, within a strict time budget, for an external service that an administrator granted it to wait for, also one that is or uses a model. A page request cannot.
- **Model Access:**
  - For agents, only through the model gateway.
  - Requires a model capability, declared per agent and granted explicitly.
  - Subject to policy, usage limits, and credentials the extension never sees.
- **Results:**
  - In an admin client, agents prepare changes, which the administrator reviews and commits. On a server, they change only operational data of their extension, and by themselves only through approved automations (AD-178).
  - Agents cannot approve anything, change policies, or widen their own permissions.
  - Changes to content are recorded in Git by the administrator's commit and reach the request path through normal ingestion.
- **Determinism:** Model output is not deterministic. Delivery stays deterministic because no request waits for a model: a result of an agent affects a page only once it is committed or stored.
- **Budgets:** Agent tasks run under their own limits on execution and model usage, separate from request-path budgets.
- **Optionality:** No model is required to run WhisperCMS. Without one, agent tasks cannot complete and everything else works unchanged.

## 8.9 Authentication, Authorization, and Identity
**Summary:** Layered identity model separates system, admin, and extension scopes.

| Identity Type | Description |
| ------------- | ----------- |
| **System Identity** | Internal processes (server, CLI) using local credentials. |
| **Admin Identity** | Admin client users on desktop or mobile, authenticated via local OS or device credentials or Git credentials. Their commits are signed, and policy defines which signers may change which paths. |
| **Extension Identity** | Capability-scoped, non-persistent identities within sandbox. Agents act under the identity of their extension. Packages are signed by their publisher. |
| **Program Identity** | Planned (feature 105): a program outside WhisperCMS, such as a CI job or an AI tool, with a signing key of its own and a person who is responsible for it. It can never change the policy. |

Identities are written `admin:<name>`, `system:<name>`, and `extension:<publisher>/<name>`. Admins have a display name, shown to people only and never recorded with a decision.

- **Authorization Engine:** The policy engine decides whether the signer of a commit may change each path in it, and from features 58, 63, and 68 on about automations, the online area, and access to models. Commands that change only the user's own machine ask no policy ([5.8](05_building_block_view.md#58-cli-subsystem)).
- **Action Catalogue:** Every privileged action has a name (`content.publish`), a scope (the site or one item), and the identity kinds that may ever be allowed it: extensions only `proposal.submit`, system identities only `proposal.record` and `proposal.apply`, and everything else only admins. Nothing uses the actions `proposal.*`, and feature 58 takes them out (AD-178). Later features add actions to the catalogue.
- **Roles and Policy:** Policy is versioned in `policy/` in the site repository. Roles grant actions, optionally only on owned items and on some kinds and statuses, and may include other roles; nothing is allowed unless a grant allows it. Roles are TOML, translated to Cedar; Cedar files add what roles cannot express, and a `forbid` always wins (AD-046). Default roles match WordPress's Administrator, Editor, Author, and Contributor.
- **Invariants:** Whatever the policy says, unknown and disabled identities are denied everything, no identity is allowed an action outside its kind's set, and a valid policy always lets an enabled admin change policy.
- **Decisions:** Each decision names the identity, the action, the outcome and reason, the deciding rule, and the policy fingerprint, which comments, formatting, and order never change. The reference is [docs/guide/policy.md](../guide/policy.md).
- **Attribution:** Every commit and every model interaction is attributable to an identity, as is every action in the online area.

## 8.10 Observability, Logging, and Telemetry
**Summary:** Observability is built into the core runtime via tracing. The conventions every crate follows are in `docs/contributing/observability.md` (AD-043).

- **Baseline:** Code emits spans and events with `tracing`; only binaries install a subscriber, once, before any work. Diagnostics go to standard error, human-readable or JSON, filtered by level and target; standard output carries only results.
- **Metrics port:** Use cases record through the `Metrics` port of `application` with metrics declared once in its catalogue. `domain` emits nothing, and telemetry back ends are banned from the core.
- **Export:** Binaries push metrics, and optionally spans, to an OpenTelemetry collector over OTLP/HTTP. Export is bounded in memory and time, and never changes a command's result or exit status.
- **Redaction:** Secrets and personal data are wrapped in `domain::Sensitive`, whose every text form is `[redacted]`.

- **Requests:** Each request runs in the span `whisper.http.request` and is logged, counted, and timed with its method and kind of answer, never with its address, its headers, or who sent it. An internal error shows the visitor a reference, and the log has the same reference with the cause.
- **Searches:** Each search runs in the span `whisper.search` with how many words it has, how many results, and how it ended, and is counted and timed (`whisper.search.searches`, `whisper.search.duration`). What was searched for is in no log, trace, or metric (R-36).
- **Feeds:** A request for a feed has the route `feed`, and the outcome `feed_busy` when there was no place. A feed of the theme that breaks a rule is logged with the rule, the line, and the column.
- **Tracing Layers:** Correlate spans across ingress, event, extension, and persistence layers.
- **Structured Logs:** Every operation emits structured logs for analysis.
- **Metrics:** Built-in counters for request latency, event processing time, sandbox invocations, and more; `docs/contributing/observability.md` lists them. Those of agent tasks and model usage come with features 67 and 68.
- **Agent Traces:** From feature 67 on, each agent task records its trigger, model interactions, changes made or prepared, and outcome.
- **For Developers:** `--log` shows more diagnostics, of all targets or of one, and `whisper serve --development` shows in headers what plugins did with each page.
- **Crash Safety:** A panic while a request is answered ends only that request. The log has an error with a reference, which the visitor's page shows too.

## 8.11 Error Handling and Resilience
**Summary:** Faults are isolated and contained to preserve uptime.

- **Error Typing:** Typed, contextual errors: each library crate defines `thiserror` types with their causes as sources; untyped catch-all errors are refused in library code by a source rule. Binaries report an error as one `error:` line and one `caused by:` line per cause, and map it to a documented exit status (`docs/contributing/observability.md`).
- **Circuit Breaking:** Protects the calls of plugins to services: a service is left alone after 5 failures in a row, for 30 seconds and then for twice as long each time, at most 10 minutes; then one call tries. A model endpoint gets the same with feature 68.
- **Git Remotes:** A remote is contacted by a command, once after a start, and after a notice (AD-162). Over HTTPS it is given up after 20 seconds without a connection, or 30 seconds in which nothing comes, and a fetch after 10 minutes; only the first clone may take longer. One that sends the list of its branches a few bytes at a time is not covered (TD-71). SSH addresses are refused before anything is contacted; support for them has to bring the same limits. The fetcher of a server is its own circuit breaker: after a failure it tries again six times, after 1, 2, 4, 8, 16, and 32 minutes, and then leaves the remote alone until the next notice. The site is served meanwhile as it is.
- **Containment:** Extension failures logged and quarantined; core continues unaffected. A sandbox fault or exhausted budget ends only that invocation. Quarantine begins with five failures in a minute and ends with a trial that succeeds (AD-080).
- **Agent Failures:** A failed or slow agent task, or an unavailable model, has no effect on content delivery.
- **Graceful Shutdown:** Ctrl+C and the platform's other requests to end let requests in progress finish within 30 seconds, then flush telemetry and exit with status 0 (6.2).
- **Request Failures:** A failure, a panic included, ends only its request, with a 500 that says nothing of the cause.

## 8.12 Versioning and Evolution
**Summary:** All change is explicit and traceable through Git.

- **Git Commits:** Represent atomic state transitions.
- **Schema Stability:** Content models versioned through migrations, never implicit changes.
- **Extension Compatibility:** Semantic versioning enforced at load time, including the version of the host interface an extension requires, a range as Cargo writes it. A refusal says whether WhisperCMS or the extension has to be updated.
- **Upgrade Path:** `whisper validate` checks the configuration against its schema. Its `schema` names the version of the format, and one that this program does not read is refused with the reason. Upgrading to a newer one comes with feature 77, before the launch; from then on a program also reads the format before its own.
- **Backward Compatibility:** Kept at the host interface: an extension that asks for `^0.3` is loaded by every version `0.3`. Nothing translates between an extension and a version outside its range; it is refused. From 1.0 on, the host interface only grows (AD-184).

## 8.13 Internationalization (L10N/I18N)
**Summary:** WhisperCMS is locale-neutral at its core.

- **Core Independence:** No built-in multilingual assumption; multilingual content remains out of core scope.
- **One Language for Each Site:** `language` under `[site]` names it by its standard code. A search follows its published rules for the forms of a word, its own letters, and its very common words, for 18 languages (AD-120); templates have it as `site.language`. Without one, words are found as they are written.
- **Optional Support:** Provided through themes or extensions.
- **Admin Localization:** Planned: the admin client UI is localizable, including right-to-left layouts (feature 44), and the extension SDK offers translatable strings (feature 53).
- **Accessibility:** Admin clients and the default theme meet WCAG 2.2 AA. The default theme marks its own words as English on a site in another language. A pinned browser checks its pages before every merge (AD-134), and people check what a machine cannot.
- **Storage:** Content stored in UTF-8, no locale-specific transformations.
- **Templates:** The `date` filter of templates shows dates in the site's time zone, with month and day names in English for now (TD-49).
- **Future Consideration:** Internationalization handled as a higher-level plugin capability.

## 8.14 Testing and Verification
**Summary:** Tests verify contracts, not implementations, and cover 100 % of the code through those contracts.

- **Contracts:** A contract is a public trait or public function signature together with its documented behavior. The contracts of a binary are its external interfaces: its CLI and HTTP interfaces and, for an admin client, its UI-to-backend bridge commands and the user-visible behavior of its UI, verified by automated UI tests. A refactor that keeps every contract intact never requires a test change.
- **Test Placement:** Tests live in each crate's `tests/` directory or in doctests; no test modules inside `src/`. Tests never reference private items or assert on internal call sequences.
- **Fakes and Conformance Suites:** Test doubles are fakes implementing port traits. Each port should have a conformance suite, and every implementation, including fakes, must pass it. Shared fakes and suites live in the `testkit` crate, which other crates use only as a dev-dependency (AD-035).
- **Tooling:** The tools, lints, and CI configuration that enforce these rules are named in [`docs/contributing/engineering-standards.md`](../contributing/engineering-standards.md) (AD-040).
- **Local Check:** `cargo xtask check` runs every guardrail (toolchain pin, formatting, lints, tests, doctests, coverage, performance tests in a release build, benchmarks, mobile builds, dependency graph, `dyn` and `unsafe` allowlist, source rules, dependency policy, audit, Miri, and accessibility) and reports each as passed, failed, or not applicable, without stopping at the first failure. CI runs the same command, so a contributor sees CI's result before pushing (AD-041).
- **Continuous Integration:** every pull request runs the local check on fresh macOS, Windows, and Linux checkouts, with the performance tests and the benchmarks in jobs of their own on Linux only, all on several machines at once so that it takes about 15 minutes, then merges the three platforms' coverage by source region and requires 100 % (AD-042). These six checks are required on `main`. Scheduled jobs audit dependencies daily and run mutation testing weekly against `main`, on a quarter of the code at a time; the audit and each quarter keep one tracking issue (AD-039).
- **Reference Tests:** After every merge, the tests of clock time run on the reference machine, a small server, with their visitors on another computer. What fails is kept in one issue, and nothing is released while it is open (AD-190).
- **Coverage:** 100 % of lines, regions, and functions, reached only through contract tests, merged across the platform matrix, with no exclusions. Code no contract can reach is removed. Scheduled mutation testing detects tests that cover code without asserting on it, in every crate but `testkit` and `whisper` (TD-73). Code that runs only inside a WebAssembly module, the Rust SDK's bridge and the AssemblyScript SDK, is reached by contract tests of built modules but cannot be measured (TD-51); a source rule fails on an AssemblyScript export that no fixture names.
- **Contract Tests:** Validate domain logic and event semantics through public APIs.
- **Integration Tests:** Simulate full startup + delivery flows in isolated environments.
- **Property-Based Tests:** Verify determinism of content serialization and Git commits.
- **Security Tests:** Sandboxing boundaries fuzz-tested for isolation regressions.
- **Invariant Tests:** Verify that request-path handlers cannot reach the model gateway, that extensions reach no data but their own, that no automation runs without an approval, that a server has no way to write to Git, that a configuration change is never applied to a running instance, and that nothing that visitors send is committed.
- **Benchmark Suite:** Compares the cost of each hot path with the commit a change starts from (section 8.3, AD-063). Each feature adds the benchmarks of its own hot paths, such as the cost of the sandbox boundary.
- **Unsafe Verification:** Allowlisted `unsafe` crates run under Miri, unless their entry says why Miri cannot check the module. Both present ones do: `sdk`'s bridge is compiled for WebAssembly only, whose host Miri cannot be, and is reached by tests of built modules; `memory` of `whisper` calls only functions of a C library, which Miri does not run.
- **Accessibility Tests:** Every page of the default theme's two test sites is checked without a browser on each platform, for names, order, and languages, and in a pinned Chromium with `axe-core` on Linux in CI and on macOS and Linux locally, on a small and a large screen, in light and in dark (AD-134).
- **SDK Parity:** Both SDKs are checked against the host's own tables of events and functions, and each event is sent with the host's documented examples and compared value by value, so an SDK cannot fall behind the host interface unseen (R-29).
- **Platform Matrix:** Every component is built and tested on each platform it runs on.

## 8.15 Code Conventions
**Summary:** WhisperCMS is written in safe, idiomatic, functional Rust.

- **Safe Rust:** `unsafe` is forbidden in every crate except a reviewed allowlist, and never permitted in `domain` or `application`. Each allowed use is minimal, documented with its safety invariants, and Miri-tested where Miri supports it.
- **Functional Core, Imperative Shell:** Domain and application logic are pure functions over immutable data; side effects live in adapters behind ports. What changes while a server runs and several threads share, such as calls that wait, is kept by an adapter behind the ports `Shared` and `Places` (AD-159); the `source-rules` check refuses locks, cells, and atomics in the core. A value that is filled once and is the same from then on is allowed. So is reading a clock that only goes forward, to measure or limit how long something takes; what depends on the date or time of day is given the moment.
- **Types as Guarantees:** Newtypes and enums make illegal states unrepresentable; input is parsed into validated types at the boundaries.
- **Total Functions:** Failure is returned as `Result` or `Option`. `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, and unchecked indexing are not used outside tests.
- **Idioms and Lints:** The Rust API Guidelines apply; Clippy's `all` and `pedantic` groups are denied, and every lint exception is scoped to one item with a stated reason.
- **Documentation:** Every public item documents its contract.
- **Proven Crates:** Infrastructure comes from de-facto standard or healthily maintained crates; each new dependency is justified in the feature plan.

## 8.16 Platform Portability
**Summary:** One portable core serves every supported platform.

- **Supported Platforms:** the server on macOS, Windows, and Linux; administration and authoring on macOS, Windows, Linux, Android, iOS, and iPadOS, on the last three after the first public launch. How the admin client is shown may differ between them (AD-181).
- **Portable Core:** `domain` and `application` compile for every target and contain no target-specific code. Platform differences live only in adapters and binaries.
- **Platform Rules:** Components honor each platform's execution rules; on iOS and iPadOS the extension sandbox runs without JIT compilation.
- **Verification:** A platform is supported only when CI builds and tests every component that runs on it, using devices, emulators, or simulators for mobile.

## 8.17 Crosscutting Concept Summary
| Concept | Core Mechanism |
| ------- | -------------- |
| **Safety** | WebAssembly sandbox + policy engine |
| **Performance** | Async I/O + zero-cost abstractions + model-free request path |
| **Persistence** | Git + classified embedded stores (derived content index, authoritative operational store); what visitors send outside Git |
| **Eventing** | Typed event bus |
| **Extensibility** | Capability-based contracts, manifests, WebAssembly modules |
| **Agents** | Agent tasks outside the request path + model gateway |
| **Observability** | Tracing |
| **Error Handling** | Typed contextual errors |
| **Resilience** | Circuit breaking + retry |
| **Configuration** | Declarative, versioned in Git |
| **Security** | Secrets store + authorization policies + signed packages and signer-verified commits |
| **Change Control** | Signed commits of people, and of programs that the policy names, for all that makes up the site; approved automations for operational data |
| **Code** | Safe Rust, functional style, static dispatch |
| **Testing** | Contract tests with 100 % coverage |
| **Portability** | Platform-independent core + platform adapters |

## 8.18 Summary
**Summary:** Crosscutting concepts unify WhisperCMS’s architectural priorities through reproducible, type-safe mechanisms.

- Safety enforced at every layer.
- Performance ensured through zero-cost abstractions and a model-free request path.
- Extensibility achieved via sandboxed, event-driven design.
- Agent work hosted by the agent runtime and kept out of the request/response cycle.
- Determinism guaranteed by Git-based version control.
- Observability and resilience embedded in the runtime.
- Safe, functional Rust verified through contract tests with complete coverage.
- One portable core across server and admin platforms.

**Result:**
WhisperCMS behaves predictably, scales safely, and remains maintainable over time — a content engine engineered for integrity and longevity.
