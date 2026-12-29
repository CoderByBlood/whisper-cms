# 05 Building Block View
## 5.1 Whitebox Overall System
**Summary:** WhisperCMS is a modular content engine built with Clean Architecture and hexagonal ports. A trusted core (kernel) hosts untrusted extensions inside WebAssembly sandboxes and interacts with them only through typed events, commands, and granted capabilities.

![WhisperCMS Context](../diagrams/structurizr-WhisperCMS-Context.svg)
![WhisperCMS Context Key](../diagrams/structurizr-WhisperCMS-Context-key.svg)

### **Purpose**
WhisperCMS delivers a secure, extensible architecture for content modeling, publishing, and site delivery. It is divided into **core**, **extension**, and **interface** layers, all governed by strict safety and abstraction rules.

Extensions may be **agentic**: they may contain agents that work with AI models. WhisperCMS hosts those agents in the extension's sandbox, but no page request performs or waits for a model interaction.

Building blocks in this section are named by role. Technology selections are recorded in sections 04 and 09; the only technologies named here are Rust, Git, and WebAssembly. Data store engines are chosen per store and recorded in feature plans.

### **Structure**
```
WhisperCMS
├── Core (kernel)                    trusted; pure logic and ports only
│    ├── Domain                      entities, value objects, domain rules
│    ├── Application services        use cases, change-proposal handling, ports
│    └── Event bus                   typed events, request phases, dispatch order and budgets
├── Runtime adapters                 trusted; implement application ports
│    ├── Extension host
│    │    ├── Package validator      signature, manifest, capabilities
│    │    └── WebAssembly sandbox    runs all extension code
│    ├── Template engine             renders precompiled theme templates
│    └── Agent runtime               runs agent tasks outside the request path
├── Delivery adapters                trusted
│    ├── Server runtime              ingress controller and web server
│    └── Admin client runtime        desktop and mobile
├── Outbound adapters                trusted
│    ├── Git, store, and network adapters
│    ├── Policy and security         policy engine, secrets store
│    └── Model gateway               the only route from an agent to a model
├── Binaries                         composition roots: server, admin clients, CLI
├── Test kit                         port fakes and conformance suites; tests only
├── Extension SDKs                   guest libraries for authors; never part of WhisperCMS
├── Infrastructure
│    ├── Git                         system-of-record, including the review branch
│    ├── Content index               derived, rebuildable from Git
│    ├── Operational store           authoritative, data of the site, backed up
│    ├── Extension data store        authoritative, per-extension data, backed up
│    └── Model endpoint              optional, external
└── Extensions                       untrusted, signed WebAssembly modules
     ├── Plugins                     behavior: response proposals, endpoint routes
     └── Themes                      page routes, request handling, presentation
```

### Planned Parts
The architecture is described as a whole. These parts are planned and do not exist yet, wherever arc42 speaks of them:

| Part | Feature |
| ---- | ------- |
| The admin client | 41 to 56 |
| Commits and pushes by WhisperCMS itself | 45 |
| The operational store in `adapter-ops`, but for its notes of what plugins were told and of what was served last | 57 |
| Change proposals | 58 |
| The review branch | 59 |
| Calls to services that survive a restart | 83 |
| Calls that wait until a new instance serves the site | 82 |
| The extension data store with its adapter | 60 |
| Forms of visitors | 61 |
| Scheduled events | 66 |
| Agents and the agent runtime | 67 |
| The model gateway with `adapter-models` | 68 |
| Upgrades of the configuration to a newer schema | 77 |
| The marketplace | 79 |

### **Top-Level Components**

| Component | Description |
| --------- | ----------- |
| **Core (Kernel)** | Trusted domain and application layer. Defines content entities, metadata, taxonomy, typed media references, identity, policy rules, and the handling of change proposals as pure logic; reaches persistence, extension execution, and policy evaluation only through ports. |
| **Runtime Adapters** | Stateful runtime services implementing application ports: the extension host, the template engine, and the agent runtime. |
| **Extension Host** | Runtime adapter, `adapter-sandbox`, that runs the extensions whose packages `application` has checked (AD-073): WebAssembly execution, capability enforcement, execution budgets, and the host services offered to extensions. It decides nothing: `application` says what an extension may use and when it is left alone. It also keeps what several threads share while a server runs, behind the ports `Shared` (calls to services, the health of extensions) and `Places` (who may search or make a feed) of `application` (AD-159). |
| **Extensions** | Untrusted, publisher-signed plugins and themes, delivered as WebAssembly modules. An extension that declares agents is an agentic extension. |
| **Event Bus** | `EventBus` in `application`: it takes each request through its phases and dispatches events to the handlers that subscribe to them, in a fixed order and within a budget, through the `Sandbox` port. The events, their data, the phases, and the shares of the budget are pure rules in `domain` (AD-081). |
| **Server Runtime** | Web-facing delivery process (ingress controller and web server) that routes page requests to theme handlers and plugin endpoint routes to plugin handlers, serves content, and dispatches events to plugins. |
| **Admin Client Runtime** | Local-first native application on macOS, Windows, Linux, Android, iOS, and iPadOS, used for authoring, configuration, extension management, change-proposal review, and site publishing. It meets WCAG 2.2 AA and its UI is localizable, including right-to-left layouts. |
| **CLI Interface** | Command-line control surface for setup and maintenance operations. |
| **Persistence Layer** | Git as system-of-record for content and configuration, plus a review branch for pending change proposals that is never served; a derived content index for queries and search; an authoritative operational store, held by servers, for change proposals, decisions, the audit log, visitor personal data, and operational settings; an authoritative extension data store for per-extension data. |
| **Policy and Security** | Outbound adapters: the policy engine (authorization and change-proposal decisions) and the secrets store; plus capability enforcement, signature verification, and ingress validation. |
| **Model Gateway** | Planned (feature 68): outbound adapter (`adapter-models`) through which agents reach AI models. It is not available on the request path. |

The core and its adapters are implemented in safe **Rust**. Extensions execute as **WebAssembly** modules inside the extension host.

### Crate Structure
The building blocks map onto concentric circles of crates. Source-code dependencies point inward only, and adapters never depend on each other.

| Circle | Crates | Contains |
| ------ | ------ | -------- |
| **Domain** | `domain` | Entities, value objects, and domain rules. Pure; no I/O, async runtime, framework, or storage-engine crates. |
| **Application** | `application` | Use cases and the ports they need, e.g. `SiteRepository`, `IndexStore`, `Metrics`, `Sandbox`, plus the event bus and the trait `RequestPhases`. |
| **Adapters** | `adapter-telemetry`, `adapter-config`, `adapter-git`, `adapter-policy`, `adapter-secrets`, `adapter-signing`, `adapter-wasm`, `adapter-sandbox`, `adapter-index`, `adapter-markup`, `adapter-templates`, `adapter-cache`, `adapter-http`, `adapter-acme`, `adapter-outbound`, `adapter-ops`, `adapter-toolchain`; planned: one for the extension data store (60), `adapter-models` (68) | One crate per external concern, each implementing application ports. Runtime adapters (extension host, template engine, agent runtime) are adapter crates too; the model gateway and policy engine are outbound adapters. The next table describes most of them. |
| **Binaries** | server, admin clients, CLI | Composition roots that choose and wire concrete adapters. |
| **Test kit** | `testkit` | In-memory fakes of the ports and their conformance suites. Depends on `domain` and `application`; other crates use it only as a dev-dependency, so it is never part of a shipped binary (AD-035). |
| **Extension SDKs** | `sdk` (`whispercms`), `sdk-test` (`whispercms-test`), and the AssemblyScript package `@whispercms/sdk` | The guest SDKs that authors build plugins with, and the test library of the Rust one (AD-087). Outside the circles, in a role of their own, `sdk`: they depend on no workspace crate, and no workspace crate may depend on them, so the server never links guest code. The only `unsafe` is `sdk`'s bridge to the host interface, which runs only in WebAssembly (5.9). |
| **Development tooling** | `xtask` | The local guardrails behind `cargo xtask check` (AD-041). Outside the circles: it depends on no workspace crate, and no crate may depend on it, so it is never part of a shipped binary. |

| Adapter | What it does |
| ------- | ------------ |
| `adapter-telemetry` | Builds the diagnostics subscriber, implements the `Metrics` port with OpenTelemetry, and exports over OTLP (AD-043). |
| `adapter-config` | Reads and writes the configuration files in TOML, and reads and writes content front matter in TOML and a strict subset of YAML through the `FrontMatter` port and lists and reads content files through the `ContentFiles` port (AD-050). It also reads package folders and writes their lists through `PackageFiles` and `PackageSeal`, and reads a TOML context for `whisper theme render`, and test files for `whisper extension test` (AD-089). |
| `adapter-git` | Creates, clones, pulls, verifies, and reads site repositories with `gix`, writing the working copy itself (AD-044, AD-045, AD-048). It also implements `SiteFiles`, the media and the theme's assets of the served commit (AD-095); `PackagePlace`, which puts an extension package in the working copy, and the beginning of a file at a commit without unpacking all of it (AD-152). |
| `adapter-policy` | Implements the `PolicyEngine` port with Cedar (AD-046). |
| `adapter-markup` | Implements the `ContentMarkup` port: it turns a body into safe HTML with `comrak` and `ammonia`, and reports what in a body is not permitted (AD-060). It puts in components and patterns, and says where they are (AD-145, AD-148). It gives pictures their size and variants, and implements the `PictureReader` port with `imagesize`, which reads the width and height from the first bytes of a picture (AD-152). It also cleans the HTML that plugins propose, and finds the four places of a finished page where insertions go (AD-097). With `roxmltree`, it implements the `FeedMarkup` port: it reads a finished feed strictly, says which rule it breaks and where, and finds the places in it (AD-126). |
| `adapter-http` | The web server: its ingress controller admits or refuses each request (AD-068), and it asks the `Answers` trait of `application::serving` what each admitted address answers (AD-065), and takes each request through the phases of `RequestPhases`, which it is generic over (AD-081). |
| `adapter-outbound` | The only way of plugins to other hosts: makes one attempt of a call that `application` decided on, through the port `ServiceCaller`. It looks the name up, calls only an address that it checked, encrypts, adds the key, and reads the answer within its limits (AD-110). It knows nothing of plugins but their names. |
| `adapter-ops` | Owns the operational store. So far it implements `ToldStore` and `ServedStore`: one small file each, replaced as a whole. Both belong to one server and stay files (AD-175). Feature 57 brings the store of the site, with an embedded engine, most likely SQLite. |
| `adapter-cache` | Implements the `RenderedItems` port, which keeps rendered content in memory (AD-066). |
| `adapter-wasm` | Implements the `ModuleReader` port with `wasmparser`: it says whether a module is valid and within the limits, and cannot run one (AD-076). |
| `adapter-templates` | Implements the `TemplateEngine` port: its guard lexes and parses each `jinja` template, refuses what is not listed, gives every output the escaper of its place with an HTML state machine, and hands the result to `minijinja`, which only it may use (AD-084, AD-085). |
| `adapter-toolchain` | Implements the `Toolchain` port with `Compilers`, which runs `cargo`, or Node.js with AssemblyScript and Binaryen, in an author's project, and the `PackageFolder` port with `Folders`, which writes a package folder (AD-088). |
| `adapter-secrets` | Implements the `SecretsStore` and `KeySource` ports: each instance's sealed secrets file and the platform, file, or variable that supplies its key (AD-047). No other adapter may depend on it, so only a binary can give a component access to secrets. |

Request-path use cases take no model-gateway port, and the host interface offered to request-path handlers has no model operation, so no request can reach the gateway. The build checks this (AD-067). A plugin may call an external service that is or uses a model, if an administrator grants that service (AD-112); only an endpoint can wait for one.

The server's use cases are in `application::serving`: `start` runs the startup sequence of 6.2, and `ServedSite` gives the answer to each request from one commit's index, media, and configuration (AD-064). `whisper serve` wires them to the adapters.

What a running server does with new commits is in `application::live`, and three threads of `whisper` do it: the *follower* looks at the repository each minute and takes up what is new (`Looks`, `Turns`, and `index::update`; AD-160); the *fetcher* contacts the remote, after a notice or once after a start (`Following`; AD-162); the *teller* tells plugins what visitors find different (`changes`, `Before`; AD-164). None waits for another's work. `Live` holds the state that is served, and `adapter-http` takes it once for each request, through `Current` (AD-161).

The active theme is in `application::themes`. `ActiveTheme` holds its manifest, prepared module, compiled templates, and list of assets. `themes::answer` makes one page: it gathers what was found, invokes the route's handler with `invoke_judged`, whose judge checks the answer and renders the template before the outcome counts for quarantine, and falls back to `BuiltInPages`. While a handler runs, the port `Surroundings` answers its lookups from the request's own index and moment (AD-093). The harness of `whisper extension test` calls the same function. Routes, answers, lookups, and headers are pure rules in `domain::theme`.
The **sitemap** is in `application::discovery`. `write` goes through the visible items, terms, and authors, asks the filters of extensions, and gives the files to the port `SitemapStore`, which `adapter-index` implements: a set is stored whole or not at all. `KeptSitemap` finds out when a new one is due, on a thread of its own that `whisper serve` starts. `ServedDiscovery` answers for the files, for `robots.txt`, and for `/favicon.ico`, and only reads (AD-153).

What plugins propose is in `application::proposals`. The sandbox gives each proposal to the collector of its handler, which checks it with the rules of `domain::proposal` and returns a number at once. `judge` compares what was taken with the acceptance rules of the theme's manifest, in the order of the plugins, and `apply` puts what is accepted into the finished page (AD-097 to AD-101).

Feeds are in `application::feeds`. `make` gives the finished feed: it takes a place for costly requests (AD-129), reads the newest items through `Visitors::entries`, asks the theme's route or takes the built-in templates, and has the port `FeedMarkup` check what a theme made. `insert` puts in what plugins add. Formats, identities, the elements that plugins can add, and their limits are pure rules in `domain::feed` (AD-125, AD-128), as is `domain::html::whole`, which makes the addresses in a text whole.

What is at the home address is decided by `domain::address::FrontPage`, from the setting `[front_page]`, and by the visitors' view of the index, from the moment (AD-130). The names of the templates for a page, in their order, are the pure function `domain::theme::hierarchy::names`; `application::themes` takes the first that the theme has when the theme leaves the choice to it (AD-131).

What plugins tell each other is in `domain::plugin_event`, which has the names, types, limits, and rules of events that plugins declare, and in `application::extensions`: `matching::settle` decides once, when a server starts, who is told of what, and the event bus keeps what a handler emits until all handlers of the current event have ended, and then calls those who listen (AD-102 to AD-104).

## 5.2 Level 1: Core Structure and Boundaries
**Summary:** The system core follows Clean Architecture with hexagonal ports, separating the domain from its adapters and infrastructure.

![WhisperCMS Containers](../diagrams/structurizr-WhisperCMS-Containers.svg)
![WhisperCMS Containers Key](../diagrams/structurizr-WhisperCMS-Containers-key.svg)

### **Domain Layer**
Defines core concepts:
- **Content Entity**: text, metadata, taxonomy, content type, and custom field models.
- **Address**: permalink settings, the canonical address of each item, archive, and listing, and what a request names.
- **Redirect**: the redirects a site declares, their rules and loops, and what had an address before.
- **Safe HTML**: the elements and attributes content may hold, what no site may permit, heading anchors, and an item's outline (`domain::html`).
- **Link**: what an address written in a body leads to: an item's file, a file in `media/`, or an address (`LinkTarget`).
- **Revision**: versions of content and their promotion between environment branches. Editorial states such as drafts and pending review are expressed through Git branches and promotion, not core content states.
- **Media Reference**: what content names as a medium: a file in `media/`, a medium of a library (`library:<name>/…`), or an `https://` address, with its text, caption, or name (`domain::media`).
- **Library**: the services that a site names, and the pure rules by which a media provider's declaration turns a name into addresses (AD-149, AD-150).
- **Discovery**: which addresses belong to the sitemap and in which files, the text of these files and of `robots.txt`, what a page tells search engines of itself, and which environment is public (`domain::discovery`, AD-153, AD-154, AD-156).
- **Policy**: authorization rules, approval policies, and capability definitions, including model access.
- **Identity**: administrative, machine, and extension identities, plus pseudonymous identifiers that stand in for visitors in Git.
- **Change Proposal**: a persistent change submitted by extension code, decided by policy, and applied only when approved.

### **Application Services**
Implements:
- Content modeling, revisioning, and validation.
- Event dispatch: subscriptions, phases, dispatch order, and budgets. The event bus asks the extension host, through the `Sandbox` port, to run each handler; the core runs no extension code itself.
- Change-proposal handling: validation, a decision through the policy-engine port, recording, and application.
- Coordination between Git, the content index, the operational store, and the extension data store, with no cross-store transactions.
- The ports implemented by the runtime adapters: extension execution, template rendering, and agent scheduling. `TemplateEngine` (`application::templates`) compiles a theme's templates into an associated `Templates` type and renders one by name with a `domain::template::Value` context, a time zone, and a buffer; `render` adds its span and metrics around it. The package check reaches it through `CheckPorts`, so validate, install, and serve compile templates alike (AD-086).

### **Adapters**
Provide integration with external actors:
- **Plugins/Themes** → via the extension host (a runtime adapter), across the WebAssembly sandbox boundary, in the order the event bus rules determine.
- **CLI/Admin clients** → via structured commands.
- **HTTP Server** → via web server routes behind the ingress controller: theme page routes and plugin endpoint routes.
- **Models** → via the model gateway (`adapter-models`), for agent tasks only. A service that a plugin is granted may be or use a model: it is an external service like any other (AD-112).
- **Policy** → via the policy engine, an outbound adapter.

### **Infrastructure**
Implements:
- Embedded data stores (content index, operational store, and extension data store), each owned by one adapter crate.
- Version control (Git).
- The WebAssembly runtime that executes extension modules.
- Telemetry, filesystem I/O, network access, and runtime configuration.

### **Trust Boundaries**
| Zone | Contents | Trust |
| ---- | -------- | ----- |
| **Core and adapters** | Domain, application services, runtime adapters, inbound and outbound adapters. | Trusted. |
| **WebAssembly sandbox** | Plugin and theme code, including agents. | Untrusted. |
| **Outside the system** | Visitor requests, Git remotes and their commits, extension packages, marketplace metadata, model output. | Untrusted input, validated at the boundary: commits are signer-verified before a server serves them, and packages are signature-verified on install and every load. |

## 5.3 Level 2: Server Runtime
**Summary:** The server runtime orchestrates ingress, routing, extension dispatch, and response generation.

The server's components are shown in views drawn from the same model, one per runtime path, plus an operations view for the CLI (see 5.8). All three group components by Clean Architecture circle — binaries (composition roots), inbound adapters, the core (domain and application), runtime adapters, the WebAssembly sandbox, and outbound adapters — so every dependency can be checked to point inward, or outward only from a binary.

**Request path** (see 6.3). The agent runtime, agents, and model gateway do not appear: no model interaction takes place on this path.

![WhisperCMS Server Request Path](../diagrams/structurizr-WhisperCMS-Component-Server-RequestPath.svg)
![WhisperCMS Server Request Path Key](../diagrams/structurizr-WhisperCMS-Component-Server-RequestPath-key.svg)

**Agent path** (see 6.6). Agent tasks run outside the request path, reach a model only through the model gateway, and change nothing except by submitting change proposals.

![WhisperCMS Server Agent Path](../diagrams/structurizr-WhisperCMS-Component-Server-AgentPath.svg)
![WhisperCMS Server Agent Path Key](../diagrams/structurizr-WhisperCMS-Component-Server-AgentPath-key.svg)

### **Main Building Blocks**
| Element | Description |
| ------- | ----------- |
| **CLI** | Command-line entry point for setup, maintenance, and server control. |
| **Encryption** | The module `tls` of `adapter-http`: TLS 1.3 and 1.2 and the choice between HTTP/2 and HTTP/1.1. The certificate in use can be replaced at any moment through the port `CertificateUse`; connections that are open stay (AD-071). |
| **Certificate Keeping** | The use cases `KeepOwn` and `KeepAutomatic` of `application`: look at the operator's files, or ask an authority through the port `CertificateAuthority`, which `adapter-acme` implements, and keep what it gives in the secrets store (AD-072). |
| **Ingress Controller** | Edge entry point (the module `ingress` of `adapter-http`): decides who the visitor is, limits how much each may ask for, checks host, headers, sizes, and method, answers other websites' advance questions (CORS), and gives the web server the one type it can answer, `Admitted`, which nothing else can make (AD-068, AD-069). |
| **Web Server** | HTTP router that takes each request through its phases, sends what the site answers, and hands requests to endpoints, with their whole messages, to the plugins that declared them (AD-105, AD-106). What is at an address is resolved by the host; the active theme shows it (AD-091). |
| **Theme Handlers** | Theme code, running in the sandbox, that owns page routes and request handling, says in its manifest which response proposals it accepts, and controls presentation. Today its handlers answer `GET` and `HEAD` with a template and its values, or a redirect (AD-092). With later features it handles form submissions, and may turn validated visitor input into change proposals. |
| **Built-in Pages** | Templates of the `whisper` program, rendered by the host with no extension involved, that show the content when the active theme gives no page or there is none (AD-096). |
| **Plugin Handlers** | Plugin code, running in the sandbox, that reacts to events with response proposals, serves the plugin's own endpoint routes (for example webhooks and callbacks), and may submit change proposals. |
| **Agents** | Planned (feature 67): agent code of agentic extensions, running in the sandbox as agent tasks and never on the request path. |
| **Event Bus** | `EventBus` in `application`: takes each request through the phases observe, propose, answer, apply, and finalize, and runs the handlers of each event, in the order of `site.plugin_order` and then of names, within a shared budget (AD-101). After each event it sends the events that the plugins emitted meanwhile (AD-102). The extension host runs them. |
| **Core Services** | Domain and application services: content, revisioning, change-proposal validation, and policy decisions. |
| **Extension Host** | Runtime adapter: verifies package signatures, validates manifests, manages the sandbox lifecycle, enforces capabilities and execution budgets, and serves the capability-gated host services. |
| **Agent Runtime** | Planned (feature 67): runtime adapter that schedules and supervises agent tasks outside the request path. |
| **Template Engine** | Runtime adapter, `adapter-templates`, behind the `TemplateEngine` port: it compiles a theme's templates when its package is checked, refusing every output whose place has no safe escaper, and renders them with a context, within limits of size and work (AD-084 to AD-086). |
| **Content Repository** | Git adapter providing content, configuration, and extension packages with immutable commit history and rollback; verifies commit signers and exchanges pending change proposals on the review branch. |
| **Content Index** | Derived store holding structured content, metadata, and search indexes, rebuildable from Git. |
| **Operational Store** | Planned (feature 57): authoritative store of the site, held by servers, for change proposals, decisions, the audit log, visitor personal data, and operational settings. |
| **Extension Data Store** | Planned (feature 60): authoritative store for host-provided per-extension data; written only through change proposals decided by policy. |
| **Security & Policy Layer** | Outbound adapters: the policy engine, which decides whose commits may change which paths, and later change proposals (feature 58), and the secrets store. |
| **Model Gateway** | Planned (feature 68): outbound adapter (`adapter-models`); the only route from an agent to a model; not available on the request path. |
| **Telemetry** | Tracing provides observability across layers. |

### **Runtime Flow (from delivery diagram)**
1. Request arrives → Ingress validates → the host resolves the address to a page kind, which chooses the theme's route (AD-091).
2. The event bus gives plugins `request.received` and `content.resolved` before the page is made, and `response.answering` after (AD-094).
3. Plugins make response proposals while they handle these events: a status, a redirect, headers, and insertions. A status or redirect that the theme accepts is decided before the page is made (AD-100); the rest is applied to the finished page. They may also emit events of their own, which other plugins handle before the next event (AD-102).
4. The theme's handler names a template and its values, and the host renders it; validated visitor input (for example a form submission) may later become a change proposal.
5. Response written to stream → Plugin processing finalized: the handlers of `response.sent` run when the body is dropped, written to its end or cut short.

A request to an endpoint of a plugin passes the same ingress validation, and then a flow of its own (6.10): its message is read in full, its proof is checked, and that plugin handles it, within one invocation's limits and in places apart from those of pages and events. No step in this flow reaches the model gateway. The handler may wait for an external service, for three seconds at most, if an administrator granted it to wait for that one; it then holds none of these places. Agent tasks run outside this flow (see 5.5).

## 5.4 Level 3: Admin Client Runtime
**Summary:** The admin client provides a local management and authoring interface on desktop and mobile platforms, whose user interface is separated from a trusted backend.

![WhisperCMS Admin Client Runtime](../diagrams/structurizr-WhisperCMS-Component-AdminClient.svg)
![WhisperCMS Admin Client Runtime Key](../diagrams/structurizr-WhisperCMS-Component-AdminClient-key.svg)

### **Main Building Blocks**
| Element | Description |
| ------- | ----------- |
| **Admin Backend** | Trusted application services that execute admin commands and own filesystem and Git access. |
| **Admin UI** | Administrative interface for content and extension management. It cannot perform privileged operations itself. It meets WCAG 2.2 AA and is localizable, including right-to-left layouts. |
| **UI-to-Backend Bridge** | The single mediated channel through which the UI invokes backend commands. |
| **Git Client** | Clones, commits, and synchronizes environment branches for configuration and content, and the review branch for change proposals. |
| **Preview Extension Host** | Runtime adapter that runs extensions in a local WebAssembly sandbox for previews (no JIT on iOS and iPadOS). Unlike a server, it may reload when the administrator changes extensions or configuration. |
| **Local Persistence** | Manages the local instance settings file, the site repository, and the content files under `content/` (`ContentFiles`, `FrontMatter`; AD-050), through the `ConfigurationFiles`, `RepositoryInitializer`, `SiteRepositories`, and `SiteRepository` ports (`adapter-config`, `adapter-git`). The repository use cases (`open_or_clone`, `pull`, `check_integrity`, `environment_head`, `list_environment`, `read_environment`) take the Git remote's token through the `RemoteCredentials` port, implemented by reading `git.remote.token` from the secrets store only when a remote asks (AD-048). |
| **Marketplace Client** | Queries extension metadata from the optional marketplace. |
| **Admin Console** | Handles configuration flows for plugins, themes, and the core system, including review of the capabilities an extension requests. |
| **Proposal Review** | Presents the change proposals that policy holds for human approval, pulled from the review branch, including agent change proposals with their traces; commits each approve or reject decision to the review branch. |

### **Startup Flow**
1. User opens WhisperCMS → system checks for existing local instance settings.
2. Initializes Git repository or connects to remote.
3. Loads configuration and extensions.
4. Displays admin console (themes, plugins, site settings).
5. Executes admin actions through the local backend.

## 5.5 Extension Subsystem
**Summary:** Extensions are untrusted WebAssembly modules. They take part in request handling through typed events and commands, and they may contain agents, which the agent runtime runs outside the request/response cycle.

### **Key Components**
| Component | Description |
| --------- | ----------- |
| **Extension Host** | Runtime adapter that manages extension loading, sandbox lifecycle, host services, and communication. |
| **Package Validator** | The use case `check_package` in `application::extensions`, not part of the host (AD-073). On install and on every load it checks a package's files, the list of their digests, the publisher's signature over the list, the trust that the policy gives the key, the manifest, the host interface it requires, and the module. An unsigned or mismatched package is not loaded. The manifest also names what the extension needs and offers, such as capabilities, events, routes, endpoints, services, settings, widgets, and components. Agents join it with feature 67; until then a manifest that names them is refused. |
| **WebAssembly Sandbox** | Executes extension modules with isolated memory, bounded resources, and only the host interfaces their capabilities allow. |
| **Event Interface** | Eight events of WhisperCMS: `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, `system.stopping`, and, for themes as well as plugins, `sitemap.entries` and `sitemap.additions` (AD-155). Plugins can declare events of their own (AD-102). A handler reads the data of its event as canonical JSON through the host call `read` (AD-082). |
| **Theme Interface** | The entry point `whispercms_route` and the host functions of `whispercms:theme` (the request, what was found, an asset's address, the answer) and `whispercms:content` (lookups). `application::themes` turns an answer into a rendered page. |
| **Plugin Adapter** | Delivers events to plugin handlers, collects their response proposals, and invokes their endpoints. The event bus does this today. |
| **Agent Runtime** | Planned (feature 67): runtime adapter that schedules and supervises agent tasks outside the request path. |
| **Model Gateway** | Planned (feature 68): outbound adapter (`adapter-models`); the only route from an agent to a model; applies capability, policy, credential, and usage controls. |

### Extension Package
An extension is delivered as a package, a folder (AD-074) containing:
- a **manifest**, `extension.toml`, describing its type, version, and the host interface it requires, the capabilities it requests, the events it subscribes to, a theme's routes, a plugin's endpoints, services, widgets, and components, its settings, and later any agents (feature 67);
- a **WebAssembly module**, `module.wasm`, containing all of its executable logic;
- for themes, **templates and static assets**, in `templates/` and `assets/`;
- the **list** of every file with its SHA-256, `files.sha256`, whose own SHA-256 is the package's fingerprint;
- the **publisher's signature** over the list, `files.sha256.sig`.

The same use case checks a package for `whisper extension validate`, `seal`, and `install`, for `whisper validate`, and at every start. Only it can make a `CheckedPackage`, which later code must have to load anything, and which gives each file only if it still has the digest that was checked. The reference is [docs/guide/extensions.md](../guide/extensions.md).

A module may be built from any language that compiles to WebAssembly and follows the host interface. The extension SDK supports Rust and AssemblyScript, and `whisper` builds and tests plugins and themes in either (5.9).

### Isolation by WebAssembly
The WebAssembly sandbox is the isolation boundary for all extension code.
- **No ambient authority:** a module has no filesystem, network, clock, or environment access of its own. It can only call host interfaces, and only those its granted capabilities allow.
- **Isolated memory:** each instance has its own bounded memory. It cannot address host memory or the memory of another extension.
- **Bounded execution:** the host limits the work, time, and memory of every invocation, and how many run at once (AD-078).
- **Nothing stays:** each invocation gets a new instance, which is gone afterwards, whatever happened in it.
- **Contained failure:** a fault or exhausted budget ends only that invocation, and what it did is ignored. The core logs it and continues serving. An extension that fails five times in a minute is in quarantine: it is not called for a minute, then tried once, and each failed trial doubles the time, up to an hour (AD-080).
- **Validated before use:** package signatures are verified on install and on every load, and modules are validated at startup. A module that uses a capability which its manifest does not request is refused as a package. An extension that requires a capability which the policy does not grant is not loaded.
- **Typed boundary:** data crosses the boundary as typed values that are copied, never shared.

### **Extension Boundaries**
- No direct access to filesystem or network unless declared and granted; network access goes only through the outbound network service.
- No reflection or native dynamic linking. A server loads extensions only at startup; an admin client may reload its preview sandbox.
- No direct writes: anything that persists is a change proposal.
- Capability declarations verified at load time.
- Communication with the core and with other extensions only through events, commands, and granted host interfaces.
- Extension code is never called inline by core code; the extension host invokes it inside the sandbox, in the order the event bus rules determine.
- No model interaction on the request path, except that a plugin's endpoint may wait for a service that an administrator granted it to wait for.

### Plugins vs. Themes
WhisperCMS distinguishes between Plugins and Themes by capability rather than by packaging or structure. Both are WebAssembly modules running in the same kind of sandbox.

### Plugins — Observers and Proposers
Plugins change behavior. They observe events, analyze them, and answer with **response proposals**: suggestions for the response being served, which the theme accepts or discards and which never persist. They cannot directly modify the response stream or headers. Response proposals are small typed values, such as:
- a status (403, 404, 410, 451, or 503) or a redirect within the site
- a header of a fixed list
- an insertion: an entry of the head, HTML, or a script, at one of four places of the page

Plugins may also declare **endpoint routes** of their own, such as webhooks and callbacks, outside the theme's page routes. Endpoints are registered at startup, only with the capability `serve-endpoints`, below `/_whisper/plugins/<publisher>/<name>/` (AD-105), and pass through the same ingress validation. Their rules are pure functions in `domain::endpoint` and `domain::proof`: names, addresses, limits, answers, and proofs. `application::extensions` has the table of those that are registered and asks their handlers through the event bus, `adapter-http` reads the messages, and `adapter-sandbox` has the host module `whispercms:endpoint` (host interface 0.3.4) and a second set of places for them. A plugin that needs to change anything that persists submits a change proposal (see Change Proposals below).

An insertion says what a Plugin suggests (for example, “insert this HTML before `</body>`”), where, and under which conditions, which are page kinds and the start of the path; it does not say how or when it is applied. The host cleans the HTML, bounds the number and size, and refuses what breaks a rule when it is proposed (AD-097). Scripts need a capability of their own, whose grant names their addresses (AD-099).

### Themes — Executors and Writers
Exactly one theme, which `site.theme` names, shows a site; others are checked, and never prepared or run. Themes own the site's page routes and request handling, including form submissions, and only they decide which response proposals are applied and write page responses. A theme may turn validated visitor input, such as a comment, into a change proposal; it never writes anything directly. A Theme says in its manifest, under `[accepts]`, which kinds of response proposals it refuses, and accepts the rest; the host applies these rules and what they let through (AD-098). Host services do the work:
- Applying the accepted proposals to the headers and the finished page
- Templating and layout, using precompiled templates and a context supplied by the theme

A theme can build on another one, its parent. Such a child has no module: it has templates, assets, and values of settings that take the place of the parent's, and `application::themes::inherit` makes one theme of the two when a server starts, for which the parent's code answers (AD-135, AD-136).

A theme names a template itself, or answers that the host shall choose one by the names of the template hierarchy (AD-131). An item of content can ask for a template that the theme offers.

A site's **menus** are in its configuration, and a theme declares the locations where it can show one. `domain::menu` has the rules of what an entry may be and what is shown of it; `application::menus` finds out through `Visitors` what visitors see of each target, prepares the menus once, and marks the current entries for each page (AD-138, AD-139).

The **widgets** beside the content are in the site's configuration too, and a theme declares the *regions* where it shows them (AD-141). `domain::widget` has what a widget may be, what is shown of it, and its plain form in HTML; `application::regions` finds out through `Visitors` what visitors see, prepares the widgets of WhisperCMS together with the menus, and for each page marks the current links and puts in what plugins give (AD-142, AD-143).

The text of an item can hold **components**, which plugins declare as data in their manifests, and **patterns**, which are files of the site (AD-145, AD-148). `domain::component` has the declarations, the check of values, and the plain form; `application::components` finds out which components a site has, reports what is wrong with their uses, and lists them; `adapter-markup` puts their plain forms into the HTML of an item. `application::themes::compose` puts a theme's own forms in their place when a page is made (AD-147).

Content names **media** in its text, its front matter, and its fields. `domain::media` has the references, the texts, and the forms of addresses; `application::content` checks that each picture has a text and that each file and library is there; `application::media` finds out which libraries can be used, from the site's configuration, the plugins, and the grants, and lists them. The index keeps the size of each local file that an item names (AD-152), and is made again when an address of a library changes.

Themes may also set the response status, and headers of a fixed list. A theme's answer is data, and HTML comes only from its templates and from content that the host cleaned (AD-092). This division of responsibility preserves safety: Plugins can never directly mutate page output, and Themes retain complete control over what actually reaches the client.

Bulk and streaming work stays in the host. Extensions exchange small typed values and descriptors with the host instead of whole bodies, which keeps the cost of crossing the sandbox boundary low.

### Phases of Request Handling
Each request passes through five phases, each once and in this order (AD-081, AD-094):
1. Observe — The web server gathers the request and its content, and the event bus makes their events.
2. Propose — Plugins handle `request.received` and `content.resolved` in their sandboxes and make response proposals. The host then decides whether a status or a redirect takes the place of what was found (AD-100).
3. Answer — The active theme's handler answers its route and the host renders the page, or the host answers itself; then plugins handle `response.answering`, and may propose headers and insertions.
4. Apply — The host judges the collected response proposals by the theme's acceptance rules, in the order of the plugins, resolves conflicts, and applies the rest to the headers and the page.
5. Finalize — After the body is written to its end or cut short, plugins handle `response.sent`, and all request-scoped state is discarded.

The phases are types in `application`: the trait `RequestPhases` gives `Observed`, `Proposed`, `Answered`, and `Applied`, each of which only the next phase takes, so a phase cannot be skipped or repeated, and the compiler says so. `adapter-http` is generic over the trait, with no `dyn`, and gathers the facts of a request only if someone observes them. `system.started` and `system.stopping` run in a phase of their own, outside requests.

Each phase allows some host calls: `read` of events in propose, answer, finalize, and system; `propose` in propose and while `response.answering` is handled; `emit` while any event of WhisperCMS is handled; a theme's calls in answer; `request`, `message`, and `answer` of an endpoint, and `emit`, in endpoint; `write` in all of those and at start. A call that is not allowed returns −1 and does nothing; it is counted and logged at most once a minute for each extension. What a plugin emits is handled after the current event, in the same phase, and a handler of such an event cannot emit another, so there is no feedback loop (AD-102).

### Change Proposals
No extension code — plugin, theme, or agent — has direct write access to content, configuration, data stores, or Git. The only way extension code changes anything that persists is by submitting a **change proposal** to the core. A change proposal is distinct from a response proposal, which affects only the response being served and never persists.
1. **Validate and record.** The core validates each change proposal against schema and policy and records it, with its author and reasoning, in the operational store.
2. **Decide.** For every valid change proposal, the policy engine decides one of: apply automatically, require human approval, or reject. Approval policies are declarative, versioned in Git, and created or changed only by humans. A change proposal that no policy covers requires human approval (fail closed).
3. **Review.** A server pushes the change proposals that require human approval, without visitor personal data, to the review branch, which is never served. Administrators approve or reject them from an admin client by committing their decisions to that branch (see 6.4).
4. **Apply.** Approved changes to content or configuration become Git commits attributed to the extension identity; approved writes to the extension data store are applied by the host. Every decision, automatic or human, is recorded in the audit log with the policy or person that made it.

The core is always in the loop; a human is in the loop when policy requires it. Extensions cannot approve change proposals, change approval policy, or widen their own permissions.

### Agentic Extensions
An agentic extension is an extension whose manifest declares one or more **agents**. An agent is extension logic that carries out a task by interacting with a model and then acting through the capabilities granted to its extension.

Agents are packaged in the same WebAssembly module, run in the same sandbox, and are subject to the same boundaries as all other extension code. Being agentic grants no additional trust, and the plugin/theme separation still applies.

WhisperCMS provides the hosting, not the intelligence. The agent runtime schedules agent tasks, the model gateway mediates model access, and the extension host enforces limits; the core contains no agents and no AI features of its own (see section 03). What an agent does is defined by its extension.

Extension code therefore runs in one of two contexts:

| | Request-path handlers | Agent tasks |
| --- | --- | --- |
| **Purpose** | Serve a visitor request. | Carry out agent work. |
| **Triggered by** | A request routed to the active theme and the events dispatched for it. | Events and commands outside the request path, such as content and system events. |
| **Model interaction** | Never through the model gateway. A plugin may call a granted service that is or uses a model (AD-112). | Permitted, only through the model gateway. |
| **Timing** | Bounded, inside the request/response cycle. | Asynchronous, outside the request/response cycle. |
| **Result** | Response proposals and the response; change proposals from validated visitor input. | Change proposals, validated by the core and decided by policy. |

**Model-free request path.** This is an architectural invariant:
- The model gateway is not available to request-path handlers. A model request made from the request path is denied.
- The request path never waits for an agent task. It reads only content and metadata already present in the content index.
- With no agentic extension installed, the agent runtime and model gateway impose near-zero overhead.

**Agent results.**
- Agents propose; the core decides; humans approve when policy requires. Like all extension code, an agent has no write access to content, configuration, data stores, or Git. Its only action that changes anything is submitting a **change proposal**, which follows the flow in Change Proposals above.
- The policy engine decides an agent's change proposals like any other; one that no policy covers waits for human approval. Agents cannot approve change proposals, change approval policy, or widen their own permissions.
- Model output is untrusted data and is treated like any other extension output.
- Approved changes to content or configuration are applied as Git commits attributed to the extension identity. Because the content index is rebuilt from Git, a result reaches the request path only through normal ingestion.
- Agent-originated commits follow the same branch and promotion rules as any other change.

**Models are optional.** No model is required to run WhisperCMS. Without one, agent tasks cannot complete, and delivery and administration work unchanged.

### Execution Budgets
Every invocation runs under host-enforced limits on work, memory, and execution time. Work is counted in units, so the same invocation ends in the same place on every machine; the limit in time is there for machines that are too slow (AD-078). Limits for request-path handlers are set once at the host level and apply uniformly to all extensions, which avoids extension-specific quota systems. Agent tasks run under separate budgets that also cover model usage.

The handlers of one request share a budget of 40 million units and 50 ms of processor time before its answer is sent, in equal, fixed shares, each at most what one invocation may take; those of `response.sent` have a budget of the same size of their own, and those of system events the limits of one invocation (AD-081). By the clock, all plugins that a request calls have 1 s together, and a delay is only reported (AD-158). A share that is not used, because its extension is in quarantine or no place is free, goes to no one.

### Capability Manifests
There are twelve capabilities:

| Capability | What it permits |
| ---------- | --------------- |
| `log` | Write to the site's log |
| `observe-requests` | Receive the events of visitors' requests (AD-083) |
| `read-content` | Look published content up (AD-093, AD-157) |
| `read-settings` | Read the extension's own settings (AD-116) |
| `propose-responses` | Propose changes to answers (AD-097) |
| `add-scripts` | Propose scripts (AD-099) |
| `emit-events` | Tell other plugins what happened (AD-102) |
| `serve-endpoints` | Answer at addresses of its own (AD-105) |
| `call-services` | Call external services (AD-110) |
| `wait-for-services` | Wait for their answers in an endpoint (AD-111) |
| `serve-media` | Say where a service has its media (AD-150) |
| `guide-crawlers` | Decide about the sitemap and what crawlers may not read (AD-155) |

In the manifest, an extension requests each as `required` or `optional`; the policy of the site grants them by name in files of the kind `grants`; and an extension has only what is in both (AD-079). Without a required one it is not loaded; without an optional one it runs, and each use is denied, counted, and logged.

Every extension declares a Capability Manifest specifying which events it may observe and which host interfaces it may call. The manifest is checked at load time, and only the granted host interfaces are made available to that extension’s module. Capabilities are additive but not hierarchical — Themes require response-writing capabilities, whereas Plugins may be restricted to read and response-proposal capabilities. No capability grants a direct persistent write; persistent changes are always change proposals. Endpoint routes, per-extension data storage, and outbound network access are separate capabilities. Model access is a separate capability that must be declared per agent and granted explicitly.

### Host Services for Extensions
The extension host offers these services to extension code, each only with the corresponding granted capability. Writing to the site's log, reading the event being handled, and reading its own settings are among those that are there today:

| Service | Description |
| ------- | ----------- |
| **Log** | Lines for the site's log, with the extension's name; limited in length and number, and shown without effect on a terminal. |
| **Settings** | The checked values of the extension's own settings, one at a time as JSON, by `read` (AD-116). A site gives them in `settings/`; the rules are pure functions in `domain::setting`, and `application::extensions::settings` finds, reads, and checks the files (AD-115). |
| **Events** | The data of the event being handled, as canonical JSON of at most 16 KiB, copied into the module's memory by `read` (AD-082). Only listed headers pass, and never cookies, credentials, the visitor's address, or the body (AD-083). |
| **Content queries** | Read access to published content and metadata in the content index, for themes and plugins with `read-content`: only what visitors see at the moment of the request, and no HTML for plugins (AD-093, AD-157). |
| **Change-proposal submission** | Planned (feature 58): the only write path for extension code (see Change Proposals). |
| **Extension data storage** | Planned (feature 60): host-provided per-extension storage in the extension data store, an authoritative store under the same rules as the operational store. Writes happen only through change proposals decided by policy. |
| **Endpoint routes** | Plugin routes such as webhooks and callbacks, outside the theme's page routes, registered at startup. |
| **Outbound network** | Time-bounded, circuit-broken outbound requests. Outside the request path by default; request-path use needs an explicit grant and a strict time budget. A grant is honored whatever the service is, one that is or uses a model included (AD-112); it is no way to the model gateway. Services such as email are provided by extensions through it. The rules are pure functions in `domain::service`; the queue, shares, repeats, and pauses are in `application::extensions::outbound`; `adapter-outbound` makes the calls (AD-109 to AD-111). Without a granted service there is no thread, runtime, or queue. |
| **Media providers** | A plugin declares in its manifest how the names of media with a service become addresses, also in several widths (AD-150). None of its code runs for that. The site gives the service a name, and its policy grants the hosts with `serve-media`. |
| **Sitemap and crawlers** | A theme or a plugin with `guide-crawlers` is asked about the entries of the sitemap in groups of at most 20, and for addresses to add. The host checks each answer and writes the files (AD-155). What crawlers may not read is declared in the manifest, and can only forbid. |
| **Translatable strings** | Planned (feature 53): the SDK offers translatable strings, so that admin text of an extension follows the language of the admin client. |

### Observability and Traceability
Each request produces a structured trace that records:
- All events delivered to each extension
- Response proposals submitted (such as status, headers, transforms)
- Filters and ordering decisions made by the Theme
- Final applied operations and results

With `whisper serve --development`, headers of each page say what happened: `X-Whisper-Route`, `X-Whisper-Template`, `X-Whisper-Template-Theme`, `X-Whisper-Handlers`, and `X-Whisper-Proposals`. With `--dry-run` as well, the proposals of plugins are judged and shown, and not applied.

Each agent task produces its own trace: the trigger, the model interactions made, the change proposals submitted, and the outcome. Every change-proposal decision is recorded with the policy or person that made it.

### Lifecycle and Isolation
On a server, extensions are verified, loaded, and registered at startup; a new or changed extension is activated by making a new instance of the commit that contains it and exchanging it for the present one once it is ready (blue-green, see 6.2). Admin clients may reload their local preview sandbox when the administrator changes extensions or configuration. All request-scoped state is discarded when the request completes, guaranteeing no cross-request state leakage. Extensions cannot persist state except through change proposals, including writes to their data in the extension data store.

### Developer Experience
Extension authors work against a clean, predictable interface:
- Typed events and commands instead of global hooks, through the extension SDK in Rust or AssemblyScript (5.9)
- A manifest generated from the code, and a local test harness that runs a plugin as a server would
- Efficient analysis through host services that return small typed values
- Safe participation via response proposals and change proposals
- Agents that are declared in the manifest and scheduled by the host

The design emphasizes power with predictability: developers can observe, compute, and propose freely within the sandbox, while WhisperCMS enforces deterministic and safe application of their work.

## 5.6 Persistence and Version Control Subsystem
**Summary:** Persistence is layered — Git for immutable content and configuration, plus embedded stores classified as derived or authoritative.

### **Main Elements**
| Element | Description |
| ------- | ----------- |
| **Git Repository** | Stores site content, configuration, extension packages, and history; forms the system-of-record. A review branch carries pending change proposals and their decisions and is never served. |
| **Content Index** | Derived store for fast local querying, indexing, and search; also the finished sitemap, in an index of its own below it (AD-153, AD-163). A rebuild makes all of it, and `IndexUpdate` brings it from one commit to a later one, with the same result (AD-160). Owned by `adapter-index`, a `tantivy` index in a numbered folder of its own for each instance, below `index/` in the site directory (AD-118, AD-168), reached through the `IndexStore`, `IndexRebuild`, and `ContentIndex` ports of `application` (AD-051). Each item is stored with the moment from which visitors see it, and `application::visibility` answers visitor queries at a moment the caller supplies (AD-052). Terms are modelled in `domain::content` (`Taxonomy`, `Term`, `TermPath`, `TermSet`); the index stores every term with its counts and each item's terms expanded to their ancestors, and `ContentIndex` answers `terms`, `term`, `term_items`, and `filtered`, from which `Visitors` gives each term's visible items and filters of up to 8 terms (AD-053). Content types and their fields are modelled in `domain::content` (`ContentKind`, `TypeSlug`, `ContentType`, `ContentTypes`, `FieldDeclaration`, `FieldValue`, `Fields`); every `ContentIndex` query takes a kind, the build records the types, and `ContentIndex::query` answers a checked `FieldQuery` over the queryable fields, which `Visitors::query` and `Visitors::items` give for any kind (AD-054, AD-055). Addresses are modelled in `domain::address` (`Permalinks`, `Structure`, `Address`, `AddressKey`, `RequestPath`, `Target`, `Resolution`, and the `Addresses` view); the index stores every fixed address by key, `ContentIndex` answers `by_address`, `between`, and `by_author`, and `Visitors::resolve` gives what a request names at a moment (AD-056). `whisper rebuild-index` recreates it from the checked-out commit, and CI verifies that every rebuild from one commit answers every query the same, whatever the index held before, and that an updated index equals a rebuilt one. |
| **Site Search** | What visitors find by words. `domain::search` reads what is typed, says what a word and its forms are in the site's language, and scores what matches (AD-119 to AD-121); it is pure. `adapter-index` finds the matches among visible items. `application::search` is the use case of the search page, of the lookups of themes, and of `whisper search`, and owns the places for searches (AD-122). |
| **Feeds** | What readers subscribe to, in RSS and Atom. A feed has no record in the index: `Visitors::resolve` finds the page that its address belongs to (AD-124), and `Visitors::entries` gives the newest visible items of it. `application::feeds` makes it. |
| **Operational Store** | So far two notes in `ops/`: `told.toml`, up to which commit and moment the plugins of this server were told of changed content (`ToldStore`, AD-164), and `served.toml`, the commit that was served last (`ServedStore`, AD-172). These notes belong to one server and stay files (AD-175). Planned (feature 57): authoritative store of the site for change proposals, decisions, the audit log, visitor personal data, and operational settings. Owned by `adapter-ops`; uses forward-only migrations and crash-safe durability; backed up with tested restores. |
| **Extension Data Store** | Planned (feature 60): authoritative store for host-provided per-extension data, written only through change proposals decided by policy. Owned by one adapter crate; same migration, durability, and backup rules as the operational store. |
| **Sync Engine** | Promotes validated local commits to Git and exchanges the review branch. |
| **Schema Mapper** | Ensures deterministic serialization of content and metadata. |

Each store is reached only through ports, its engine never leaks into inner crates, and there are no cross-store queries or transactions. Engines are chosen per store, and each new store or engine change is recorded in the plan of the feature that introduces it.

**Data Flow**
1. Author modifies content in an admin client; the change is validated against its schema.
2. The validated change is serialized and committed to Git.
3. Commit pushed to remote repository.
4. An admin client pulls the latest Git state and updates its local content index. A server first verifies that every new commit is validly signed and that its signer is authorized by policy for the paths it changes; it refuses and reports an unauthorized commit and keeps serving the last verified one. It re-ingests a content-only commit into the running instance; a commit that changes configuration, extensions, or policies is served by a new instance (blue-green, see 6.2).

Changes produced by extension code, including agents and themes handling visitor input, enter as change proposals: the core validates them, records them in the operational store, and the policy engine decides them; approved changes are committed to Git before they can be served.

**Visitor personal data.** Names, email addresses, and IP addresses of visitors are never committed to Git. They are held only in the operational store and referenced from Git by pseudonymous identifiers, so erasure deletes them there without rewriting history. An approved comment, for example, is committed with only its approved text and a pseudonymous submitter identifier; display data is joined from the operational store when the page is rendered.

**Media.** Files in `media/` are part of the site's repository, as content is. Media with a service are not part of the core's persistence: content holds their names, and nothing of them is stored or copied (AD-150).

## 5.7 Security and Policy Subsystem
**Summary:** Security spans all layers — policy enforcement, secret isolation, and sandboxing.

### **Core Components**
| Component | Description |
| --------- | ----------- |
| **Policy Engine** | Outbound adapter (`adapter-policy`, behind the `PolicyEngine` port) that evaluates fine-grained, declarative authorization policies and decides each change proposal: apply automatically, require human approval, or reject. The policy lives in `policy/` in the site repository: roles and identities in TOML, which the adapter translates to Cedar, and optional Cedar policies; Cedar decides every question (AD-046). `application` validates the files, enforces the identity invariants before asking the engine, and records each decision with the deciding rule and the policy fingerprint. |
| **Signature Verifier** | Verifies extension package signatures on install and every load, and, before a server serves a commit, that the commit is validly signed by a signer authorized for the paths it changes. `adapter-signing` implements the `SignatureVerifier` port and only says which SSH key made a signature, each kind in a namespace of its own, so that a signed commit never passes for a package; `application` judges each commit by its first parent's policy and decides how far each branch moves (AD-049), and each package by the publishers that the policy names (AD-075). |
| **Secrets Manager** | Outbound adapter (`adapter-secrets`, behind the `SecretsStore` and `KeySource` ports) that keeps each instance's credentials, per environment, in one file sealed with XChaCha20-Poly1305 under a protection key held by the platform's credential store, a key file, or a variable (AD-047). `application` holds the use cases: `set_secret`, `list_secrets`, `remove_secret`, `rekey`, and `read_secret`, which only a trusted reader may call ([8.2](08_crosscutting_concepts.md#82-safety-and-isolation) lists them). Values are redacted, never compared, cloned, or serialized, and wiped from memory when dropped. Secrets are never handed to extension code: no adapter, including the extension host, may depend on `adapter-secrets`. The reference is [docs/guide/secrets.md](../guide/secrets.md). |
| **Sandbox Enforcer** | Mediates plugin and theme capability scope at the WebAssembly boundary. |
| **Model Gateway** | Outbound adapter (`adapter-models`) that mediates all model access for agents and denies it on the request path. |
| **Ingress Validator** | Verifies all external inputs before routing to themes. |

## 5.8 CLI Subsystem
**Summary:** The CLI provides automation and operational control over WhisperCMS instances.

| Component | Description |
| --------- | ----------- |
| **Command Interface** | Command definition and parsing for setup and maintenance tasks. |
| **Git Operations** | `whisper init` creates a repository, `whisper pull` clones it or brings it up to date, and `whisper integrity` checks it. No command commits or pushes: that is done with `git`, and by WhisperCMS from feature 45 on. |
| **Content Scanner** | Parses raw files into structured data for the content index; `whisper rebuild-index` checks the content of the checked-out commit, read from Git objects rather than the working copy, and recreates the index from it (AD-051). |
| **Plugin/Theme Manager** | `whisper extension validate`, `seal`, and `install` check, prepare, and install extension packages, including their publisher signatures. An install changes only the working copy; the signed commit brings it to servers. |
| **Extension Development** | `whisper extension new`, `build`, and `test` start, build, and test a plugin project on an author's computer, without a site, a server, or a key (5.9). |
| **Default Theme** | `whisper init` and `whisper theme add` write the theme that the program holds into a site, with the trust and the grants it needs (AD-132, AD-133). `whisper theme names` lists the templates that would show an address. |
| **Child Themes** | `whisper extension new --parent`, `whisper theme parts`, and `whisper theme take` start a child theme, list what it can change, and copy files of its parent. They need no compiler and no network, as the default theme is in the program (AD-136). |
| **Menus** | `whisper menu show` lists the menus of the site at a moment, with the reason for each entry that is left out. `whisper validate` reports entries that lead to nothing and locations that the theme does not have (AD-138). |
| **Widgets** | `whisper region show` lists the regions of the site and its theme with their widgets at a moment, with the reason for each that is left out. `whisper validate` reports widgets that cannot be shown and regions that the theme does not have (AD-141). |
| **Components** | `whisper component list` lists the components that the plugins of the site offer to authors, with an example of each and where content uses them. `whisper validate` reports each wrong use with its line and column (AD-145). |
| **Libraries** | `whisper library list` lists the places outside the site where media are kept, with their hosts, why one cannot be used, and where content uses it (AD-149). `whisper validate` reports each missing text, file, and library with its line and column (AD-151). |
| **Discovery** | `whisper validate` reports what is in the way of the sitemap, `robots.txt`, and the icon, and which rules of extensions are not used. `whisper address resolve` knows these addresses, and `whisper serve` says at its start whether search engines may list the site (AD-154). |
| **Server Control** | `whisper serve` runs the ingress controller and the web server until it is told to stop. |
| **Secret Commands** | `whisper secret set`, `list`, `remove`, `rekey`, and `new-key` manage the instance's secrets store through the secrets use cases; no command prints a value. |

The operations view shows how CLI commands reach the rest of the server. The CLI is a binary — a composition root — so, unlike an adapter, it may depend on adapters directly. Setup and maintenance commands go through the domain and application services, and use the same outbound adapters as the server. Server control starts and stops the ingress controller and web server. Extension management is a use case of the application services too, which check packages with the signature verifier and the module checker and never run one (AD-073). It reaches the stores and Git only through these services.

Commands that change only the user's own machine or working copy ask no policy, as any editor can do the same. What they produce counts for a server only by a signed commit that the policy allows: `whisper pull` and `whisper serve` ask the policy about each path that a commit changes. Secrets stay on the machine of who stores them, and never pass through a commit.

![WhisperCMS Server Operations](../diagrams/structurizr-WhisperCMS-Component-Server-Operations.svg)
![WhisperCMS Server Operations Key](../diagrams/structurizr-WhisperCMS-Component-Server-Operations-key.svg)

## 5.9 Extension SDK and Tooling
**Summary:** Authors write plugins with a guest SDK in Rust or AssemblyScript; `whisper` starts, builds, and tests them for every language, through the host's own checks and sandbox.

The SDKs hold only what has to run inside a module, or inside an author's tests. Everything else is `whisper`'s, so one implementation serves both languages and any later one (AD-087).

![WhisperCMS Extension Development](../diagrams/structurizr-WhisperCMS-Component-Server-ExtensionDevelopment.svg)
![WhisperCMS Extension Development Key](../diagrams/structurizr-WhisperCMS-Component-Server-ExtensionDevelopment-key.svg)

| Element | Description |
| ------- | ----------- |
| **Rust SDK** | The crate `whispercms` in `crates/sdk`: one type per event of the host interface, read from its canonical JSON; the trait `Host` for the commands, with typed results; the macro `plugin!`, which registers handlers by event name, writes the entry points, and writes the custom section `whispercms-sdk`, which names the handled events; and `Recorder`, a host for native tests. `Host` is used through generics and implemented by a zero-sized type, so a command compiles to the import call. Its only `unsafe` is the bridge to the host's imports in `wasm.rs`, which runs only in WebAssembly, behind a safe API, on the allowlist. |
| **AssemblyScript SDK** | The package `@whispercms/sdk`, from `sdk/assemblyscript/assembly/`, with the same events and commands. Handlers are exports of the entry file named after their events, and the build generates the entry points from them. Its reader of JSON is written for the SDK, as no maintained library works without a compiler transform. Its `package.json` is the repository's root, so that npm can install it by Git address (AD-090). |
| **Rust Test Library** | The crate `whispercms-test` in `crates/sdk-test`, for an author's native tests: it runs `whisper extension build`, writes a test as a test file, runs `whisper extension test` with it, and gives typed results. It links no adapter: it finds `whisper` through the variable `WHISPER` or the `PATH`. |
| **Starter** | `whisper extension new` writes a plugin project in either language from templates in `crates/whisper/starters/`, filled by the use case `starter` of `application`: a handler of `request.received` that logs the path, and a test file that expects that line. The starter of themes is the only source of the default theme: `cargo xtask default-theme build` builds it into `crates/whisper/default-theme/`, the project's owner signs that, and the gates fail when the two differ (AD-132). |
| **Build** | The use case `build` of `application`, for `whisper extension build`. It reads the project's settings and compiles it through the `Toolchain` port, checks the module with the host's `ModuleReader`, composes the manifest with `domain::extension::project`, checks it as validation does, and writes `extension.toml` and `module.wasm` through the `PackageFolder` port. It never seals or signs (AD-088). |
| **Harness** | The use case `trial` of `application`, for `whisper extension test`: the package check, the sandbox, the invocation path of `invoke`, quarantine, and the budgets of a server, with one plugin and the grants each test gives. A built package is tested unsigned, and only here: `serve` and `install` still require the publisher's signature. Test files are read by `adapter-config` and modelled in `domain::extension::trial`; outcomes are compared with `Expectation::compare` (AD-089). |
| **Toolchain Adapter** | `adapter-toolchain`: `Compilers` implements `Toolchain`, and runs programs only in the project's folder and its target folder; `Folders` implements `PackageFolder`, and writes each file through a temporary file. It is used only by `whisper extension build`, never on the request path. |

`testkit` has a fake and a conformance suite of each new port: `FakeToolchain` and `MemoryFolder`. The SDKs are checked against the host's own tables of events and functions, so an event or command added to the host interface without them fails the checks (R-29).

## 5.10 Summary
**Summary:** The building block view defines WhisperCMS as a layered, event-driven, and sandboxed CMS engine.

- **Core Layer**: Domain logic, application services, and the event bus rules — pure logic behind ports.
- **Runtime Adapters**: Extension host, template engine, and agent runtime.
- **Server Layer**: Ingress, routing, and web delivery.
- **Admin Client Layer**: Local-first administration and authoring on desktop and mobile, with Git synchronization.
- **Extension Layer**: Plugins and themes isolated in WebAssembly sandboxes, some of them agentic.
- **Extension SDK**: Guest SDKs in Rust and AssemblyScript, and `whisper`'s starter, build, and harness for every language.
- **Persistence Layer**: Git plus classified embedded stores ensuring traceability and speed.
- **Security Layer**: Policy engine, secrets management, sandbox enforcement, signature verification, and the model gateway.

**Result:**
A modular system in which extension code, including agents, stays behind one isolation boundary, and the request/response cycle stays free of model interaction.
