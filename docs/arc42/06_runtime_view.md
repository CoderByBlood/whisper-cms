# 06 Runtime View
## 6.1 Overview
**Summary:** WhisperCMS defines explicit, deterministic runtime sequences for startup, content delivery, and administrative workflows, and runs agent tasks in a separate flow outside the request/response cycle.

WhisperCMS emphasizes **predictability, traceability, and isolation** during execution.
Each runtime flow is statically defined to prevent untrusted code from influencing core initialization, I/O, or content delivery paths.

Runtime behavior falls into five categories:
1. **Server Startup Flow** – initialization and registration of core components.
2. **Server Content Delivery Flow** – user-facing request handling and theme rendering.
3. **Admin Client Flow** – authoring, configuration, extension management, change-proposal review, and publishing, on desktop and mobile. Planned (features 41 to 59).
4. **Agent Task Flow** – agent work run by the agent runtime, outside the request/response cycle. Planned (features 67 and 68).
5. **Extension Development Flow** – building and testing a plugin on an author's computer, outside any site or server.

Flows are described by role. Technology selections are recorded in sections 04 and 09.
The flow diagrams are generated from PlantUML sources in `docs/flows/`; change the source and run `cargo make generate-diagrams` rather than editing the SVGs.

## 6.2 Server Startup Flow
**Summary:** The server runtime initializes by establishing configuration, synchronizing repositories, and registering extensions for sandboxed execution.

### **Primary Actors**
- **User / Administrator**
- **CLI / WhisperCMS Server Process**
- **Git Repository**
- **Content Index**
- **Extension Host**
- **Web Server**
- **Ingress Controller**

### **Sequence**

![WhisperCMS Server Startup](../diagrams/WhisperCMS-Flow-Server-Startup.svg)

1. **Start CLI or Server Process**
   - Entry point via the WhisperCMS command-line binary.
   - Finds the local instance settings file (`--settings`, then `WHISPER_SETTINGS`, then the platform's default location) and applies overrides from options and environment variables, in that order. `whisper init` creates the file and a new site repository.

   The full rules are in [docs/guide/configuration.md](../guide/configuration.md).

2. **Repository Initialization**
   - If no local Git repo: clone from remote (a local path or an `https://` address; SSH is refused, TD-17).
   - If existing: verify integrity and update, as `whisper pull` and `whisper integrity` do (see Pull below).
   - Verify that every new commit is validly signed and that its signer is authorized by policy for the paths it changes. An unauthorized commit is refused and reported, and the server starts on the last verified commit: the use case `verify_environments` checks each environment branch without contacting the remote and moves one at a refused commit back.

3. **Configuration Validation**
   - Parse and validate `site.toml` from the site repository against its schema. It is loaded once; the running instance never changes it.
   - Report every problem with its file, line, and column, and exit with status 78 before any other work if the configuration is missing or invalid.
   - Compute the configuration fingerprint, a hash of the values that does not depend on formatting, so instances of one site can show they run the same configuration.
   - Load the policy in `policy/` the same way: validate the TOML and Cedar files, compile them once, and compute the policy fingerprint. Invalid policy also exits with status 78 before any other work. The rules are in [docs/guide/policy.md](../guide/policy.md).

4. **Extension Check**
   - Check every package in `extensions/<publisher>/<name>/` of the commit completely, as an install does: the digest of every file, the publisher's signature, the trust that the commit's policy gives the key, the manifest, the host interface, and the module (AD-073). Modules are checked four at a time, and only as many are held in memory as have 4 MiB together.
   - Compile a theme's templates: each is checked by the guard, given the escaper of every output's place, and compiled; a theme with any problem in its templates is refused with all of them, each at its file, line, and column (AD-085, AD-086). The compiled templates are kept for the life of the server.
   - Of the themes, only the one that `site.theme` names goes further. Others are checked and reported as installed. When the named one is not installed, is no theme, or is refused, that is a warning, and the built-in pages show the site (AD-096).
   - Decide what each may use: what its manifest requests and the policy grants (AD-079). Without something that it requires, it is refused.
   - Read and check the settings that the commit has in `settings/` for each that declares some, for every environment. Mistakes in those of the served environment refuse the extension; mistakes for another are a warning (AD-115).
   - Prepare its module, and call its entry point `whispercms_start` once, if it has one, in the sandbox and under the ordinary limits. If that fails, it is refused.
   - A package that is refused is left out and reported as a warning with its reason; the site is served without it.

5. **Content Ingestion**
   - Scan content directories: `content/posts/`, `content/pages/`, the folder of each content type `site.toml` declares, and the term files in `content/taxonomies/`, never following links and ignoring names that start with `.`; a folder of an undeclared type is refused.
   - Split metadata (front matter) from the content body: the first line chooses TOML (`+++`) or YAML (`---`), and sizes are checked before anything is parsed.
   - Check each file against its kind's schema, then the whole set: unique slugs and paths, authors who are admins in the policy, and a page hierarchy without loops, at most 10 levels deep. Every problem is reported with its file, line, column, and fix; `whisper validate` runs these checks today (AD-050, [docs/guide/content.md](../guide/content.md)).
   - Update the content index with structured data and metadata. The index is derived: a full rebuild from Git is always possible and yields the same result as incremental ingestion.
   - `whisper rebuild-index` runs this step today, as a full rebuild (AD-051): it refuses unless the repository holds a verified checked-out commit with no unfinished update and no uncommitted change under `content/`, `policy/`, `extensions/`, or in `site.toml`; checks the content of that commit, read from Git objects; writes every item and its places in every list; and commits them together with the commit, the schema version, and the time zone. A refusal or failure leaves the previous index as it was. Each item is stored with the moment from which visitors see it, from its status, its date, and the pages above it (AD-052). A running server brings its index to a later commit without a rebuild (below, *Updates While Running*).
   - What visitors see is decided at query time: `application::visibility::Visitors` compares each item's visible-from moment with a moment the caller supplies, and answers a hidden item as a missing one. `whisper content list --at MOMENT` shows it for administration.
   - Custom fields are parsed by type and checked against their declarations, and references against the whole content set, before anything is written. Each visible item's queryable values are written in its kind's order, so a sort or one condition reads one list from the moment on until its page is full, and several conditions meet their matches; a query is checked against the kind's fields first (AD-054, AD-055).
   - Terms are resolved at rebuild: each reference in front matter becomes a term path, each post without a category gets the default one, and each assignment is stored with the term's ancestors, so an archive of a term holds the items below it with no walk at query time. Archives and filters are answered from a moment like every other visitor query, and `whisper taxonomy list --at MOMENT` shows each term's visible counts (AD-053).
   - Addresses are computed at the check and the rebuild from the permalinks: a collision or a reserved shape is a content problem, and the rebuild stores the address of every item, term archive, and listing by key with what it names, so a request needs no scan (AD-056, AD-057).
   - Automatic redirects are derived at the rebuild too: the first-parent line of the checked-out commit is read through the `SiteRepository` port (`line`, `changed_files`, `read_blob`), only the files whose items may have left an address are read, and each address visitors could have seen that no longer names its item, archive, or listing is stored with what had it and the commit since which it does not. The declared redirects are stored beside them (AD-058).
   - Every body is inspected at the check and the rebuild through the `ContentMarkup` port: HTML the site does not permit, a body over a limit, and a link to a content file that does not exist are content problems, with their line and column (AD-060, AD-061).

   - A theme that has a parent is checked with it when both have been checked alone. Of the pair that shows the site, one resolved theme is made: one set of compiled templates, one table of assets, one list of offers, and the settings of both. The parent's module is prepared and tried, under the parent's name and grants. A pair that does not fit is a refused child: the server starts, warns, and shows the built-in pages (AD-135, AD-136).

6. **Extension Registration**
   - Take the Plugins and Themes that were loaded in step 4, and no others.
   - Register Plugin event subscriptions and endpoint routes, Theme page routes, and, from feature 67 on, declared agents.
   - The event bus is built from the loaded extensions: each subscription in a manifest, those of the extensions that `site.plugin_order` names first and in its order, then the others in the order of their names (AD-101). A subscription to an event of requests is left out, with a warning, when the extension requests `observe-requests` as optional and is not granted it (AD-083).

7. **Web Server Bootstrapping**
   - Give the web server the active theme with its routes, and the table of the Plugins' endpoints, with the secrets that their proofs need. A missing secret is a warning, and that endpoint answers 503 (AD-107). A route of the theme at a fixed address that content has is a warning: content wins (AD-091).
   - Start the event bus and tracing layers. The handlers of `system.started` run, each within the limits of one invocation, before the server announces that it is ready and answers anyone.
   - Bind network ports and start the ingress controller. This comes last: until then nothing listens, so a server that cannot start never answers.

`whisper serve` runs this sequence today, but for registering agents (steps 6 and 7): it clones the repository if there is none yet, and never pulls; verifies every environment's commits; checks integrity; loads the configuration and the policy of the served commit; checks, prepares, and tries the extensions; builds the event bus from their subscriptions; opens the index, updates it when it is of an earlier commit with the same configuration, or else rebuilds it; empties the folder media are delivered from; and listens (AD-064). Each step runs in a span and is reported, and the first that fails ends the start with the exit status of the command that checks the same thing. Only a clone needs the remote. A first start that was ended before its first pull was complete is gone on with by the next one. The report ends with the *state fingerprint*, over the environment, the commit, the configuration, the policy, the loaded extensions with what they are granted, and the content of the index, so two servers can show that they give the same answers.

8. **Ready State**
   - WhisperCMS listens for incoming requests.
   - System guarantees that no extension is called for a visitor before the server is fully initialized: the only handlers that run before are those of `system.started`.
   - From feature 67 on, the agent runtime accepts agent tasks only from this point.

**Key Properties:**
- Deterministic startup order.
- The only untrusted code that runs during initialization is an extension's `whispercms_start`, in the sandbox, within its limits, and after its signature and its capabilities were checked.
- An extension whose signature, manifest, or module fails validation is not registered.
- Git provides a verifiable system baseline at runtime start: only signer-verified commits are served.
- The secrets store is not opened during startup. It is opened when a trusted component first needs a secret, such as the Git remote's token, so an instance with no secrets needs no protection key. The commands that manage secrets are described in 6.8.

### **Stopping**
Ctrl+C, or the system's request to end, closes the listener, so new visitors are refused, and gives requests in progress up to 30 seconds. At the same moment the handlers of `system.stopping` run, once, on a thread that may block, and the server waits for them as for the requests, within the same 30 seconds. It also waits, within that time, for the handlers of `response.sent` of every request that was answered. A second one ends the wait. A signal before the server listens ends the process at once: every store is replaced in one transaction, and a clone is made beside its place and renamed, so the next start finds nothing half-made.

### **Updates While Running**
A server follows its own repository, and visitors notice only the new content. How somebody brought a commit there makes no difference.

1. **Look.** Once a minute, and at once after a fetch, the follower reads the heads of the environments' branches. If none has moved, that is all. A look contacts nobody.
2. **Verify.** New commits are verified as in step 2 of a start. A branch goes back to the last commit before one that is refused.
3. **Decide.** The newest verified commit is taken up as a whole, or not at all. Something waits, and the log and the metrics say why, if the commit changes `site.toml`, `policy/`, `extensions/`, or `settings/`; if its content is invalid; if a commit was refused; or if the branch is behind what is served, was rewritten, or is gone.
4. **Update.** The changed files and what depends on them are checked and made again, the rules between all items are applied, and the records that differ are written into the index in one commit (AD-160).
5. **Exchange.** The next request gets the new state. Requests that have begun keep the one that they began with (AD-161). A sitemap that is being written for the former content is given up, and begins again.
6. **Tell.** The teller compares what visitors found before with what they find now, sends `content.changed` to the plugins that follow the content, and notes up to where it told them (AD-164). It does the same when the moment of a scheduled item comes, and after a start.
7. **Tidy.** 10 seconds after the last change, or after 20 of them, the index is merged into one piece. New commits wait meanwhile, so if the last tidying took more than 2.5 seconds, it is quiet for four times as long as that before the next.

**A notice.** If the server is set up for it, the host of the repository sends a message after a push to `/_whisper/repository/notice`. The server checks its proof while it reads it, keeps nothing of it, answers, and wakes the fetcher. A fetch only gets commits; the follower does the rest. After a failure the fetcher tries again after 1, 2, 4, 8, 16, and 32 minutes, and then waits for the next notice. Without a notice it contacts the remote only once, after the start, to say in the log whether there is something new (AD-162).

**A commit that changes configuration, extensions, or policies** is served by a second instance in the same process (blue-green). A running instance never changes its configuration. The thread that looks makes one swap at a time (AD-167):

1. A new index folder is taken. It begins as a copy of the present one if the settings that shape the index are the same (AD-168, AD-169).
2. The steps of the startup flow run on the verified commit, on a thread of their own, for at most 30 minutes.
3. The swap goes on only if no extension is refused that was not refused before, unless the commit withdraws it: then it goes on without that one, with a warning (AD-173). It also goes on only if the certificate in use is for the host of the new site (AD-171).
4. The new plugins get `system.started`, and the sitemap is written.
5. One page of each kind is made. One that the present instance shows and the new one does not ends the swap (AD-170).
6. The folder is noted as the present one, and the instance is exchanged. Each request takes its instance once, at its beginning, so none sees two.
7. The former instance answers the requests that it has. After the last, after 10 minutes, or when it would be the third to wait, its plugins get `system.stopping`, and its memory and its folder are given back. A download goes on, as it holds only its file.

If a step before the exchange fails, the new instance and its folder are dropped, and nothing changes for visitors. The commit waits, and all after it. A failure that can pass is tried again after 1, 2, 4, 8, 16, and 32 minutes, any other with the next commit.

**A start whose newest commit cannot be served**, for a reason in that commit, serves the one that `ops/served.toml` names, if it is of the same environment and lies between the trusted commit and the head of the branch. It says so, and the commit counts as a failed swap (AD-172).

### **Keeping a Certificate**
Which of the four ways a site is served follows from the settings, and a way that would serve other machines in plain text does not exist (AD-070). For the two with a certificate, a thread of its own takes one step at least every 30 seconds.

![Keeping an Automatic Certificate](../diagrams/WhisperCMS-Flow-Server-Certificate.svg)

1. **One's own certificate:** the files are read and checked (names, time, key, chain, and who may read the key). At the start a failed check ends the server. Later it changes nothing but a warning, and files that changed and pass are in use within a minute.
2. **An automatic one:** the kept certificate is used if it fits. Otherwise the ports are open, the site is not served, and the authority is asked. The count of attempts and the next moment are kept *before* each attempt, so that neither a failure nor a restart can ask too often: after 1, 10, and 100 minutes, and then daily, or hourly while there is no certificate.
3. **Renewal** begins when a third of the certificate's life is left, or earlier when the authority advises it.
4. **A stop** does not wait for the authority.

## 6.3 Server Content Delivery Flow
**Summary:** The server handles HTTP requests through controlled routing, event dispatch, and template rendering while maintaining sandbox isolation. No model interaction takes place in this flow.

### **Primary Actors**
- **End User (Browser)**
- **Ingress Controller**
- **Web Server**
- **Theme Handlers**
- **Plugin Handlers**
- **Event Bus**
- **Extension Host**
- **Persistence Layer (content index + Git)**

### **Sequence**
`whisper serve` runs this flow today for `GET` and `HEAD`. Requests to endpoints of plugins have [a flow of their own](#610-a-call-to-an-endpoint). Form submissions come with a later feature. [One contract](../../specs/025-theme-runtime/contracts/http.md) lists the answers of pages and assets, and [another](../../specs/026-plugin-response-proposals/contracts/http.md) what plugins can change of them.

![WhisperCMS Server Delivery](../diagrams/WhisperCMS-Flow-Server-Delivery.svg)

1. **Ingress Validation**
   - A connection is encrypted first; one for a host that is not the site's ends in the handshake. On the plain port, every request but a proof for the certificate authority is led to the same address over HTTPS.
   - The ingress controller receives the HTTP request, and takes the visitor's address from the connection or, when that is a trusted proxy, from `X-Forwarded-For` (AD-069).
   - It checks in a fixed order, and the first that fails decides the answer: the visitor's allowance (429), over HTTP/2 the number of headers (431), the form of the host (400), repeated headers (400), a host that is not one of the site's, over HTTPS (421), the length of the address (414), the size of the body (413), and the method (405). Another website's advance question is answered before the method is checked (204). The health address is exempt from the allowance. [The contract](../../specs/019-ingress-controller/contracts/http.md) lists every answer.
   - What passes goes to the web server as `Admitted`; a request that was refused has asked the site for nothing (AD-068).

2. **Routing**
   - The host resolves the address, in a fixed order: the health address, media, the theme's assets, the sitemap, `robots.txt`, and `/favicon.ico` (AD-153), what the content index has, redirects included, the addresses of the theme's own, and *not found* (AD-091). What it finds is a page kind, such as a post or an archive.
   - The page kind chooses the route of the active theme, which its manifest lists; `fallback` answers every kind without a route of its own.
   - Everything below `/_whisper/` is decided before: it is the server's own, an endpoint of a Plugin, or not found, and no theme learns of it (AD-105).
   - A Theme handling a form submission, which comes with a later feature, validates the visitor input and may turn it into a change proposal; it never writes directly. Visitor personal data in the submission goes only to the operational store.

3. **Event Dispatch (Request Stage)**
   - Event Bus emits typed request events.
   - Plugins subscribed to those events handle them in their sandboxes, under the host's execution budget.
   - Today every admitted request is taken through the phases of `RequestPhases` (AD-081). In *observe*, the web server finds what is at the address; in *propose*, the handlers of `request.received` and `content.resolved` run, in this order, before the page is made; those of `response.answering` run at the end of *answer* (AD-094). Facts are gathered only when some handler subscribes. Their data passes only listed headers (AD-083). They share 40 million units and 50 ms of processor time in equal shares, and end after 1 s by the clock (AD-158).
   - What they propose is checked at once: a handler learns from a number whether its proposal was taken. The proposals of a handler that fails are dropped (AD-097).
   - A handler may emit events of its plugin, each checked at once against the manifest. When all handlers of the current event have ended, the bus sends them, before the next event: in the order in which they were emitted, each to those who listen in the order of plugins (AD-102). These calls share what the emitting handler left of its own share (AD-104), and only plugins with `observe-requests` hear of them. What they propose counts like any other proposal of this phase.
   - Then the first status or redirect that the theme accepts is decided (AD-100). A redirect is the answer. With a status, the theme's page for *not found* is made, with that status, and it is told nothing of what was found. Media, assets, and the site's own redirects are never affected.

4. **Content Resolution**
   - The request's path is parsed and resolved against the content index at the current moment (AD-056): a malformed path is refused before any lookup; a trailing numbered page is split off; the rest is looked up by its folded key, or read as the shape of a date or author archive; the target is found only while visitors see it. A request written otherwise than the canonical address is redirected there. When visitors see nothing at the address, the redirect `site.toml` declares from it, or from the nearest address above it, applies; then what had the address in an earlier commit, if visitors see it; a chain is followed and answered with its last address (AD-059). Anything else is not found, a hidden item included. `whisper address resolve` runs this step today.
   - The home address leads to the latest posts, also when there are none, or to the page that `[front_page]` names while visitors see that page; the posts are then at the address of a second page (AD-130).
   - A file of `media/` at the served commit comes before anything else at its address (AD-064). Its first visitor has it written out of Git to `cache/media/` in the site directory, named by its blob; from there it is sent in pieces of 64 KiB, whole or in part.
   - `/_whisper/` below the server's root, whatever the base address, is the server's own: `/_whisper/health` says whether it accepts requests, and no content, redirect, or base address may use it.
   - The search address, `/search/` unless the site says otherwise, reads the search `q` from the query. The search takes one of its places or waits for one (AD-122), then the index finds which items are visible, and among them those with the words; the domain scores them, and one page of them is what the theme's route `search` or the built-in page shows. When there is no place in time, the answer is 503 with `Retry-After`. `/?s=` leads there.
   - An address that ends in the word for feeds, `/feed/` unless the site says otherwise, names the feed of the page before it (6.12).
   - Server queries the content index for relevant content, metadata, and taxonomies.
   - Content events are dispatched to the plugins.
   - Where content refers to visitor data by pseudonymous identifier (for example an approved comment), display data is joined from the operational store.

5. **Rendering**
   - The item's safe HTML is read from the index, where a rebuild put it, once the moment from which it is right has come (AD-123). Before that, or for a moment given in a command, the item's body becomes safe HTML at that moment (AD-060, AD-061): the body is read from the index; its Markdown becomes HTML; limits are checked, each link to a content file is replaced by the item's address or, when visitors do not see the item, by its text alone, and headings get their anchors; the sanitizer comes last. The result is the same for the same commit, item, and moment. `whisper content render` runs this step today. A server keeps the result in memory with the interval in which it is valid, and reuses it for every moment inside (AD-066).
   - The theme's handler gets the request and, when it asks, what was found. It may look up more published content, up to 20 times, from the same index and for the same moment (AD-093). It runs in a sandbox with places of its own, apart from those of plugins.
   - It answers with a template and its context, or a redirect. It can leave the choice of the template to the host, which takes the first name of the hierarchy that the theme has (AD-131). For a child theme, both the names and the assets are those of the resolved theme; nothing asks for a parent while a request is answered (AD-135). A context refers to values of the host by their paths, such as `found.item.body`, so HTML never passes through the module (AD-092).
   - Templates also get `menus`: what each location that the theme declares shows. The menus of the site are prepared at the first page after a start and kept beside the rendered items; they hold until the next item appears that one of them could show. For a page, only the entries to mark and the accepted entries of plugins are made anew (AD-139). A theme without locations, and a feed, get none.
   - And they get `regions`: the widgets in each region that the theme declares, each with a plain form in HTML and its values (AD-142). Those of WhisperCMS are prepared with the menus and hold as long. Those of plugins are proposed before the page is made, judged by one function for the page and for the report, and put at every place where the owner has them. A theme without regions, a feed, and a built-in page get none.
   - The components in an item's body have their plain form in the index already, with the places of their uses. Before the template is rendered, each whose tag has a template in the theme, or in its child, is rendered with that, from the inside out; one that fails keeps its plain form, and the page goes on (AD-146, AD-147). A body without components, a theme without such templates, a feed, and a built-in page skip this.
   - The pictures in an item's body have their size and variants in the index already. The media of its front matter get their addresses when the page is made, from the names and the declaration of the provider, without a call to it or to its service (AD-150). A medium of a library that cannot be used has no address: a picture is its text, and a file its name.
   - Templates also get `discovery`: the page's canonical address, what search engines may do with it, and the site's icon, each alone and as lines for the head. A feed gets none. If a plugin proposes another canonical address, it takes the place of the one in the page (AD-155).
   - Every answer of a site or an environment that is kept out of search engines has `X-Robots-Tag: noindex, nofollow`, added at the one place that all answers pass (AD-154).
   - The host renders the associated precompiled template (AD-084): every value is escaped for its place, cleaned HTML is shown as it is, and a rendering stops with a reason, template, line, and column when it would be larger than 8 MiB or do more work than its budget. `whisper theme render` runs this step alone, with a context from a file.
   - A handler that fails, an answer that is refused, and a rendering that stops are one failure of the theme, and nothing of the page is sent. The visitor gets the built-in page of the same content, or a short error page at an address of the theme's own (AD-096). While the theme is in quarantine or has no free place, it is not called, with the same result.
   - The page is sent with safe default headers, which the theme can only make stricter, and an `ETag`.

6. **Event Dispatch (Response Stage)**
   - `response.answering` is handled at the end of *answer*. Its handlers may propose headers and insertions.
   - In *apply*, the host takes all proposals of the request in the order of the plugins and gives each a decision: the theme's rules discard it, its condition does not hold, the page has no such place, something else is there already, or it is applied. Headers are added by a rule of each; insertions go to the four places of the finished page, at most 128 KiB together. Entries for menus are proposed before the page is made, and one function decides them, for the page and for the report alike. Scripts of plugins are added to no policy of the theme.
   - A built-in page takes no proposals. An answer that nobody proposed anything for costs no search of the page.
   - With `whisper serve --development`, headers of the answer name the route, the handlers, and the decisions; with `--dry-run`, everything is judged and nothing applied. Only a server that other machines cannot reach starts so.

7. **Response Completion**
   - Waits for all plugin event processing to finish or exhaust its budget.
   - The web server writes headers and body to the response stream.
   - Returns finalized response to the user.
   - *Finalize* runs when the body is dropped, written to its end or cut short because the visitor went away: on a blocking thread, the handlers of `response.sent` get the status, the bytes sent, whether they were all sent, and the time, within a budget of their own. The visitor does not wait for them; a server that stops does (6.2). At most half as many requests are finalized at the same moment as the machine can do things at once; the others wait for their place without a thread, so that this work never takes the threads or most of the processors from visitors who wait for an answer.

**Key Safeguards:**
- Extension execution isolated from core logic in WebAssembly sandboxes.
- Events are typed and time-bounded.
- No blocking or unsafe thread access to runtime state.
- No model interaction: request-path handlers cannot reach the model gateway, and the flow never waits for an agent task.
- Tracing spans capture end-to-end diagnostics for observability.

## 6.4 Admin Client Flow
**Summary:** Admin clients on macOS, Windows, Linux, Android, iOS, and iPadOS provide the same local-first administrative and authoring workflow, backed by Git synchronization.

### **Primary Actors**
- **User / Administrator**
- **Admin Backend**
- **Admin UI**
- **Git Repositories (Content and Extensions)**
- **Local Filesystem**
- **Extension Marketplace (optional)**

### **Sequence**

![WhisperCMS Admin Client Startup](../diagrams/WhisperCMS-Flow-AdminClient-Startup.svg)

![WhisperCMS Admin Client Administration](../diagrams/WhisperCMS-Flow-AdminClient-Admin.svg)

1. **Application Launch**
   - User opens the WhisperCMS admin client on a desktop or mobile device.
   - System checks for existing local instance settings.

2. **Configuration Initialization**
   - If settings exist: load configuration.
   - If not: prompt user for remote Git repository details.

3. **Repository Setup**
   - Clone or initialize local Git repo.
   - Parse the site configuration.
   - Create base configuration if missing.

4. **Console Startup**
   - Load extensions (themes and plugins) from local repo into the preview sandbox.
   - Verify package signatures, parse manifests, and verify version compatibility.
   - Display admin dashboard (core, themes, plugins, configuration).

5. **Extension Management**
   - User actions (enable, disable, configure, uninstall, upgrade).
   - Every extension change is presented for review and applied only after confirmation. Enabling or upgrading an extension also presents the capabilities it requests, including model access for its agents.
   - Each action updates local Git repo and triggers configuration parsing. Unlike a server, the admin client may reload its local preview sandbox to reflect the change.
   - Marketplace search integrates remote extension metadata if enabled.

6. **Proposal Review**
   - The admin client pulls the review branch, to which servers push the change proposals that policy holds for human approval, without visitor personal data.
   - Pending change proposals — from agents, themes handling visitor submissions, plugins, or other sources — are listed with their author, reasoning, and diff; agent change proposals include the agent task trace.
   - The administrator approves or rejects each one by committing the decision to the review branch and pushing it.
   - The server pulls the decisions, applies approved change proposals as Git commits, and records every decision in its operational store's audit log.

7. **Publishing Flow**
   - Git pull → merge → commit → push.
   - Synchronizes local configuration with remote repository.
   - Ensures all state changes are traceable and reversible.

**Key Properties:**
- No central API dependency — all actions local-first; change-proposal review travels through Git.
- Git ensures versioned configuration and reproducibility.
- The UI reaches the backend only through the UI-to-backend bridge.
- The UI is isolated from the backend and has no direct access to the filesystem or Git.
- The UI meets WCAG 2.2 AA and is localizable, including right-to-left layouts.

## 6.5 Event and Extension Runtime Flow
**Summary:** Events are the communication backbone between core, plugins, and themes.

### **Actors**
- **Event Bus** (core rules: subscriptions, phases, dispatch order)
- **Extension Host (WebAssembly Sandbox)** (runtime adapter that executes the handlers)
- **Plugin Handlers**
- **Theme Handlers**
- **Core Services**

### **Sequence**
1. The core emits a typed event (e.g., Request, Content, Response, System).
2. The Event Bus rules determine the subscribed handlers and their order from the registrations made at startup: one after another, those that `site.plugin_order` names first and in its order, then the others in the order of their names (AD-101).
3. The extension host invokes each handler in its sandbox with bounded memory and execution time: `whispercms_event(event, length)`, within its share of the budget (AD-081).
4. The handler reads the event data with `read`, as canonical JSON (AD-082), and may call the host interfaces its capabilities and its phase allow.
5. A Plugin handler makes response proposals with `propose`, and tells other plugins what happened with `emit`; a Theme handler issues render and write commands. Either may submit change proposals, which the core decides through the policy engine (see 6.6, step 6).
6. The host validates each proposal when it is made, and what a Theme handler returns. Calls outside the granted capabilities are denied and logged.
7. The core waits for the handlers of that stage to complete, or to exhaust their budget, before proceeding to the next stage.
8. Before it proceeds, it sends the events that the plugins of this stage emitted: `whispercms_event` with the number 7, and as data only the values that the listener's manifest names (AD-102, AD-103). Their handlers cannot emit.

**Properties:**
- Typed events and commands instead of imperative callbacks or global hooks.
- Supports local reasoning and verifiable event flow.
- Phase rules prevent re-entrant dispatch and feedback loops.
- A handler that exceeds its budget is terminated and its response proposals are discarded.
- A handler that fails or runs out of its share counts towards quarantine; one whose extension is in quarantine, or that finds no free place, is skipped, and its share goes to no one. Each dispatch runs in the span `whisper.extension.dispatch`, and each handler is counted in `whisper.extension.handled` with its event and outcome.
- How one invocation runs, for `whispercms_start` and for each handler, is this: ask whether the extension is in quarantine; wait for one of the places, of which there are as many as processors and at most 16, up to 1 s by the clock (AD-158); make a new instance with only the functions of the host interface; run it in portions, looking at the clock between them; drop the instance; and then write its lines, count, and note the failure or success for the quarantine (AD-078, AD-080).
- Handlers in this flow cannot reach the model gateway.

## 6.6 Agent Task Flow
**Summary:** Agents run as tasks scheduled by the agent runtime. Agents interact with models only here, never in the request/response cycle.

### **Actors**
- **Agent Runtime**
- **Agent (in the extension's WebAssembly sandbox)**
- **Model Gateway**
- **Model**
- **Policy Engine**
- **Core Services**
- **Git Repository**

### **Sequence**
1. **Trigger**
   - An event or command outside the request path matches a trigger declared for an agent.

2. **Schedule**
   - The agent runtime queues the task and applies the agent budget and concurrency limits.

3. **Run**
   - The extension host invokes the agent in its extension's sandbox.

4. **Model Interaction**
   - The agent sends model requests through the model gateway.
   - The gateway checks the agent's model capability and policy, applies usage limits, and attaches credentials that the extension never sees.
   - Model output is returned to the agent as untrusted data.

5. **Propose**
   - The agent submits change proposals; it has no other way to change anything.
   - The core validates each change proposal against schema and policy and records it, with its author and reasoning, in the operational store.

6. **Decide**
   - The policy engine decides each valid change proposal: apply automatically, require human approval, or reject. Approval policies are declarative, versioned in Git, and created only by humans.
   - A change proposal that no policy covers requires human approval. The server pushes it, without visitor personal data, to the review branch, where an administrator approves or rejects it from an admin client (see 6.4).
   - Every decision is recorded with the policy or person that made it.

7. **Apply and Record**
   - Approved changes are committed to Git under the extension identity.
   - These commits follow the same branch and promotion rules as any other change.

8. **Serve**
   - Once the committed changes are ingested into the content index, they are available to the request path like any other content.

9. **Trace**
   - The trigger, model interactions, change proposals submitted, and outcome are recorded.

**Failure Handling:**
- If the model is unavailable, a budget is exhausted, or a change proposal fails validation, the task ends and the failure is logged. Rejected change proposals are never applied.
- A failed or slow agent task has no effect on content delivery.

**Key Properties:**
- No step of this flow runs inside a request/response cycle, and no request waits on it.
- An agent holds no privilege beyond the capabilities granted to its extension.
- Without a configured model, agent tasks cannot complete; all other flows are unaffected.

## 6.7 Error Handling and Resilience
**Summary:** Error handling follows the “fail-fast, isolate, recover” principle.

- **Typed errors** ensure contextual error propagation.
- **Circuit breaking** prevents cascading failures from external calls that a running server makes repeatedly: today services of plugins and the Git remote (AD-162), and from feature 68 on model endpoints. A call made once for a command or a start has a time limit instead.
- **Tracing** captures spans for structured logging and observability.
- **Recovery:** Failed extension execution, including agent tasks, is contained and logged; core continues processing safely.
- **Verification:** Configuration, content parsing, and persistence operations validated before commit.

## 6.8 Security and Policy Enforcement
**Summary:** Runtime safety is maintained through layered enforcement mechanisms.

| Layer | Enforcement Mechanism |
| ----- | --------------------- |
| **Ingress** | Ingress controller validates request safety (allowance, host, headers, sizes, CORS, method); nothing else can make a request that the web server answers (AD-068). |
| **Transport** | TLS for every connection from another machine, unless the settings say that a named proxy encrypts; then only that proxy is answered (AD-070). |
| **Core Execution** | Policy engine evaluates authorization policies before sensitive actions and decides every change proposal; uncovered change proposals require human approval. Unknown and disabled identities, and actions outside an identity kind's allowed set, are denied before the engine is asked. Each decision names the identity, the action, the deciding rule, and the policy fingerprint. |
| **Extension Host** | Package signatures verified on install and every load; WebAssembly sandbox enforces isolation; capability-based access to host interfaces. |
| **Model Access** | Model gateway is the only route from an agent to a model; denied on the request path; subject to capability, policy, and usage limits. |
| **Persistence** | Git cryptographically secures commits; a server serves a commit only after verifying its signature and that its signer is authorized for the paths it changes, so direct pushes cannot bypass roles. Pulls only fast-forward, so a rewritten remote history is refused rather than adopted, and every object is checked against its id before it is trusted. Repository operations read no user or system Git configuration and run no hooks, filters, or programs a repository configures. Visitor personal data stays out of Git. |
| **Secrets** | Each instance's secrets store is one authenticated, encrypted file; a change to any byte is detected before any secret is used, and a wrong key is told apart from an altered file. Values are read only through `read_secret` by a trusted reader ([8.2](08_crosscutting_concepts.md#82-safety-and-isolation) lists them); no adapter, including the extension host, can depend on the store's adapter. No output, log, metric, trace, or error contains a value. |

These guarantees ensure no untrusted code can alter system behavior outside its declared scope.

### **Pull**
`whisper pull` brings the site repository up to date (AD-048; [docs/guide/usage.md](../guide/usage.md)):

1. Load the instance settings. If `<site directory>/repository` holds no repository, clone it from the `repository` setting into an empty or missing directory: fetch the remote's default branch and check out the instance's `trusted_commit` on it. Without that setting nothing is contacted, and a branch that lacks the commit is refused. A failed clone leaves nothing behind.
2. Load `site.toml` from the repository; its `[environments]` name the branches to pull.
3. Fetch every environment branch. Over HTTPS, the remote is first asked without credentials; only if it asks is `git.remote.token` of `--environment` read from the secrets store (6.8) and sent as the password of `x-access-token`.
4. Decide each branch: current, created, fast-forward, missing on the remote, or refused because the remote's history no longer contains the local commit, or contains its last verified commit only through a later parent of a merge.
5. Verify the new commits of every branch, parents first and each once (AD-049): the signature names an SSH key; the policy at the commit's first parent must give that key to an enabled admin and permit `repository.change` on every path changed; a commit that changes `policy/` must leave it valid. A branch stops at the newest commit on its first-parent line whose new history is all accepted.
6. Record the stops in `.git/whisper/verified`, then move every branch that moves in one reference transaction, so either all move or none. Fetching and moving record the references they change in `.git/whisper/references`, in a file locked while the process lives, so the next change removes the lock files that a killed process left, and no others.
7. Update the working copy to the checked-out branch, if that is at a verified commit: refuse if a tracked file was changed by hand; otherwise record the target in `.git/whisper/checkout`, delete removed files, write changed ones through temporary files and renames, write the index, and remove the record. An interrupted update leaves the record, which the next pull finishes and `whisper integrity` reports.
8. Record the `whisper.git.operation` span, the `whisper.git.operations` counter, the `whisper.git.duration` histogram, and the `whisper.git.commits` counter, with a warning for each refused commit; never a token or a file's content.

`whisper integrity` runs only the checks: each environment branch exists, every object in their histories is present and hashes to its id, each branch is at a verified commit, and the working copy matches the checked-out commit. It writes nothing and never contacts the remote. A start does the same. A second instance beside a running one does too, but reads only those files of the working copy that may have changed since an update last read them, by their size and times.

### **Secrets Store Operations**
The `whisper secret` commands find the instance and load its configuration as `whisper validate` does, so environment names come from `site.toml`. The rules and exit statuses are in [docs/guide/secrets.md](../guide/secrets.md).

- **Storing a secret (`whisper secret set`):**
  1. Read the value from standard input, or from a prompt that does not echo; never from an argument.
  2. Get the protection key from the configured source. With the platform source, the first secret stored creates the key.
  3. Take the exclusive lock `secrets/lock`, open the store, and check the key against the key check in its header.
  4. Decrypt and authenticate the store, add or replace the secret, and seal it again with a new random nonce.
  5. Write a temporary file, sync it, rename it over `secrets/store`, and on Unix sync the directory, so a crash leaves the old store or the new one.
  6. Record the `whisper.secrets.operation` span and the `whisper.secrets.operations` counter, with the environment and name but never the value.
- **Re-keying (`whisper secret rekey`):** with the platform source, a new key is saved beside the current one as a pending entry, the store is re-sealed under it, and only then is the pending key made current. If the re-key is interrupted, the next command that opens the store finds that the pending key opens it and finishes the re-key. With `--new-key-file`, the store is re-sealed under the key in that file, and the operator then points the settings or variable at it. Either way the old key no longer opens the store.

## 6.9 Extension Development Flow
**Summary:** An author builds a plugin or a theme into a package folder and tests it against the server's own checks and sandbox, on their own computer. No site, server, network, or key is used.

### **Actors**
- **Author**
- **`whisper`** (the CLI: `extension new`, `build`, and `test`)
- **Compilers** (`cargo`, or Node.js with AssemblyScript and Binaryen)
- **Module Checker** and **WebAssembly Sandbox** (the host's own)

### **Sequence**

![Building and Testing an Extension](../diagrams/WhisperCMS-Flow-Extension-Build.svg)

1. **Start**
   - `whisper extension new FOLDER --id publisher/name --language rust|assemblyscript` writes a starter: the project's settings, a handler of `request.received` that logs the path, a test file, a README, and `.gitignore`. With `--kind theme` it is the default theme under another name (AD-132): one handler that leaves the choice of templates to the host, templates, a light and a dark mode, and two small sites to test with. A folder that exists and is not empty, or an invalid identity, writes nothing.
   - The starter's SDK is the repository at the tag of this version of `whisper`, or a local checkout with `--sdk PATH` (AD-090).
   - With `--parent PARENT` instead of a language, it writes a child theme, which has no code. Each command finds its parent in the folder that is named, in the site, or, for the default theme, in the program. `build` then starts no compiler, and `test` answers with the two as one theme (AD-136).

2. **Build** (`whisper extension build`, in the span `whisper.extension.build`)
   - The language comes from the project: Rust with a `Cargo.toml`, AssemblyScript with a `package.json`. Both, or neither, is refused.
   - The settings are read: the identity, name, and optional capabilities from `[package.metadata.whispercms]` or the `"whispercms"` object, and the version, description, licence, and home page from the package itself. Each is checked as the manifest checks it.
   - The project is compiled through the `Toolchain` port. Rust is built with `cargo rustc --release --lib --target wasm32-unknown-unknown`, which compiles what the plugins of a workspace share once, with `--locked` only when the project has a `Cargo.lock`, so a new project's first build writes one and later builds keep to it; flags from the environment and compiler wrappers are left out. AssemblyScript is compiled twice: once to find the handlers among its exports, then with generated entry points; Binaryen then runs its initializer at build time, so the module has no start section, which the host refuses. The compiler's own output is shown as it came.
   - The settings that a site can give the extension come from `setting!` in Rust, and from `whispercms.settings` in AssemblyScript, for which the build writes `assembly/settings.ts` with typed classes. They are checked as those of a manifest.
   - The module is checked with the host's `ModuleReader` and the host interface's rules, so the build refuses what a site would, with the same reason.
   - The manifest is composed (AD-088): its events from the handlers, or a theme's routes, its capabilities from the module's imports, plus `observe-requests` for events of requests, each `required` unless the settings name it optional. It is written in a fixed order, then parsed and checked as `whisper extension validate` does.
   - `extension.toml`, `module.wasm`, and a theme's `templates/` and `assets/` are written to the package folder, `package/` by default. A list of files and a signature there are removed, as they no longer match; any other file stops the build. It never seals or signs.

3. **Test** (`whisper extension test`, in the span `whisper.extension.test`; or `cargo test` with `whispercms-test`, which runs the same command)
   - The package is checked as a server checks it, but for its list of files and its signature, and every test file is read and compared with the manifest. A refusal stops everything before anything runs.
   - Each test starts from a fresh state: its grants, decided by `Access::decide` as a server decides them, a new quarantine record, and `whispercms_start`, when the module exports it.
   - The settings that a test gives are checked as those of a site. A test can also name those that must be refused, and then nothing runs.
   - Each step's event is made by the host's own constructors and runs through the invocation path of a server, within the budget a server with this one plugin would give. The plugin's warning and error lines go to standard error, as a server writes them.
   - A step of a theme's test asks for an address of the small site that the test file names. The harness checks and indexes the site as a server does, and answers through `themes::answer`.
   - What happened is compared with what the step expects, and only what it expects. Every difference is shown with its file, test, step, and field. The exit status is 0 when everything holds, and 1 when a test fails.

4. **Publish**
   - The author seals and signs the package folder, and `whisper extension validate` and `install` check it as any other package.

**Key Properties:**
- The harness is the server's own path with one plugin and chosen grants, so a plugin behaves alike in a test and on a server (AD-089).
- The harness runs unsigned packages only in `whisper extension test`; `serve` and `install` still require the publisher's signature.
- The same sources give the same manifest on every platform, and the same module on every build of one platform (TD-52).
- A test file gives the same result on every platform when it expects `over-budget` of a runaway handler.

## 6.10 A Call to an Endpoint
**Summary:** A service or a program calls an address of a plugin. Nothing of the plugin runs before the whole message is there and its sender is proven.

### **Actors**
- **Caller**: a service that sends messages, or a program or browser that reads
- **Ingress Controller**
- **Web Server**
- **Event Bus**
- **Plugin** in the sandbox

### **Sequence**

![WhisperCMS Call to an Endpoint](../diagrams/WhisperCMS-Flow-Server-Endpoint.svg)

1. **Ingress.** Every check is as for a page. Only the last one, of the method, asks the table of endpoints: a registered one goes on; otherwise the answer is 405 with the methods there are, or the server's own 404.
2. **The message.** Without a thread or a place, the web server refuses what it can before it reads: an endpoint without its secret (503), a length over the limit (413), and a proof that is wrong whatever the message is (401). Then it reads, within 30 seconds (408) and within the memory for one caller and for all (503), and checks the proof of the whole message (401).
3. **A place.** The request waits up to one second for one of the places of endpoints, without a thread, and else gets 503.
4. **The phases.** `request.received` is handled as for a page, without the query. Then, in the phase *endpoint*, the handler gets the request and the message, may write to the log and emit events, and answers. The events it emitted are handled, then `response.answering`. No proposal is applied, as there is no page.
5. **The answer** is checked as a whole before any of it is sent (AD-108). A handler that fails gives a plain 500 with a reference, and counts towards quarantine, in which the endpoint answers 503.
6. `response.sent` is handled as for a page.

[The contract](../../specs/027-plugin-endpoints/contracts/http.md) lists every answer.

## 6.11 A Call to a Service
**Summary:** A plugin hands over a call, and WhisperCMS makes it after the handler has ended. What came of it is told to a handler of its own. No page waits for it.

### **Actors**
- **Plugin** in the sandbox
- **Event Bus** and its queue of calls
- **Outbound Network** (`adapter-outbound`)
- **Service** on the internet or, if granted so, in the own network

### **Sequence**

![WhisperCMS Call to a Service](../diagrams/WhisperCMS-Flow-Server-Service.svg)

1. **Handing over.** The handler names a service of its manifest, a method, a path, headers, a message, and a note. The host checks all of it at once: the grant, the rules, the phase, and whether there is room. The handler learns whether the call is taken. If the handler fails later, its calls are dropped, as its events are.
2. **The queue.** One thread takes what is due. Plugins take turns, and each has its share of the calls, of memory, and of the calls in a minute, so none can use what others have. A service that failed 5 times in a row is left alone for 30 seconds, then for longer, up to 10 minutes.
3. **The attempt.** The name is looked up, addresses inside the own network are dropped unless the grant permits them, and the connection goes to one that is left (AD-110). With a proxy, that one leads to the host (AD-113). The host proves its name before anything of the call is sent. The key is added last. One attempt takes at most 30 seconds.
4. **Repeats.** What did not reach the service, and what may be sent twice, is tried again after 2 and 10 seconds.
5. **The outcome.** The plugin's handler for outcomes gets the answer or why there is none, with the note. It may hand over further calls, at most 5 that each follow from the one before. An answer with the key in it is withheld.
6. **At a stop** no further call begins, and the log says how many are lost, for each plugin (TD-53).

**Waiting.** The handler of an endpoint may wait for an answer instead, if the grant says so. It is stopped in the meantime and gives its places back, so others are handled (AD-111). All its waiting takes at most 2.5 seconds, such a call is not repeated, and at most 8 handlers wait at a time.

[The contract](../../specs/028-outbound-network/contracts/services.md) has every rule and limit.

## 6.12 A Feed
**Summary:** A reader asks for a feed of the site. The theme can make it, plugins can add to it, and there is always one of WhisperCMS's own. Nothing that is not a correct feed is sent.

### **Actors**
- **Reader**: a program that asks for the feed again and again
- **Web Server**
- **Event Bus**, with the handlers of plugins
- **Application** (`application::feeds`)
- **Theme** in the sandbox

### **Sequence**

![WhisperCMS Feed](../diagrams/WhisperCMS-Flow-Server-Feed.svg)

1. **The address.** The ending is taken off, and the rest is resolved as for a page (AD-124). The home address, the listing of a type, a term, and an author have a feed as long as visitors see their page; the site's own is always there. Where a redirect leads to such a page, the feed's address leads to its feed.
2. **The events** are those of a page, and say which format it is. A status or a redirect of a plugin that the theme accepts is the answer, and no feed is made.
3. **A place.** Feeds and searches share the places for costly requests (AD-129). Without one in time, the answer is 503 with `Retry-After`.
4. **The items.** The newest visible items with a date are read. Their HTML comes from the index (AD-123), and its addresses become whole ones, as readers show it elsewhere.
5. **The theme.** If it has a route for this feed, its handler names a template of XML (AD-127). The finished feed is read as a whole and checked (AD-126). Any failure counts towards quarantine, and the reader gets the built-in feed; at an address of the theme's own, there is none, and the answer is 500.
6. **Additions of plugins** go into the theme's feed, and into the built-in one while the theme works. The feed is then checked again. If it were wrong with them, it is sent without them, and the log says so.
7. **The answer** has the type of its format and an `ETag`, so a reader who has it already gets 304 without a body.

[The contract](../../specs/031-feeds/contracts/http.md) lists every answer.

## 6.13 Summary
**Summary:** WhisperCMS runtime flows are deterministic, observable, and safe.

- **Startup Flow:** Deterministic initialization, signer and signature verification, and safe registration; content updates re-ingested, configuration updates applied by a blue-green swap within the process.
- **Delivery Flow:** Event-driven request handling and templated response generation, with no model interaction.
- **Admin Client Flow:** Local-first authoring, configuration, extension management, and change-proposal review through the review branch on desktop and mobile.
- **Extension Flow:** Typed, sandboxed event execution with bounded cost.
- **Service Call Flow:** Calls of plugins to other services, after the handlers that ask for them, bounded in time, number, and memory.
- **Agent Task Flow:** Agent work and model interaction, outside the request/response cycle, with change proposals decided by policy.
- **Extension Development Flow:** Plugins built with a generated manifest, and tested through the server's own checks and sandbox.

**Result:**
A runtime architecture in which request handling stays predictable and verifiable, and agent work cannot affect response time.
