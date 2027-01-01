# 09 Architecture Decisions
## 9.1 Overview
**Summary:** Architectural decisions in WhisperCMS are guided by immutable priorities:
1. Safety  
2. Performance  
3. User Experience (UX)  
4. Developer Experience (DX)  

No decision may trade off a higher priority for a lower one. This section records the most significant choices shaping the system’s structure, technologies, and behavior.

### 9.1.1 Summary Table
**Summary:** Architectural decisions prioritize safety, determinism, and long-term sustainability.

| ID | Decision | Core Benefit |
| --- | -------- | ------------ |
| AD-001 | Rust as language | Safety and performance |
| AD-002 | Clean Architecture with hexagonal ports | Isolation and extensibility |
| AD-003 | Git as system-of-record | Traceability and durability |
| AD-004 | Classified, engine-neutral data stores | Speed, recoverability, and freedom of engine choice |
| AD-005 | Sandboxed extensions | Containment of untrusted code |
| AD-006 | Local-first native admin clients | Secure, offline management on every platform |
| AD-007 | Zero-cost abstractions | No hidden overhead |
| AD-008 | Separate plugins/themes | Clear responsibilities |
| AD-009 | Git as sync channel | Deterministic deployment |
| AD-010 | Deterministic flows | Reproducible runtime |
| AD-011 | Declarative policies | Consistent security |
| AD-012 | Local-first design | Resilience and autonomy |
| AD-013 | Untrusted extensions | Safety by design |
| AD-014 | File-based content | Transparency and portability |
| AD-015 | Templating | Safe, familiar rendering |
| AD-016 | Agents hosted as extension code | AI capability without a trusted AI core |
| AD-017 | Model-free request path | Predictable response time |
| AD-018 | Gateway-mediated model access; what agents may change is in AD-178 | Containment and auditability of agent work |
| AD-019 | Static dispatch by default | No hidden dispatch cost |
| AD-020 | Proven crates over rewrites | Maturity and reduced supply-chain risk |
| AD-021 | Safe Rust only | Compiler-guaranteed memory safety |
| AD-022 | Functional style | Local reasoning and determinism |
| AD-023 | Contract tests with complete coverage | Refactor-safe, fully verified code |
| AD-024 | Supported platforms | Administration wherever authors work |
| AD-025 | Runtime services as adapters behind ports | A pure core and replaceable runtimes |
| AD-026 | Policy-decided change proposals — replaced by AD-178 | — |
| AD-027 | Content re-ingest; configuration by blue-green swap | Fresh content without ever mutating a running configuration |
| AD-028 | Review branch and server-held operational store — replaced by AD-178 | — |
| AD-029 | Visitor personal data outside Git; since AD-179, all that visitors send | Erasure without rewriting history |
| AD-030 | Server-side commit signer verification | Roles that direct pushes cannot bypass |
| AD-031 | Signed extension packages | Tamper-evident extension supply chain |
| AD-032 | Media with services through extensions | A small core with pluggable media services; files in the repository need none |
| AD-033 | One primary instance per site — replaced by AD-174 | — |
| AD-034 | Pinned stable toolchain | Reproducible builds and CI results |
| AD-035 | Shared test kit crate | One conformance suite per port, reusable by every implementation |
| AD-036 | Panic lints relaxed in `#[test]` functions | Idiomatic tests without weakening production rules |
| AD-037 | TOML allowlists for `dyn` and `unsafe` | Reviewable, machine-checked exceptions |
| AD-038 | Licence allowlist including MPL-2.0 | Broad crate choice without copyleft obligations on WhisperCMS code |
| AD-039 | GitHub Actions CI; mobile tests deferred | Merge gates enforced; the CI feature stays achievable |
| AD-040 | Engineering standards outside the constitution | Tools change without amending principles |
| AD-041 | Local guardrails in an `xtask` crate | One command runs every guardrail, locally and in CI |
| AD-042 | Coverage merged by source region across platforms | Platform-specific code is covered on its own platform |
| AD-043 | Observe through `tracing`, a metrics port, and OTLP push | One instrumentation API, a pure core, and any collector |
| AD-044 | Configuration in TOML, validated in the application circle | Every problem reported with its position; the format stays replaceable |
| AD-045 | Use gitoxide (`gix`) for Git | Pure Rust on every platform, and deterministic repositories |
| AD-046 | Cedar evaluates policy; owners author TOML | A verified engine decides; simple roles stay simple to write |
| AD-047 | Seal each instance's secrets in one authenticated file under a platform or operator key | Tampering is detected, credentials stay per instance, and extensions cannot reach them |
| AD-048 | Read Git through `gix` with our own working-copy writer; pulls only fast-forward | Damage and rewritten history are caught, and no repository code or Git configuration runs |
| AD-049 | Verify SSH-signed commits by the parent commit's policy, from a pinned trusted commit | Nobody can authorize themselves, and trust never comes from the remote |
| AD-050 | Content is Markdown with TOML or strict YAML front matter, checked by one schema | Authors use the format they know, and both mean exactly the same |
| AD-051 | The content index is rebuilt atomically from the checked-out commit | An index is always complete, matches one verified commit, and is never migrated |
| AD-052 | Visibility is stored as a visible-from moment and compared with a moment the caller supplies | What visitors see depends only on the commit and the moment, and needs no rebuild when time passes |
| AD-053 | Terms are identified by path and expanded to their ancestors in the index | Archives of a term include the terms below it, and every query reads one list or meets a few |
| AD-054 | Content kinds are named by slug, and custom items share the post and page shapes | A declared type is checked, indexed, and listed exactly as posts or pages are, by the same code |
| AD-055 | Queryable fields are indexed by value | A sort or one condition reads its values up to the end of its page; several conditions read their matches |
| AD-056 | Fixed addresses are stored by folded key; archives and numbered pages are recognized by shape | Any request resolves with one lookup and at most the start of one list, and a hidden item is answered as a missing one |
| AD-057 | Address collisions and reserved shapes are content problems | Two things never share an address, and a site sees every collision before publishing |
| AD-058 | Automatic redirects are derived from Git history at each rebuild | Any index of one commit redirects alike, and nothing is written for it |
| AD-059 | Content wins over declared redirects, which win over automatic ones | Publishing at an address always works, and an owner can overrule every automatic redirect |
| AD-060 | Content is sanitized last, whatever its format | One authority decides what is safe, for Markdown and every later format |
| AD-061 | Links between items are written as files and resolved when rendered | Links follow an item's address, work in editors, and never reveal hidden items |
| AD-062 | Sites may permit more HTML above a fixed floor | A site can embed what it needs, and none can permit script |
| AD-063 | Performance is gated on instructions, compared with the commit a change starts from | A slower hot path fails the pull request that causes it, on any machine |
| AD-064 | The server answers from one verified commit | Nothing changes under a visitor, and two servers can prove they serve the same; since AD-161 each request does so, and new content needs no restart |
| AD-065 | HTTP on `hyper`, without a framework | Few dependencies and exact limits; more of the protocol is ours to configure |
| AD-066 | Content is kept in memory for an interval | What is popular is not read or made again for as long as it is right; kept content is lost at a restart |
| AD-067 | The build refuses a way from a request to a model | The invariant is checked before code runs, for code not written yet |
| AD-068 | Only the ingress controller makes a request that can be answered | The compiler refuses a route around the checks |
| AD-069 | Visitors are limited by address, in memory, and named only by trusted proxies | No store or account is needed; each server counts for itself |
| AD-070 | There is no way to serve others unencrypted | Safe without knowledge; a local start needs no certificate, and every other names who encrypts |
| AD-071 | HTTPS and HTTP/2 with `hyper` and `rustls`, not Pingora | One stack on all three systems, with limits of our own for HTTP/2 |
| AD-072 | The server keeps its certificates itself | Nothing else to install; the server speaks to an authority and stores a key |
| AD-073 | One use case checks extension packages, in the application circle | Every way in checks the same things; nothing is loaded without that check |
| AD-074 | A package is a folder with a signed list of digests | Readable in Git and checkable with standard tools; publishers sign with `ssh-keygen` |
| AD-075 | The policy names trusted publishers, and no command adds one | Trust is a signed, reviewed decision; a first install takes one more step |
| AD-076 | Modules are core WebAssembly 2.0 without vectors, limited by counted work | Every platform refuses the same modules, in bounded time and memory |
| AD-077 | Extensions run in an interpreter, `wasmi`, on every platform | One behaviour everywhere and no code made at run time; 5 to 6 times slower than compiled code |
| AD-078 | Work is counted in units, and time is a second limit (processor time since AD-158) | The same invocation ends in the same place on every machine, and never takes long |
| AD-079 | A capability is requested in the manifest and granted by name in the policy | An extension never has more than both say; a new capability needs a new grant |
| AD-080 | Quarantine begins with repeated failures and ends with a trial | One failure does not stop an extension, and a broken one costs next to nothing |
| AD-081 | A request runs in phases that are types (four, and five since AD-094), and its handlers share a budget in equal, fixed shares | No phase can be skipped or repeated; 20 handlers take at most 50 ms of processor time |
| AD-082 | A handler reads its event as canonical JSON through one host call | Any language can read it, the bytes are the same everywhere, and the host writes only where it was asked |
| AD-083 | Events of requests need `observe-requests` and pass only listed headers | An administrator decides who sees visitors' requests, and nobody sees cookies, credentials, or addresses |
| AD-084 | Themes' templates are in a language the host owns and the manifest names; `jinja` is rendered by `minijinja` behind a guard of our own | Themes are written in a familiar language, and a second language can come later without changing themes |
| AD-085 | Escaping is chosen when compiling, by the place of each output; places without a safe escaper are refused | No value can add markup or script, and only HTML the host cleaned is shown unescaped |
| AD-086 | Templates are compiled in the package check, and a loaded theme keeps them for the life of the server | Validate, install, and serve decide alike, and nothing is compiled while visitors wait |
| AD-087 | One SDK per language, Rust and AssemblyScript to begin with; the build, the manifest, and the harness are `whisper`'s | Authors write typed handlers in a language they know, and one implementation builds and tests every language |
| AD-088 | A plugin's manifest is generated from its handlers, its module's imports, and its project's settings | A plugin never subscribes to or requests less or more than its code uses |
| AD-089 | The harness is the server's own check, sandbox, invocation, and budget path, with language-neutral test files | A plugin behaves in a test as it does on a server, in either language |
| AD-090 | The SDKs are used from the repository by Git address until the first release | Authors can start now, and nothing is published before it is ready |
| AD-091 | The host resolves addresses, and themes bind handlers to page kinds; content wins over a theme's own addresses | An address has one owner, and no theme can hide or uncover content |
| AD-092 | A theme's answer is data: a template and a context that refers to the host's values | HTML never passes through a theme, so it can show only what was escaped or cleaned |
| AD-093 | Lookups are host functions that borrow the request's index and moment, under `read-content` | A whole page is of one moment and one commit, and nothing is gathered that no one asked for |
| AD-094 | Requests get the phase *answer* between *propose* and *apply* | Plugins see a request before its page is made, and the answer after |
| AD-095 | Assets are served from the verified commit, at addresses with a version | Browsers may keep them for a year, and nothing unsigned is served |
| AD-096 | Built-in pages, rendered by the host without any extension, show the content when the active theme gives no page | A broken theme never takes the site down |
| AD-097 | Proposals are typed values, checked when they are made, and applied by the host to the finished page | A plugin learns at once what is wrong, and no plugin's code touches a page |
| AD-098 | Themes decide by rules in their package, and what they do not refuse is accepted | A theme needs no code for plugins, and plugins work with themes that never heard of them |
| AD-099 | Scripts need a capability of their own, whose grant names their addresses | Nobody lets foreign code run in visitors' browsers without knowing |
| AD-100 | A status or redirect of a plugin is decided before the page is made | The page always suits its status, and what is hidden never reaches the theme |
| AD-101 | The administrator orders plugins in the site configuration | Who wins is one reviewed line, not a race between plugins |
| AD-102 | Events of plugins are commands, sent after the current event, one level deep | Plugins build on each other without calling each other, and nothing can go in circles |
| AD-103 | A subscription names the values it uses, and is matched by them, not by versions | An event can grow without breaking anyone, and a real mismatch is found before a server answers |
| AD-104 | The emitter pays for those who listen from its own share | A plugin that emits much takes nothing from the others |
| AD-105 | Endpoints have one fixed place for each plugin, below `/_whisper/plugins/`, where nothing else can be | An address never depends on what else is installed, and nobody can take one over |
| AD-106 | A message is read in full, within limits, before anything of a plugin runs | Slow and huge messages cost the plugins and the site nothing |
| AD-107 | WhisperCMS checks who sent a message; plugins never hold secrets | One reviewed check in the place of one in every plugin |
| AD-108 | Endpoints answer with data of listed types, which nothing in a browser runs | A plugin cannot act as a part of the site |
| AD-109 | Plugins hand calls to services over; WhisperCMS makes them, and tells a handler what came of them | A slow or broken service never delays a page |
| AD-110 | The address that is checked is the one that is called, by a client that does nothing else | A plugin cannot reach into the operator's network, whatever a name leads to |
| AD-111 | A handler that waits is stopped, and holds no place | An endpoint can ask a service without stopping the others |
| AD-112 | The model gateway is for agents; a plugin may call any service that it is granted, a model too | The administrator decides, by name, and the rule is the same for every service |
| AD-113 | One setting names the proxy for services and certificates; the usual variables stand in for it | A server behind a proxy works, and nothing goes around it unnoticed |
| AD-114 | Dates are stored in UTC; the site's time zone only shows them | A stored date means one instant whatever the site's settings, and local time follows the zone's own rules |
| AD-115 | A site gives settings in files of their own, one for all environments and one for each that differs | A merge never takes a value to where it is not meant, and policy can say who changes what |
| AD-116 | Code reads one checked setting at a time, by its name, and only its own | It costs what is used, and there is nothing to break out of |
| AD-117 | Values reach a style only through the filter `css` | A site can choose colours and sizes, and no value can change what a style does |
| AD-118 | The content index is a `tantivy` index, for lookups and lists as well as for search | One derived store and one rebuild; other processes read it at any time; its files are mapped into memory |
| AD-119 | A search counts only what visitors see, and scores in whole numbers of our own | What is hidden can never show, not even in an order; every machine gives the same results |
| AD-120 | A site has one language, and its words follow that language's published rules | Forms of a word are found in 18 languages; irregular ones are not |
| AD-121 | A word is stored without accents, with the stems of both spellings | Whoever leaves accents out finds the same; an index has up to two stems for each word |
| AD-122 | Searches have places of their own, at most half of the processors | Costly searches never slow those who read pages; when too many search, some are told to try again |
| AD-123 | The index stores the final HTML of each item, with the moment from which it is right | A request reads HTML and does not make it; a rebuild takes longer, and the index is larger |
| AD-124 | A feed is found through its page | No second record of what exists |
| AD-125 | The identity of an entry is made of its host and file | Readers see nothing twice |
| AD-126 | Feeds have a built-in form, a theme's, and additions of plugins, and are checked | The freedom of pages, and always a correct feed |
| AD-127 | Themes write XML in templates of their own sort | Every value is escaped for its place |
| AD-128 | What plugins add to feeds comes from a fixed table | Additions that readers understand |
| AD-129 | Feeds and searches share the places for costly requests | Pages stay fast |
| AD-130 | Site and moment decide what is at the home address | Themes cannot differ about addresses; a hidden front page is as if it was not named |
| AD-131 | The host chooses the template by the hierarchy when the theme asks | Another look for one category is one more file, in every language |
| AD-132 | The default theme is built from the starter, signed by the project, and held in the program | One source; a site keeps its own copy |
| AD-133 | `whisper init` and `whisper theme add` write trust in the project | A new site has a look at once; its owner still signs that decision |
| AD-134 | One pinned Chromium checks accessibility, locally and in CI | Every change is checked alike; people still check the rest |
| AD-135 | A child theme and its parent become one theme when a server starts | Inheritance costs nothing while pages are served; a pair that does not fit is known before |
| AD-136 | A child theme has no code | Owners change the look without a compiler; the parent's code keeps its own name and grants |
| AD-137 | `parent:` names a parent's own template | A child adds to a template without copying it |
| AD-138 | Menus belong to the site, locations to the theme | Menus outlive a change of the theme; hidden content never shows in one |
| AD-139 | Menus are prepared once and marked for each page | A menu costs a page almost nothing |
| AD-140 | Templates may loop recursively, at one place of the HTML | One loop shows every level, and escaping stays right |
| AD-141 | Regions belong to the theme, widgets to the site | Widgets outlive a change of the theme; the owner decides what is shown |
| AD-142 | Every widget has a plain form | A theme shows widgets that it does not know |
| AD-143 | Widgets and menus are prepared together | A widget costs a page almost nothing |
| AD-144 | As many pages are made at once as the processors are good for | A page that has begun is finished soon |
| AD-145 | A component is a tag in Markdown that a plugin declares as data | Content outlives its plugins, and no foreign code runs for it |
| AD-146 | A mistake in a component costs only the component | No word of an author is lost to visitors |
| AD-147 | The index has the plain form, and a page the theme's | Components cost a page almost nothing, and a theme can change alone |
| AD-148 | Patterns are files without an address | One change reaches every post that shows a pattern |
| AD-149 | Content names media with a service by a name that the site chooses | Content outlives a change of the service |
| AD-150 | A media provider is a declaration, and visitors load from the service | No call, no budget, and no copy |
| AD-151 | A picture without a text makes content invalid | Everybody learns what a picture shows |
| AD-152 | The size of a picture is read from its beginning and kept in the index | Texts do not jump, and pages cost nothing more |
| AD-153 | The sitemap is written when something changes, and stored finished in the content index | Requests only read it, and memory does not grow with the site |
| AD-154 | One environment is public, and every other asks search engines to stay away | No copy of a site is found by mistake, and nobody has to think of it |
| AD-155 | Extensions filter the sitemap through typed events, and the host writes the files | Code decides, and no extension can break a file |
| AD-156 | Rules for all crawlers are repeated for each named one | A rule for one crawler opens nothing to it |
| AD-157 | Plugins read published content through the lookups of themes | One place decides what is hidden |
| AD-158 | An extension is judged by processor time, and not by the clock | A busy computer puts no plugin in quarantine and takes nothing from a page; delays are warnings |
| AD-159 | Adapters keep what threads share; the core says how it changes | The core has no hidden state, and a check keeps it so |
| AD-160 | An update of the index reads only what changed, and gives what a rebuild gives | New content is there in a second, and no index can drift from Git |
| AD-161 | A request keeps the state that it began with; states are exchanged as a whole | Nobody sees two commits in one page, and nobody waits |
| AD-162 | A server never asks its remote by itself; a notice only says "fetch" | No traffic without a cause, and nothing that a stranger says is believed |
| AD-163 | The sitemap has an index of its own | A slow filter holds up no new content |
| AD-164 | Plugins are told of the difference between two states, not of commits | Nothing hidden is named, and nothing piles up |
| AD-165 | Libraries are built without line tables for development and tests | The caches of CI fit |
| AD-166 | On Linux the server has glibc give freed memory back | A server that takes up commits for months does not grow |
| AD-167 | Two instances live in one process, and a swap exchanges a pointer | Open connections go on, and no port is handed over |
| AD-168 | Each instance has an index folder of its own, and a lock says that it is in use | A failed instance leaves the present one untouched |
| AD-169 | The settings that shape the index decide whether it is used on | A new title costs a second, not a rebuild |
| AD-170 | A new instance must show sample pages, which are made without plugins | A theme that is broken for a kind of page is never seen |
| AD-171 | Another host comes into force only if the certificate in use is for it | A site is not lost under both names |
| AD-172 | A start whose newest commit cannot be served serves the last one that was | A mistake is no outage at the next reboot |
| AD-173 | Withdrawing a right or the trust in a publisher always takes effect | An extension that cannot be without it stops, also the theme |
| AD-174 | Scaling out is the operator's concern | No cluster of our own, and no rule that decides for operators |
| AD-175 | Data of one server is never kept in a store of the site | Servers that share a store cannot overwrite each other's notes |
| AD-176 | Git says whether a change proposal was applied — replaced by AD-178 | — |
| AD-177 | What leaves the server needs the rights of that moment, from an instance that serves | Nothing goes out for a state that never was, or against a right just withdrawn |
| AD-178 | The server creates only operational data | A server that was broken into cannot change the site |
| AD-179 | Comments are a matter of plugins | A site chooses, and nothing that visitors send is in Git |
| AD-180 | Data of plugins is administered online, the core never | Moderation from anywhere, with the site out of reach |
| AD-181 | The interface of the admin client is chosen by trial, for each system | Good on every system, with evidence |
| AD-182 | Every item has an ID, its path unless the file names another | Nothing loses track of a renamed file |
| AD-183 | A site can accept merges made by a hosting service | Pull requests can be merged where they are reviewed |
| AD-184 | From 1.0 on, the host interface only grows | A site can be updated without losing its plugins or its theme |
| AD-185 | Frameworks run in the browser; templates make the page | Themes with HTMX or Svelte, without a JavaScript engine on the server |
| AD-186 | An extension needs a permission for each cookie, for the visitor's address, and for every header but the standard ones that are known to be safe | Headers are treated as everything else, and no fixed list stands in the way |
| AD-187 | The required checks of `main` have no bypass | A merge with administrator rights cannot skip them by mistake |
| AD-188 | Where browsers can read a place of a template in two ways, a value is shown only if both give the same | The guard needs no copy of a browser's parser, and stays right when browsers change |
| AD-189 | A content index belongs to the version of WhisperCMS that built it | A repair of cleaning reaches all stored pages at the first start |
| AD-190 | Clock time is measured on one small server, after every merge | A red check of a pull request means a fault, and bounds hold on the servers that most operators have |
| AD-191 | The secrets key is in one kind of file on every system, found by the store's ID | One way to explain, test, and back up; a site's folder can move; nothing depends on a desktop session |

**Result:**  
WhisperCMS’s architecture embodies its mission — *to be the safest and fastest CMS* — through deliberate, measurable design decisions that enforce safety and performance at every layer.

## 9.2 AD-001 — Adopt Rust as the Implementation Language
**Context:**  
Past CMSs (e.g., WordPress, Drupal) use dynamically typed languages with shared global state, leading to performance and security issues.

**Decision:**  
Implement WhisperCMS entirely in **Rust**.

**Rationale:**  
- Guarantees **memory safety** and **thread safety** at compile time.  
- Enables **predictable performance** via zero-cost abstractions.  
- Integrates strong async and type systems suited for IO-heavy workloads.  
- Reduces attack surface by eliminating runtime reflection or eval.  

**Consequences:**  
- Higher initial developer onboarding curve.  
- Requires custom plugin sandboxing for dynamic behavior.  
- Achieves near-native performance and verifiable determinism.

## 9.3 AD-002 — Use Clean Architecture: One Crate per Circle, Ports at the Boundaries
**Context:**  
Legacy CMS architectures entangle domain, UI, and infrastructure logic, making safety and testing difficult.

**Decision:**  
Layer the workspace as **concentric circles, each a crate or group of crates**, with hexagonal ports at the boundaries:
- `domain` — entities, value objects, and rules; no I/O, async runtime, framework, or storage-engine crates  
- `application` — use cases and the ports (traits) they need  
- Adapters — one crate per external concern (Git, content index, operational store, HTTP, models), each implementing application ports; adapters never depend on each other. Runtime services are adapters too (AD-025)  
- Binaries — composition roots, the only place concrete adapters are chosen and wired  

Source-code dependencies point inward only. Inner crates define traits; outer crates implement them; inner crates never name an adapter type.

**Rationale:**  
- Enables isolation of untrusted code.  
- Allows the system to evolve independently across layers.  
- Simplifies testing and reasoning about data flow.  
- Maps directly to WhisperCMS’s mission: *extensible, safe, and verifiable.*

**Consequences:**  
- Additional boilerplate for adapter boundaries.  
- Higher upfront design cost.  
- The `dependency-graph` guardrail of `cargo xtask check` (AD-041) reads `cargo metadata` and fails on any dependency edge not in the allowed list, and on any I/O, async-runtime, framework, storage-engine, or telemetry-backend crate reachable from `domain` or `application`.  
- Strong long-term maintainability and refactor safety.

## 9.4 AD-003 — Git as the Canonical System-of-Record
**Context:**  
Traditional databases provide transactional state but weak audit trails and non-human-readable formats.

**Decision:**  
Use **Git repositories as the primary persistence and synchronization mechanism** for configuration, content, and extensions.

**Rationale:**  
- Git provides **immutability, traceability, and versioning**.  
- Enables **distributed collaboration** without central coordination.  
- Facilitates rollback, auditing, and diff-based review.  
- Serves as the synchronization bridge between admin clients and server.  

**Consequences:**  
- Content updates depend on Git operations (commit/push/pull).  
- Slightly slower persistence for small frequent changes.  
- Gains deterministic version control and decentralized deployment.  

## 9.5 AD-004 — Classify Data Stores as Derived or Authoritative; Choose Engines per Store
**Context:**  
Git is excellent for durability but inefficient for query-heavy workloads, and some operational data — data of extensions, what visitors send, the audit log — cannot be derived from Git. An earlier version of this decision fixed SQLite/LibSQL as the single runtime cache; that proved too prescriptive, because the content index and operational data have different access patterns.

**Decision:**  
Keep embedded data stores alongside Git, each classified as exactly one of:
- **Derived:** fully rebuildable from Git; never backed up. The **content index** is derived.  
- **Authoritative:** holds data that cannot be rebuilt; backed up with tested restores. The **operational store** is authoritative. It holds the data of extensions too (AD-179).  

Each store is owned by one adapter crate and reached only through ports. Engines are embedded and chosen per store, in the plan of the feature that introduces the store.

**Rationale:**  
- Provides **fast local reads** and durable operational state without an external service.  
- Makes it explicit which data is disposable and which is irreplaceable.  
- Lets each store use the engine best suited to it (for example, a search engine for the index).  
- Keeps engine types out of the domain, so engines can be replaced behind their ports.  

**Consequences:**  
- A `rebuild-index` command recreates the content index, and CI verifies that a rebuild matches the incremental index.  
- Authoritative stores need forward-only migrations, crash-safe durability, backups, and restore tests.  
- No cross-store queries or transactions.  
- Each instance maintains its own content index; no global database.

## 9.6 AD-005 — Sandbox All Extension Code
**Context:**  
Untrusted plugins in legacy CMSs are a primary source of security breaches.

**Decision:**  
Execute all plugin and theme logic in **WebAssembly sandboxes**.

**Rationale:**  
- Prevents arbitrary filesystem and network access.  
- Ensures **capability-based security** per extension.  
- Supports dynamic behavior without sacrificing safety.  
- Aligns with “no arbitrary code execution” principle.  

**Consequences:**  
- Limited dynamic power compared to fully native code.  
- Requires explicit capability declarations.  
- Guarantees isolation, reproducibility, and containment of untrusted logic.

## 9.7 AD-006 — Local-First Administration Through Native Admin Clients
**Context:**  
Traditional CMSs expose web-based admin panels, often insecure or dependent on continuous connectivity.

**Decision:**  
Provide **local-first** administration and authoring through native admin clients on macOS, Windows, Linux, Android, iOS, and iPadOS, instead of a remote admin API.

**Rationale:**  
- Keeps administrative operations **local-first** and offline-capable.  
- Eliminates remote attack surface for site management.  
- Leverages Git for all synchronization.  
- Provides a familiar workflow without exposing privileged APIs.  

**Consequences:**  
- Requires installation of an admin client on each device used for administration.  
- Admin clients must be built and tested for six platforms.  
- Limits remote collaborative editing without Git integration.  
- What plugins keep on a server is administered there, not in admin clients (AD-180).  
- Gains strong security posture and consistent UX.

## 9.8 AD-007 — Prioritize Zero-Cost Abstractions
**Context:**  
Layered systems often degrade performance due to unnecessary indirection.

**Decision:**  
Mandate **zero-cost abstractions** across all modules.

**Rationale:**  
- Prevents hidden runtime, memory, or security costs.  
- Encourages explicit design and measurable verification.  
- Aligns with the Rust philosophy of *“you only pay for what you use.”*  

**Consequences:**  
- Requires profiling and justification for every abstraction.  
- Discourages overly generic frameworks or hidden indirection.  
- Results in high performance and easy reasoning about cost.

## 9.9 AD-008 — Separate Plugins and Themes
**Context:**  
Mixing logic and presentation leads to unpredictable interactions and security issues.

**Decision:**  
Strictly separate **plugins (behavior)** from **themes (presentation)**. Themes own the site's page routes, request handling (including form submissions), and presentation, and may hand validated visitor input over to plugins. Plugins answer events with response proposals, which the theme accepts or discards, and may declare endpoint routes of their own (for example webhooks and callbacks) outside the theme's page routes. Plugins never modify presentation, and what extensions may change is in AD-178.

**Rationale:**  
- Prevents logic injection through templates.  
- Keeps presentation layers predictable and safe.  
- Enables independent lifecycle management.  
- Supports parallel development of UI and business logic extensions.  

**Consequences:**  
- Reduces flexibility for tightly coupled features.  
- Requires dual repositories for complex extensions.  
- Gains strong maintainability and isolation of concerns.

## 9.10 AD-009 — Use Git as Synchronization Channel (Not API)
**Context:**  
Typical headless CMSs synchronize admin and delivery through APIs or message queues, which introduce latency and complexity.

**Decision:**  
Synchronize admin clients and servers exclusively through **Git push/pull operations**. Servers only pull (AD-178).

**Rationale:**  
- Eliminates runtime network APIs between admin and server.  
- Simplifies deployment and synchronization.  
- Guarantees **traceable, atomic configuration updates**.  
- Works seamlessly with distributed workflows (e.g., self-hosted Git, GitHub).  

**Consequences:**  
- Delayed propagation of changes (requires Git push/pull).  
- No real-time preview unless locally configured.  
- Gains versioned, verifiable state transitions.

## 9.11 AD-010 — Deterministic Startup and Delivery Flows
**Context:**  
Unordered initialization and unbounded hooks cause instability in traditional CMSs.

**Decision:**  
Define **explicit startup and request-delivery sequences**.

**Rationale:**  
- Guarantees reproducibility and safe initialization order.  
- Simplifies reasoning, testing, and debugging.  
- Ensures all extensions registered before first request.  
- Aligns with “local reasoning” and determinism principles.  

**Consequences:**  
- Slightly slower startup due to explicit checks.  
- A running server never reloads configuration or extensions; such changes are applied by a new instance (AD-027).  
- Gains full transparency and predictable runtime state.

## 9.12 AD-011 — Use Declarative Policies for Authorization
**Context:**  
Imperative access control is error-prone and inconsistent across modules.

**Decision:**  
Implement **declarative authorization** through a policy engine.

**Rationale:**  
- Centralized, auditable security model.  
- Clear separation of enforcement and logic.  
- Simplifies testing and compliance verification.  
- Enables policy-as-code lifecycle with versioning.  

**Consequences:**  
- Policies also hold which automations of extensions are approved (AD-178) and which commit signers may change which paths (AD-030).  
- Requires learning syntax for policy authors.  
- Adds runtime policy evaluation step (minimal cost).  
- Gains consistency, traceability, and compliance readiness.

## 9.13 AD-012 — Favor Local-First Design
**Context:**  
Cloud-first architectures depend on continuous connectivity and centralized services.

**Decision:**  
Design WhisperCMS as a **local-first system** where every site is self-contained.

**Rationale:**  
- Enables offline operation and independence from external services.  
- Simplifies hosting and reduces operational risk.  
- Aligns with decentralized, Git-driven philosophy.  

**Consequences:**  
- Synchronization latency between environments.  
- Requires merge conflict handling in Git.  
- Gains resilience, autonomy, and simplicity.

## 9.14 AD-013 — Treat Extensions as Untrusted Code
**Context:**  
Historical CMS compromises stem from unverified third-party code.

**Decision:**  
Treat all extensions as **untrusted, regardless of source**; trust is never earned or granted to extension code.

**Rationale:**  
- Enforces principle of least privilege.  
- Prevents code injection and privilege escalation.  
- Simplifies audit and threat modeling.  

**Consequences:**  
- Restricts extension capabilities by default.  
- Requires manifest review and explicit permission grants.  
- Guarantees systemic safety regardless of plugin source.

## 9.15 AD-014 — Prefer Deterministic File-Based Content
**Context:**  
Dynamic CMSs often rely on mutable databases that lose structure and human readability.

**Decision:**  
Store content in **human-readable formats** (Markdown, YAML, TOML, JSON) within Git.

**Rationale:**  
- Ensures content durability beyond system lifespan.  
- Enables manual inspection, diffs, and merges.  
- Supports external tooling and interoperability.  

**Consequences:**  
- Large sites require incremental syncs.  
- Slightly higher I/O during bulk updates.  
- Gains transparency, portability, and future-proof storage.

## 9.16 AD-015 — Use Templating for Presentation
**Context:**  
Templating must be safe, performant, and familiar.

**Decision:**  
Adopt a template-based approach for theme rendering.

**Rationale:**  
- Sandboxed and precompiled for performance.  
- Safe against injection and template-time execution.  

**Consequences:**  
- Requires pre-defined template contexts.  
- No arbitrary template evaluation at runtime.  
- Gains both performance and safety.

## 9.17 AD-016 — Host Agents as Extension Code
**Context:**  
AI-assisted capabilities are expected of a modern CMS, but building them into the core would widen the trusted base and tie the core to particular models.

**Decision:**  
Let extensions declare **agents** (agentic extensions) and have the core **host** them. Agents are extension code: they are packaged in the extension's WebAssembly module and run in its sandbox. The core contains no agents and no AI features of its own.

**Rationale:**  
- Keeps the trusted core free of AI logic and model dependencies.  
- Applies the existing isolation, capability, and policy rules to agents unchanged.  
- Keeps models optional: WhisperCMS runs without one.  

**Consequences:**  
- WhisperCMS gains an agent runtime, a runtime adapter (AD-025), that schedules and supervises agent tasks.  
- Being agentic grants no additional trust; the plugin/theme separation still applies.  
- Agents must be declared in the manifest and are registered at startup.  
- With no agentic extension installed, the agent runtime and model gateway impose near-zero overhead.  
- Agents run in admin clients first, and on servers change only operational data (AD-178). Several servers are the operator's concern (AD-174).

## 9.18 AD-017 — Keep Model Interaction Out of the Request/Response Cycle
**Context:**  
Model interaction is the slowest and least predictable work in the system, and its output is not deterministic. The request/response cycle is response-time-sensitive.

**Decision:**  
Allow **no model interaction inside the request/response cycle**. Agents run as tasks outside it, and no request waits for an agent task.

**Rationale:**  
- Protects request latency targets from model latency and outages.  
- Keeps delivery deterministic: it depends only on committed state, and on the operational data that plugins show.  
- Contains failures: a failed or slow agent task cannot affect a response.  

**Consequences:**  
- The model gateway is not available to request-path handlers; a model request made from the request path is denied.  
- One exception (constitution 5.0.0): a plugin's endpoint may wait, within a strict time budget, for an external service that an administrator granted it to wait for, whatever that service is (AD-112).  
- Agent results reach visitors as content that an administrator committed, or as operational data that a plugin shows (AD-178).  
- A page cannot contain output generated by a model during its request.

## 9.19 AD-018 — Mediate Model Access Through the Model Gateway; Agents Propose, the Core Decides
**Changed by AD-178 on 2026-12-29:** what follows about change proposals no longer holds. Agents prepare changes in admin clients, and change only operational data on servers. What it says of the model gateway stands.

**Context:**  
An agent combines untrusted extension code with untrusted model output. Direct access to models or direct write access to content would bypass capability checks, the audit trail, and the site owner's control.

**Decision:**  
Route every model request of an agent through the **model gateway**, an outbound adapter (`adapter-models`) that only agent tasks can reach. Give agents no write access to content, configuration, data stores, or Git: their only action that changes anything is submitting a **change proposal**. The core validates each change proposal, records it with its author and reasoning in the operational store, and the policy engine decides it — apply automatically, require human approval, or reject — under the rule that applies to all extension code (AD-026). Applied changes are **Git commits** attributed to the extension identity. Agents can never approve change proposals, change approval policy, or widen their own permissions.

**Rationale:**  
- Provides one enforcement point for model capability, policy, usage limits, and credentials.  
- Keeps model credentials out of extension code.  
- Treats model output as untrusted data, like any other extension output.  
- Makes every agent-originated change attributable, reviewable, and reversible.  
- Keeps the site owner in control through human-authored policy, with human approval whenever policy requires it or no policy applies.  

**Consequences:**  
- Model access is a separate capability, declared per agent and granted explicitly.  
- Agent tasks run under their own budgets, covering execution and model usage.  
- The capability interface exposed to agents contains no write operation other than change-proposal submission; tests confirm every other write path rejects agent identities.  
- Admin clients need a change-proposal review workflow, which uses the review branch (AD-028).  
- Agent-originated commits follow the same branch and promotion rules as any other change.  
- Each agent task records a trace of its trigger, model interactions, change proposals, and outcome.

## 9.20 AD-019 — Static Dispatch by Default
**Context:**  
Dynamic dispatch adds indirection, blocks inlining, and hides cost — contrary to the zero-cost rule (AD-007).

**Decision:**  
Consume ports through **generic type parameters and trait bounds** resolved in the composition root, with native `async fn` in traits. Use `dyn` only where static dispatch is impossible: truly heterogeneous runtime collections, extension instances loaded at runtime, or type erasure required by an external crate.

**Rationale:**  
- Makes static dispatch the zero-cost default.  
- Keeps every use of dynamic dispatch deliberate and visible.  

**Consequences:**  
- Longer type signatures and compile times, which are not accepted as reasons for `dyn`.  
- Every `dyn` carries a comment explaining why, is listed in the plan, and is on an allowlist that CI checks.

## 9.21 AD-020 — Use Proven Crates; Don't Rewrite What Exists
**Context:**  
Hand-written infrastructure must rediscover years of fixes; careless dependency choices increase supply-chain risk (R-06).

**Decision:**  
Before writing infrastructure code, name an existing crate or justify writing it. Prefer de-facto standard crates, then widely used and healthily maintained crates, then our own code. A crate is healthily maintained if it has a release or meaningful commit in the last 24 months, more than one maintainer or organisational backing, no unresolved RustSec advisories, documentation, and an allowlisted licence.

**Rationale:**  
- Leverages mature, well-tested code.  
- Applies a consistent, reviewable bar to every dependency.  

**Consequences:**  
- Each new dependency is recorded with its reason in the feature plan; abandoned or single-purpose micro-crates need explicit approval.  
- `cargo-deny` checks advisories, licences, bans, and duplicate versions.

## 9.22 AD-021 — Safe Rust Only
**Context:**  
Rust was chosen (AD-001) for compile-time memory and thread safety. `unsafe` code opts out of those guarantees.

**Decision:**  
Forbid `unsafe` in every crate except those on a reviewed allowlist, and never permit it in `domain` or `application`. `unsafe` is allowed only for platform APIs reachable solely through FFI, or for a measured performance need no safe construct or crate can meet.

**Rationale:**  
- Preserves the guarantees that motivated the choice of Rust.  
- Confines any residual risk to small, reviewed, documented modules.  

**Consequences:**  
- Allowlisted crates confine `unsafe` behind safe APIs, document every block's safety invariants, and run under Miri in CI, unless their entry says why Miri cannot check them (AD-166).  
- When crates otherwise tie, ones that forbid `unsafe` are preferred.

## 9.23 AD-022 — Functional Style in Idiomatic Rust
**Context:**  
Determinism (AD-010) and local reasoning depend on code without hidden state or side effects.

**Decision:**  
Write domain and application logic as **pure functions over immutable data** ("functional core, imperative shell"), with side effects confined to adapters. Make illegal states unrepresentable with newtypes and enums, keep functions total (failure is a `Result` or `Option`, never a panic), and follow the Rust API Guidelines with Clippy's `all` and `pedantic` groups denied.

**Rationale:**  
- Pure, strongly typed code is easy to reason about and to test through its contracts.  
- Removes whole classes of runtime failure, such as panics on unexpected input.  

**Consequences:**  
- `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, and unchecked indexing are not used outside tests; impossible cases are ruled out by types instead.  
- Every public item documents its contract.

## 9.24 AD-023 — Contract Tests with Complete Coverage
**Context:**  
Tests tied to implementation details break on every refactor and stop protecting behavior, while untested code hides defects.

**Decision:**  
Test only through **contracts** — public traits and public function signatures with their documented behavior, and the external interfaces of binaries (CLI, HTTP, and an admin client's bridge commands and UI behavior) — and require **100 % line, region, and function coverage** reached through those contract tests alone, with no exclusions.

**Rationale:**  
- Implementations can change freely while contracts are guaranteed.  
- Full coverage through contracts proves that every line serves observable behavior.  

**Consequences:**  
- Tests live in each crate's `tests/` directory or in doctests, never in modules inside `src/`.  
- Test doubles are fakes that implement port traits; each port should have a conformance suite that every implementation passes.  
- Code no contract can reach is removed.  
- Coverage is merged across the platform matrix; scheduled mutation testing detects tests without real assertions.

## 9.25 AD-024 — Supported Platforms
**Context:**  
Site owners administer and write from desktops, tablets, and phones, while servers run on common desktop and server operating systems.

**Decision:**  
Support the **server** on macOS, Windows, and Linux, and **administration and authoring** on macOS, Windows, Linux, Android, iOS, and iPadOS. Keep `domain` and `application` platform-independent, with platform-specific code only in adapters and binaries.

**Rationale:**  
- Gives every author the same local-first workflow on the device they use.  
- A portable core keeps platform differences small and contained.  

**Consequences:**  
- CI builds and tests every component on every platform it runs on, using devices, emulators, or simulators for mobile.  
- On iOS and iPadOS, which prohibit JIT compilation, the extension sandbox runs without a JIT and is slower than on other platforms (TD-12).  
- Cross-platform release engineering is a standing risk (R-10).

## 9.26 AD-025 — Runtime Services as Adapters Behind Ports
**Context:**  
The extension host, template engine, and agent runtime are stateful runtime services that manage sandboxes, threads, and I/O. Placing them in the core would put side effects and runtime crates into `domain` and `application`, contrary to AD-002 and AD-022.

**Decision:**  
Implement the extension host, the template engine, and the agent runtime as **runtime adapters**: adapter crates implementing application ports. The model gateway (`adapter-models`) and the policy engine are **outbound adapters**. The event bus stays in the core only as pure logic — typed events, phase rules, and dispatch order; executing the handlers is the extension host's job. `domain` and `application` hold only pure rules and ports. The admin client's preview extension host is a runtime adapter too.

**Rationale:**  
- Keeps the core pure, deterministic, and testable through fakes.  
- Confines WebAssembly, scheduling, and template crates to the adapters that need them.  
- Lets server and admin clients use different runtime adapters (for example a sandbox without JIT on iOS and iPadOS) behind the same ports.  

**Consequences:**  
- The dependency-graph test treats runtime adapters like any other adapter: they never depend on each other, and only binaries wire them.  
- Request-path use cases still take no model-gateway port (AD-017).  
- Each runtime adapter needs a port conformance suite.

## 9.27 AD-026 — Extensions Propose; the Core Decides; Humans Approve When Policy Requires
**Replaced by AD-178 on 2026-12-29.** Nothing of it was built. It is kept for its reasons.

**Context:**  
AD-018 originally required human approval for every agent change proposal unless a narrowly scoped policy approved it. Requiring a human for every routine change creates approval fatigue (R-16), and the same containment problem applies to all extension code — plugins, themes handling visitor input, and agents alike.

**Decision:**  
No extension code has direct write access to content, configuration, data stores, or Git; its only way to change anything that persists is a **change proposal**, distinct from a **response proposal**, which affects only the response being served and never persists. The core validates each change proposal against schema and policy and records it with its author and reasoning. For every valid change proposal the **policy engine decides** one of: **apply automatically**, **require human approval**, or **reject**. Approval policies are declarative, versioned in Git, and created or changed only by humans. A change proposal that **no policy covers requires human approval** (fail closed). Every decision, automatic or human, is recorded with the policy or person that made it. Extensions cannot approve change proposals, change approval policy, or widen their own permissions.

**Rationale:**  
- The core is always in the loop; a human is in the loop when policy requires it.  
- Routine, low-risk changes no longer wait for a person, while anything unforeseen still does.  
- One rule for all extension code keeps the trust model simple.  

**Consequences:**  
- The host interface exposed to extensions contains no write operation other than change-proposal submission; tests confirm that a change proposal no policy covers is held for human approval.  
- Policy quality becomes a safety concern: an overly broad auto-apply policy is a risk (R-16).  
- Supersedes the approval rule originally stated in AD-018, which now refers to this decision.

## 9.28 AD-027 — Re-Ingest Content; Apply Configuration by Blue-Green Swap
**Context:**  
Servers must pick up new commits without restarts for every content edit, while AD-010 requires that a running instance's configuration and extensions never change.

**Decision:**  
A server **loads configuration once, at startup**. A pulled commit that changes **only content** is applied to the running instance by **re-ingesting** it. A commit that changes **configuration, extensions, or policies** is applied by **starting a new instance** on that commit and **switching traffic** to it only when it is ready (**blue-green**). Admin clients may reload their local preview sandbox when the administrator changes extensions or configuration; the startup-only rules govern servers.

**Rationale:**  
- Content changes, the most frequent kind, go live without downtime.  
- A running instance never changes its configuration, so identical configuration keeps producing identical runtime state.  
- A failed new instance never receives traffic; the old one keeps serving.  

**Consequences:**  
- Hosts need capacity for two instances during a swap (R-19).  
- Integration tests verify that a configuration change is never applied to a running instance.  
- Replaces the "safe reload protocol" once planned under TD-01.

## 9.29 AD-028 — Exchange Change Proposals on a Review Branch; Servers Hold the Operational Store
**Replaced by AD-178 on 2026-12-29.** Nothing of it was built. It is kept for its reasons. That servers hold the operational store stands.

**Context:**  
Change proposals arise on servers (visitor submissions, server-side agents, plugins), but human approval happens in local-first admin clients, and there is no remote admin API (AD-006, AD-009). Where the operational store lived, and how change proposals reached administrators, was open (formerly TD-13).

**Decision:**  
Each **server holds its own operational store** — authoritative and backed up. The server pushes pending change proposals that require human approval, **without visitor personal data**, to a dedicated **review branch** in the site repository that is **never served**. Admin clients pull the review branch; administrators approve or reject by **committing their decisions** to it. The server pulls the decisions, applies approved change proposals, and records every decision in its audit log.

**Rationale:**  
- Keeps Git as the only channel between admin clients and servers.  
- Review works offline like every other admin operation and synchronizes when a connection is available.  
- Decisions are signed, attributable commits.  

**Consequences:**  
- Servers need push access to the review branch, and policy must restrict which signers may commit decisions to it.  
- Concurrent decisions can conflict on the review branch (R-18).  
- How several servers of a site share the store is the operator's concern (AD-174).  
- The review branch is cleared of what is decided (AD-176).

## 9.30 AD-029 — Keep Visitor Personal Data Out of Git
**Extended by AD-179 on 2026-12-29:** nothing that visitors send enters Git, the text of comments included, so Git needs no pseudonymous identifiers either.

**Context:**  
Visitor submissions such as comments carry personal data. Git history is immutable and replicated, so personal data committed to it cannot be erased without rewriting history on every clone.

**Decision:**  
Never commit visitor personal data (names, email addresses, IP addresses) to Git. Hold it only in the **operational store** and reference it from Git by **pseudonymous identifiers**. An approved comment is committed with only its approved text and a pseudonymous submitter identifier; display data is joined from the operational store when rendering.

**Rationale:**  
- Erasure deletes the data in one place without rewriting history.  
- Git stays shareable and replicable without spreading personal data.  

**Consequences:**  
- Rendering visitor display data needs a lookup in the operational store.  
- Losing the operational store loses that display data, which raises the importance of its backups (R-15).  
- A check rejects visitor personal data in committed content.

## 9.31 AD-030 — Verify Commit Signers Before Serving
**Context:**  
Admin roles are enforced by admin clients, but anyone with push access to the Git remote could bypass them with a direct push.

**Decision:**  
Before serving a commit, a server verifies that **every new commit is validly signed** and that its **signer is authorized by policy for the paths it changes**. An unauthorized commit is **refused and reported**, and the server keeps serving the **last verified commit**.

**Rationale:**  
- Roles hold even when the Git remote is reachable by other tools.  
- Makes signed commits an enforced control rather than a convention.  

**Consequences:**  
- Signer-to-path authorization becomes part of the versioned policy.  
- Integrity and signer checks run at startup and on every pull.  
- Signing keys must be managed and can be compromised (R-21).

**Extended by AD-183 on 2026-12-29:** a site may permit merges made by its hosting service, whose commits are then checked one by one.

## 9.32 AD-031 — Sign Extension Packages
**Context:**  
Extensions arrive through Git or a marketplace. Without signatures, a tampered or substituted package would be indistinguishable from the original.

**Decision:**  
Extension packages are **signed by their publisher**. The signature is verified **on install and on every load**, and an **unsigned or mismatched package is not loaded**. How is said in AD-073 to AD-076.

**Rationale:**  
- Detects tampering anywhere between publisher and runtime.  
- Ties each package to an accountable publisher.  

**Consequences:**  
- Publishers need signing keys and a way to rotate them (R-21).  
- Signature verification is part of startup and adds a small, measured cost.  
- Signing proves origin, not safety: extensions remain untrusted (AD-013).

## 9.33 AD-032 — Provide Media Through Extensions
**Context:**  
Media storage, delivery, and transformation vary widely, and many external services already provide them. Large binary files also fit poorly into a Git repository.

**Decision:**  
Files in the site's `media/` folder are stored in its repository and delivered by the server, without an extension. Media that are kept with an external service are stored, delivered, and transformed by **that service**, which an extension connects. The core provides **typed media references** in content, their checks, and the **extension point for media providers**.

**Corrected (2026-12-26):**  
This decision said that all storage and delivery of media are done by extensions. The server has delivered `media/` since AD-064, and stays able to do so without a plugin. An extension does not store or deliver either: it says where the service has a medium (AD-150). Specification: `specs/037-media-references/`.

**Rationale:**  
- Keeps the core small, and lets a site keep large binaries out of its repository.  
- Lets site owners choose the media service that fits them.  

**Consequences:**  
- A small site needs no media provider. One with many or large files can use a service.  
- Providing media needs no access to the network (AD-150). A plugin that does more with a service calls it through the capability-gated outbound network service.

## 9.34 AD-033 — One Primary Instance per Site Owns the Authoritative Stores
**Replaced by AD-174 on 2026-12-29.** Nothing of it was built. It is kept for its reasons.

**Context:**  
A site may run on several server instances, for scale-out or during a blue-green swap. Each instance holding its own operational store would split visitor personal data and pending change proposals across instances, so no instance could render every comment or see every proposal, and background work would run once per instance.

**Decision:**  
Each site has exactly one **primary instance**. It owns the operational store and the extension data store and is their only writer. Other instances forward change proposals and visitor submissions to the primary and read a replica of the data they need to render. Scheduled events and agent tasks on servers run only on the primary. During a blue-green swap, store ownership passes to the new instance only once it is ready.

**Rationale:**  
- A single writer keeps each authoritative store consistent and simple to back up and restore.  
- Stores stay embedded (Principle IV); no separately operated database service is needed.  
- Background work runs exactly once.  

**Consequences:**  
- Instances communicate with the primary through an internal, mutually authenticated channel. It is not an admin API: it carries only forwarded submissions, proposals, and read replicas.  
- If the primary is unavailable, other instances keep serving content but queue submissions until it returns.  
- The engine chosen for each authoritative store must support read replicas, or the plan must provide them.  

## 9.35 AD-034 — Pin One Stable Rust Toolchain
**Context:**  
Rust releases every six weeks. Unpinned builds can change results between CI runs when a new release ships, such as a new Clippy lint failing a denied group.

**Decision:**  
`rust-toolchain.toml` pins one specific stable release; edition 2024; the minimum supported Rust version equals the pinned release. The pin changes only in its own pull request that passes every merge gate. A pinned nightly is used only for verification tools (Miri, and coverage features that need it), never to build the product.

**Consequences:**  
- CI results are reproducible.  
- Toolchain updates are deliberate, small pull requests.  

## 9.36 AD-035 — Share Fakes and Conformance Suites Through a `testkit` Crate
**Context:**  
Each port should have one conformance suite that every implementation, including fakes, passes (Principle XVI). Tests may live only in each crate's `tests/` directory, and one crate's `tests/` cannot be imported by another, so suites written there could not be reused by adapters.

**Decision:**  
Add a `testkit` crate holding in-memory fakes of the ports and their conformance suites as public functions. It depends on `domain` and `application`; every other crate may use it only as a dev-dependency. The dependency-graph test enforces both rules.

**Rationale:**  
- One suite per port, written once and run by every implementation.  
- Shipped binaries never contain test code.  

**Consequences:**  
- `testkit` is workspace code, so it is covered at 100 % by its own `tests/`, which run every suite against its fake.  
- `application` dev-depends on `testkit`, which depends on `application`. Cargo allows this cycle for integration tests, which link the same library build.  

## 9.37 AD-036 — Allow Panicking Constructs Only in `#[test]` Functions
**Context:**  
Principle XV bans `unwrap`, `expect`, `panic!`, and unchecked indexing in non-test code. In tests, a failed assertion or `unwrap` is how failure is reported.

**Decision:**  
`clippy.toml` allows `unwrap`, `expect`, `panic!`, and indexing inside `#[test]` functions. Test helpers and conformance suites, which are not `#[test]` functions, use assertion macros or return `Result`. Every other lint applies to test code unchanged.

**Consequences:**  
- Tests stay short and idiomatic; production rules are not weakened.  

## 9.38 AD-037 — Keep the `dyn` and `unsafe` Allowlists in TOML
**Context:**  
Principles II and XIV allow `dyn` and `unsafe` only through reviewed allowlists, which CI must check.

**Decision:**  
`allowlist.toml` in the repository root holds `[[dyn]]` and `[[unsafe]]` entries, each naming the location, the reason, and the plan that approved it. CI fails on any use that is not listed and on any entry that no longer matches the code.

**Consequences:**  
- Every exception is reviewed in a pull request and traceable to a plan.  

## 9.39 AD-038 — Allow Permissive Licences and MPL-2.0
**Context:**  
WhisperCMS is Apache-2.0. Dependencies must not impose obligations on WhisperCMS code.

**Decision:**  
`cargo-deny` allows MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, and MPL-2.0. MPL-2.0 crates are used unmodified; its copyleft applies only to changed MPL-2.0 files. Any other licence needs a pull request that changes the list.

**Consequences:**  
- Widely used MPL-2.0 crates remain available.  
- Modifying an MPL-2.0 crate's files requires publishing those changes.  

## 9.40 AD-039 — Run CI on GitHub Actions, and Test on Mobile from the First Admin Client
**Context:**  
The repository is hosted on GitHub, which offers macOS, Windows, and Linux runners as well as Android emulators and iOS simulators. Running test suites and collecting coverage on mobile emulators and simulators is the hardest CI work in the project, yet no code runs on mobile until the first admin client exists.

**Decision:**  
CI runs on GitHub Actions, and every merge gate is a required status check on `main`. From feature 02, every crate is built and tested on macOS, Windows, and Linux, and the crates used by admin clients are built for Android, iOS, and iPadOS. Running their tests on mobile devices, emulators, or simulators starts with feature 41, before the first admin client on phones (Principle XVIII.5).

**Changed by AD-181 on 2026-12-29:** the first admin client is one for desktops, before the public launch. Features 41 and 43, for phones and tablets, come after it.

**Consequences:**  
- The CI feature (02) is achievable without mobile test infrastructure.  
- Until feature 41, a mobile-only defect in shared crates can be caught only by building, not by tests (R-24).  
- It is implemented as six required checks (`check` on each desktop platform, `timing`, which is `performance` since AD-190, and, since AD-063, `benchmarks` on Linux, and merged `coverage`) that only call `cargo xtask`; the timing tests have a job of their own because their bounds hold in a release build, while `check` builds for coverage, and are run on macOS and Windows on demand, because shared Windows runners take over 15 minutes for them, so a regression in speed on those platforms alone is found only by running them there; the mobile builds are the guardrails `mobile-android` and `mobile-ios` of the local check, which compile libraries without linking and so run on every machine; CI runs the first on Linux and the second on macOS, as what they build does not depend on the machine.  

## 9.41 AD-040 — Name Tools in Engineering Standards, Not the Constitution
**Context:**  
The constitution named specific lints and tools. Replacing a tool, such as a different coverage or audit tool, would have required a constitutional amendment, even though the rule it enforces did not change.

**Decision:**  
The constitution states rules and what enforces them in general terms. [`docs/contributing/engineering-standards.md`](../contributing/engineering-standards.md) names the tools, lints, configuration, and CI. It changes through a reviewed pull request, but a change must not stop enforcing any MUST rule, and the constitution wins any conflict.

**Consequences:**  
- Tool changes are ordinary pull requests.  
- Reviewers must check that a standards change keeps every rule enforced.

## 9.42 AD-041 — Run Local Guardrails from an `xtask` Crate
**Context:**  
The constitution's guardrails combine external tools (rustfmt, Clippy, cargo-llvm-cov, cargo-deny, cargo-audit) with checks no tool provides: allowed dependency edges, banned crates reachable from the core, the `dyn` and `unsafe` allowlist, and source rules such as no test modules in `src/`. Contributors need one command that runs all of them, and CI must run the same command so the two never disagree.

**Decision:**  
A Rust crate, `xtask`, run as `cargo xtask check`, implements the custom checks by parsing `cargo metadata` and the sources with `syn`, and runs the external tools after checking that each is installed at its minimum version. It reports every guardrail as passed, failed, or not applicable, never stops at the first failure, and exits non-zero if any failed. `xtask` sits outside the circles of AD-002: it depends on no workspace crate, and no crate may depend on it. It is held to the same lints, contract tests, and 100 % coverage as product code.

**Rationale:**  
- One portable command on macOS, Windows, and Linux, with no shell scripts or extra runtimes.  
- Parsing the syntax tree finds `dyn`, `unsafe`, and `cfg` exactly, with no false hits in comments or strings.  
- The custom checks are pure functions tested against fixture workspaces.

**Consequences:**  
- The dependency-graph test of AD-002 is the `dependency-graph` guardrail, and the CI scripts the engineering standards once named are the `source-rules` guardrail.  
- A new guardrail is added to `xtask`, with contract tests, rather than to CI configuration alone.  
- The tools' versions are pinned in the engineering standards and verified by `xtask` before use.  

## 9.43 AD-042 — Merge Coverage by Source Region Across Platforms
**Context:**  
Principle XVII.4 requires platform-specific code to be covered on its own platform, with coverage merged across the CI platform matrix before the 100 % threshold is checked. LLVM's raw profiles can be merged only for identical binaries, which differ per platform, and LCOV files carry no region data, so the regions metric would be lost.

**Decision:**  
Each platform exports its code regions by source location (`cargo xtask coverage export`): workspace-relative path with `/` separators, start and end, execution count, and whether the region begins a function. `cargo xtask coverage merge` counts a region as covered when any platform, through any instantiation, ran it; a function when its first region is covered; and a line when a region starting on it, or else the innermost region spanning it, is covered. It fails below 100 % on any metric and lists each uncovered location.

**Rationale:**  
- Source spans are identical on every platform, while binaries and absolute paths are not.  
- Counting a region covered when any instantiation ran it is the plain meaning of "100 % of the regions of workspace code".  
- The local `coverage` guardrail keeps LLVM's stricter per-instantiation summary, so a change that passes locally also passes the merge.

**Consequences:**  
- Line totals can differ slightly from LLVM's report, which also counts lines outside code regions; region and function totals match it.  
- Until platform-specific code exists, the merge gives the same result as each platform. The first feature that adds such code decides how the local single-platform check treats code for other platforms.

## 9.44 AD-043 — Observe Through `tracing`, a Metrics Port, and OTLP Push
**Context:**  
Principle XIII requires spans, structured logs, and metrics, and typed, contextual errors. Every later feature adds its own instrumentation to this baseline, so the API it uses must be settled first. The core must stay free of I/O and telemetry back ends, and operators should be able to use the monitoring tools they already run.

**Decision:**  
Code emits spans and events with the `tracing` facade. Metrics go through a `Metrics` port in `application`, with static dispatch and typed descriptors declared once in a catalogue. The `adapter-telemetry` crate builds the diagnostics subscriber (human-readable or JSON on standard error), implements the port with the OpenTelemetry SDK, and pushes metrics, and optionally spans, to a collector over OTLP/HTTP with protobuf bodies. Only binaries install the subscriber, once, before any work. Library crates define typed errors with `thiserror`; binaries render the cause chain and map errors to fixed exit statuses. `domain::Sensitive<T>` redacts secrets in every text form.

**Rationale:**  
- `tracing` is the ecosystem's common facade, so dependencies' spans and events join ours.  
- A port keeps metrics testable with an in-memory fake and keeps the SDK out of the core, which the `telemetry-backend` banned category enforces.  
- Pushing OTLP to a collector works with every major monitoring system without the server listening on another port.

**Consequences:**  
- `tracing` is allowed in `application` and adapters; `tracing-subscriber` and the OpenTelemetry crates are not reachable from `domain` or `application`.  
- Export has no TLS yet; only loopback collectors are allowed unless remote export is explicitly enabled (TD-14).  
- New metrics are added to the catalogue and to the table in `docs/contributing/observability.md`, which a test keeps in step.  
- The `untyped-error` and `direct-print` source rules keep library code to typed errors and `tracing`.

## 9.45 AD-044 — Configuration in TOML, Validated in the Application Circle
**Context:**  
Principle X requires human-readable, versioned configuration, validated before any work, with deterministic overrides. Feature 04 defines the two layers: the site configuration in the site repository and the local instance settings of each machine. People edit both files by hand, so a mistake must be reported precisely, and the admin client will need the same rules on every platform.

**Decision:**  
Both files are TOML with a `schema` version. `adapter-config` parses them with the `toml` crate into a format-neutral document tree in which every key and value has a line and column. `application` validates that tree against schemas held as data and builds `domain` values through checked constructors; it reports every problem in a file in one run, bounded at 50. Local settings resolve with fixed precedence (option, variable, file, default). The site configuration has a fingerprint: SHA-256 over a canonical encoding of its values. Specification: `specs/004-site-configuration/` (research R1, R2, R6, R7).

**Rationale:**  
- TOML is readable, has comments, and has no implicit typing surprises; it is already the format of `Cargo.toml` and the project's own tool files.  
- Validating a neutral tree instead of deserializing into structs reports all problems, not only the first, and keeps the format out of the inner circles.  
- A value-based fingerprint lets instances of one site compare configurations whatever their formatting.

**Consequences:**  
- Only `adapter-config` depends on `toml`; `domain` gains `url`, `jiff` (with its bundled time zone database), and `sha2`.  
- A future format would need only a new adapter.  
- `docs/guide/configuration.md` is the reference, and a test keeps its tables in step with the schemas.  
- The fingerprint encoding is fixed by a golden test, so changing it is a deliberate, visible change.

## 9.46 AD-045 — Use gitoxide (`gix`) for Git
**Context:**  
`whisper init` creates the site repository, and later features read, verify, and synchronize repositories on servers and on every admin-client platform, including Android, iOS, and iPadOS. The result must not depend on the user's Git configuration.

**Decision:**  
`adapter-git` implements Git ports with `gix` (default features off, `sha1` on). Repositories are created and opened with isolated options, so the user's and the system's Git configuration are ignored and a new repository's `HEAD` is always `refs/heads/main`. Specification: `specs/004-site-configuration/research.md` R8.

**Rationale:**  
- `gix` is pure Rust, so it builds for every target without a C toolchain or FFI, and it is the Git library Cargo uses.  
- `git2` binds libgit2 in C, and running the `git` program needs Git installed and reads the user's configuration.

**Consequences:**  
- `gix` brings duplicate versions of a few small crates; each is a reviewed `skip` in `deny.toml` with a reason.  
- Only `adapter-git` depends on `gix`, and `testkit`, which writes the commits of tests with it; the `dependency-graph` guardrail keeps Git out of `domain` and `application`.  
- Later Git features (reading, signature verification, synchronization) grow the same crate.

## 9.47 AD-046 — Cedar Evaluates Policy; Owners Author TOML
**Context:**  
Every privileged action is authorized by policy versioned in the site repository (Principles V, IX, X). Site owners must be able to read and change roles without learning a policy language, yet some rules, such as "pages are never deleted", go beyond what roles can say. Decisions must be fast, deterministic, and explainable.

**Decision:**  
`adapter-policy` implements the `PolicyEngine` port with Cedar (`cedar-policy`, default features off). Owners write roles and identities in TOML, which is translated to Cedar `permit` policies, and may add `.cedar` files, including `forbid` policies; Cedar evaluates them all against a schema generated from the action catalogue, in strict mode. `application` validates the TOML, enforces the identity invariants before the engine is asked, and computes the policy fingerprint from a canonical form. Specification: `specs/005-policy-engine/research.md` R1, R6, R7.

**Rationale:**  
- Cedar is a policy language with a formally verified evaluator and validator, written in Rust, with `forbid`-overrides-`permit` semantics.  
- TOML roles cover what most sites need and read like WordPress's roles; Cedar is there when they do not.  
- Hand-written evaluation would need its own proof of correctness; OPA/Rego needs a Go or WebAssembly runtime.

**Consequences:**  
- `cedar-policy` needs `stacker`, which compiles assembly with each target's C toolchain, so `adapter-policy` is not yet in the guardrails `mobile-android` and `mobile-ios` (TD-15).  
- Cedar's extension functions are refused, and an owner's Cedar `permit` cannot allow an identity kind an action outside its set.  
- Only `adapter-policy` depends on Cedar; the `policy-engine` banned category keeps it out of `domain` and `application`.

## 9.48 AD-047 — Seal Each Instance's Secrets in One Authenticated File Under a Platform or Operator Key
**Context:**  
Each instance needs credentials, such as a Git remote token, a commit signing key, or a model provider's key, that must never reach Git, output, telemetry, or extensions (Principle IX.4). Production and staging hold different values under the same names. Desktops have a credential store in the user's session; servers and containers run unattended and get their secrets from the operator. Every store outside Git must be classified, owned by one adapter, and crash-safe (Principle IV).

**Decision:**  
`adapter-secrets` implements the `SecretsStore` and `KeySource` ports. Each instance keeps one file, `secrets/store` in its site directory beside the repository, sealed as a whole with XChaCha20-Poly1305 (`chacha20poly1305`) under a 256-bit protection key, with a random 24-byte nonce for every write. The header (magic, format version, key check, nonce) is the associated data; the key check is SHA-256 of a fixed label and the key. Changes are written to a temporary file, synced, and renamed over the store under an exclusive lock. The key comes from the platform's credential store (Keychain, Credential Manager, Secret Service), a key file, or the `WHISPER_SECRETS_KEY` variable, as the `[secrets]` instance settings choose. A platform re-key stages the new key as a pending entry before re-sealing and promotes it after. Values are read only through `read_secret` by a closed set of trusted readers. The store is authoritative and belongs to one server, not to the site (IV.8). Specification: `specs/006-secrets-store/research.md` R1–R8, R12.

**Rationale:**  
- One sealed body hides names and environments on disk, and one tag covers the whole file, so entries cannot be swapped, dropped, or replayed one at a time.  
- The key check tells a wrong key from an altered file, and makes the scheme key-committing, which a bare AEAD is not.  
- XChaCha20's 192-bit nonces are safe to draw at random, and ChaCha20 is constant-time in software, including on phones without AES instructions.  
- Platform stores protect the key with the user's session; a key file or variable is what servers and container platforms already supply.  
- Secrets belong to the instance: replicating one store to every instance would give staging servers production credentials.  
- Rejected: AES-256-GCM (96-bit random nonces are riskier, and it is constant-time only with hardware AES); encrypting each entry separately (names, count, and order unauthenticated); `age` (a format for people, with scrypt and X25519 not needed here); a data key wrapped by the protection key (re-keying must replace the data key anyway); JSON, TOML, or an embedded database inside the ciphertext (dead weight for four fields); the `keyring` crates' Secret Service stores (unmaintained `zbus` dependencies or the C `libdbus`); Linux kernel keyrings (lost on reboot); calling the platform APIs directly (needs `unsafe` FFI the maintained crates already hold).

**Consequences:**  
- Where the key is kept is decided anew in AD-191, which takes the place of what this decision says of credential stores.  
- Only `adapter-secrets` encrypts or makes keys. No adapter may depend on another, so the extension host can never reach it; only a binary composes it (FR-016).  
- Without the key the store cannot be recovered. The store and its key are backed up separately, and a copy opens anywhere with the same key.  
- A wrong key exits with the new status 77 (`EX_NOPERM`).

## 9.49 AD-048 — Read Git Through `gix` With Our Own Working-Copy Writer; Pulls Only Fast-Forward
**Context:**  
Servers and admin clients clone and update the site repository and read each environment's branch. Git is the system of record, so a damaged object or a rewritten history must not be served, and nothing in a repository or in the machine's Git configuration may run code or change behaviour (Principles I, IX, X). A private remote needs the instance's token, which must never be logged or stored outside the secrets store (AD-047).

**Decision:**  
`adapter-git` implements the `SiteRepositories` and `SiteRepository` ports with `gix` 0.91 (AD-045), opened in isolated mode. Clone and fetch use `gix`'s own transports: local paths through `git-upload-pack`, and HTTPS through `reqwest` with rustls, checked against the platform's trust store plus an optional extra authority. The token comes through the `RemoteCredentials` port, read from the secrets store only when the remote asks for credentials, as the password of `x-access-token`. SSH is refused. `pull` decides each environment branch in the application circle (current, created, fast-forward, missing, refused) and moves every branch that moves in one reference transaction. The working copy is written by our own code from Git objects, with no checkout filters, attributes, or hooks; links are written as files holding their targets. An update records its target first and removes the record last, so it can be finished after a crash. Integrity is checked by walking every object reachable from each environment branch, hashing and decoding each. Specification: `specs/007-git-repository-access/research.md` R1–R13.

**Rationale:**  
- `gix` stays pure Rust on every platform, and isolated mode ignores the user's and the system's configuration, so `url.insteadOf`, credential helpers, and hooks cannot redirect or run anything.  
- `gix`'s checkout applies attributes and filters; writing the few file kinds a site needs ourselves keeps committed bytes exactly as committed and keeps repository-configured programs out.  
- Fast-forward-only pulls turn a force-push or a compromised remote into a refusal the operator sees, instead of silently replacing history that was already served.  
- Walking each environment's history ourselves checks exactly the objects that can be served, hashing and decoding each, and names the environment of every missing one.  
- Rejected: running the `git` program for every operation (reads configuration, runs hooks, needs Git installed); `git2` (C, AD-045); fetching every branch at clone (environments are known only once `site.toml` is read).

**Consequences:**  
- Cloning from a local path needs the `git` program; HTTPS needs nothing installed.  
- rustls with `aws-lc-rs` joins the tree; `webpki-root-certs` adds a CDLA-Permissive-2.0 licence exception in `deny.toml`.  
- SSH remotes (TD-17) and Bitbucket's token user name (TD-18) wait for later features.  
- `whisper pull` and `whisper integrity` are added; `whisper integrity` exits with the new status 66 when there is no repository.

## 9.50 AD-049 — Verify SSH-Signed Commits by the Parent Commit's Policy, From a Pinned Trusted Commit
**Context:**  
Anyone who can push to the Git remote could otherwise change what a server serves (AD-030, R-20). The policy that says who may change what is itself in the repository, so a commit must not be able to grant itself access, and a new instance needs a starting point that the remote cannot choose (Principles I, X).

**Decision:**  
The operator pins a `trusted_commit` in the instance settings; it and its history are trusted. Every later commit must carry an SSH signature, which `adapter-signing` checks with the `ssh-key` crate behind the `SignatureVerifier` port, giving only the key. `application` judges each commit by the policy at its **first parent**: the key must belong to an enabled admin, and Cedar must permit `repository.change` on every path changed. Signer rules are a new `signers` kind of policy file, translated to Cedar like roles. A commit whose own policy is invalid is refused. A branch advances only along its own first-parent line, to the newest commit whose new history is all accepted, and these stops are recorded in `.git/whisper/verified` before any branch moves. Specification: `specs/008-commit-signer-verification/`.

**Rationale:**  
- Judging by the parent means a change to the policy takes effect only after someone already allowed has made it.  
- By itself that rule would let a removed admin fork from before their removal and merge the branch into that fork; requiring the branch's own first-parent line closes this while ordinary merges still work.  
- A branch, not the whole pull, stops at a refused commit, so one bad push does not hold up other environments.  
- SSH keys are what authors already use for Git, need no key server or web of trust, and are verified in pure Rust on every platform.  
- Rejected: trusting the first commit seen (the remote would choose it); trusting a hosting service's "verified" mark (it does not know the policy); OpenPGP (a large dependency and key-management burden, TD-20); a list of signers outside the repository (not versioned with the site).

**Consequences:**  
- An instance without `trusted_commit` cannot pull (exit 78).  
- RSA keys are refused (TD-19), and merges made by a hosting service's button are refused because the service signs them, not an admin (TD-21).  
- A branch the instance has never had is judged from the verified commit it starts from, so a person an older policy allowed and who can still push could create it.  
- Naming a later `trusted_commit` accepts everything before it, which is how an operator recovers when no allowed admin remains.  
- The server runtime (feature 18) calls `verify_environments` before serving.

## 9.51 AD-050 — Content Is Markdown With TOML or Strict YAML Front Matter, Checked by One Schema
**Context:**  
Posts and pages are the site's core content (Principle X). Authors coming from static site generators write front matter in TOML or YAML, and YAML's full language has features that make one text mean different things (implicit types, anchors and aliases, tags, merge keys). Every invalid file must be rejected with a precise error before anything uses it (Principles I, X).

**Decision:**  
A content item is a Markdown file under `content/posts/` or `content/pages/`, whose first line chooses TOML (`+++`) or YAML (`---`) front matter. `adapter-config` reads both into the same format-neutral document tree behind the `FrontMatter` port: TOML with the configuration parser, YAML with `saphyr-parser` events and an explicit stack, typing plain values as TOML would and refusing anchors, aliases, tags, merge keys, duplicate keys, further documents, and nesting past 16 levels. `application` checks the tree against one schema per kind, then `domain`'s `ContentSet` checks the rules of the whole site: unique slugs and paths, authors who are admins in the policy, and a page hierarchy. Items are written back in double-quoted text that both formats read the same way. Specification: `specs/009-posts-and-pages/`.

**Rationale:**  
- One tree and one schema mean a field is valid or not whatever the format, and every problem has one code and one fix.  
- Restricting YAML to what TOML can say removes the cases where YAML guesses (`no` as false) or expands (alias bombs), so reading is bounded and predictable.  
- An explicit stack and limits checked before parsing keep hostile files from exhausting the stack or memory.  
- Rejected: TOML only (most imported content uses YAML); full YAML through a general deserializer (implicit typing and expansion); a second YAML data model for writing (`saphyr`), where a few lines of quoting do.

**Consequences:**  
- `saphyr-parser` brings `arraydeque`, which is unmaintained (TD-22).  
- `whisper validate` checks content after the configuration and the policy, and reports policy and content problems in one run.  
- Later features (taxonomies, media) extend the schemas; a change of the content model is made by a migration. The statuses `scheduled` and `private` arrived with AD-052.

## 9.52 AD-051 — The Content Index Is Rebuilt Atomically From the Checked-Out Commit
**Context:**  
Posts and pages must be read from a derived store, not from files, so that requests stay fast (Principle IV, AD-012). The index must be rebuildable from Git at any time, must never show a half-built state, and must describe exactly the content that was verified and checked (Principles I, IV, X). The engine has to be pure Rust, embedded, and build for every desktop and mobile target.

**Decision:**  
`adapter-index` keeps the content index in the folder `index/` of the site directory, behind the `IndexStore` port of `application`. Its engine is the subject of AD-118; until 2026-12-24 it was `redb`. `rebuild_index` refuses unless the repository's checked-out commit is verified, with no unfinished update and no uncommitted change under `content/`, `policy/`, `extensions/` (since 2026-12-27, as components of plugins are part of what the index holds), or in `site.toml`; it then checks the content of that commit, read from Git objects, and writes every item, with its body and its places in every list, in one commit that takes away all that was there before. The commit also holds a build record naming the commit, the schema version, the number of posts and pages, and the time zone. An index of another schema version is reported as stale, and an unreadable one as damaged; both are replaced whole by the next rebuild. Specification: `specs/010-content-index/`.

**Rationale:**  
- One commit makes a rebuild atomic: until it is done, readers see the previous index, and an interrupted process leaves it untouched (SC-004).  
- Reading the commit's objects, not the working copy, means the index describes exactly what was verified, and refusing uncommitted changes means nothing an author is still editing is half-indexed.  
- Rebuilding instead of migrating keeps a derived store simple: a new schema version is one rebuild away.  
- Defining equivalence by the answers of every query lets the merge gate test the contract, not the file layout.  
- Rejected: building a second index and renaming it over the first (that fails on Windows while a file is open); deleting first and building then (no index during a rebuild). Rejected engines are in AD-118.  

**Consequences:**  
- One process writes the index at a time; a second rebuild gets exit status 75. Any number of readers, in any process, keep the state they opened.  
- A rebuild reads and writes every item, so its time grows with the site; 10,000 posts of 10 KB are rebuilt well within 60 seconds (SC-001).  
- A running server updates its index without a rebuild (AD-160). Search has a feature of its own.

## 9.53 AD-052 — Visibility Is Stored as a Visible-From Moment and Compared With a Moment the Caller Supplies
**Context:**  
Posts and pages are `draft`, `published`, `scheduled`, or `private`, and a published or scheduled item appears at its date. Every later listing, archive, feed, sitemap, and search result must agree on what visitors see, and delivery must stay deterministic for a given commit and clock value (Principles I, XI). A page is visible only when every page above it is.

**Decision:**  
`domain` defines `VisibleFrom` (`Always`, `From(instant)`, `Never`): a draft or private item is `Never`; a published or scheduled item is `From` its date; a published page without a date is `Always`; and a page's value is the later of its own and its parent's. `rebuild_index` stores each item's `visible_from` in the index (schema version 2), with tables of sticky and other posts by descending instant and a schedule of instants, so that `visible_posts(moment, …)` and `next_change(after)` are range scans. Whether an item is visible is `visible_from.at(moment)`, where `moment` is always an argument: only the binary reads the clock. `application::visibility::Visitors` answers every visitor query for one index snapshot at one moment, puts sticky posts first in the latest-posts listing only, and answers a hidden item exactly as a missing one. `whisper content list --at MOMENT` shows the result for administration. Specification: `specs/011-publishing-states/`.

**Rationale:**  
- Storing the moment an item becomes visible, rather than whether it is visible, keeps the index a function of the commit alone: time passing needs no rebuild, and the same commit and moment always give the same answers.  
- A moment passed in, never read inside, makes every rule testable at the exact instant and the nanosecond before it, and lets a server cache answers until `next_change`.  
- Folding the parents into each page's value at rebuild makes lookups one comparison, with no walk up the hierarchy per request.  
- Rejected: storing a visible flag recomputed on a timer (answers would depend on when the timer last ran); filtering by status and date at each query (every engine would repeat the rules, and listings would scan hidden posts); one sticky-first query in the port (a presentation rule in every engine).

**Consequences:**  
- An index of schema version 1 is reported stale and rebuilt.  
- An update of the index computes the `visible_from` of all pages again, and writes those that differ (AD-160).  
- Feeds, sitemaps, archives, and search build on `Visitors` and inherit the rule.

## 9.54 AD-053 — Terms Are Identified by Path and Expanded to Their Ancestors in the Index
**Context:**  
Posts are filed under hierarchical categories and flat tags, and sites declare taxonomies of their own (Principle IV, X). A category's archive must list the posts of the categories below it, each once, and archives and filters must be as quick as one lookup on a site of 10,000 posts and 500 terms (specs/012-taxonomies SC-002). WordPress identifies a term by a number and a slug unique in its taxonomy, which a Git repository cannot keep stable across branches.

**Decision:**  
A term is identified by its taxonomy and its path, its slugs from the top, such as `guides/rust`; front matter names it by its path or, when unambiguous, by its last slug. Terms are defined in one TOML file a taxonomy under `content/taxonomies/`, and `domain::content::TermSet` checks every definition and reference and resolves each reference to a path. `rebuild_index` stores every term with how many posts and pages hold it, and each item's terms expanded to their ancestors, as entries of a list for each term, in order of descending instant for posts or of path for pages. An archive reads one term's list from the moment on, and a filter by several terms takes the items that are in all of their sets and puts them in order (AD-118). Visible counts are found at the moment, as every other visitor answer is (AD-052). Specification: `specs/012-taxonomies/`.

**Rationale:**  
- A path is readable, stable across branches and merges, and needs no counter; two terms with one slug under different parents stay distinct.  
- Expanding to ancestors once, at rebuild, keeps archives a read of one list with no walk of the hierarchy per request, at the cost of a few entries more per item.  
- The engine meets the sets of several terms beginning with the smallest, so the rarest term bounds the work.  
- Rejected: numeric term identifiers (not stable in Git, unreadable in front matter); slugs unique in a taxonomy, as WordPress has (forbids `news/rust` beside `guides/rust`); walking the hierarchy at query time (cost grows with depth on every request); an index entry for every pair of terms (grows with the square of an item's terms).

**Consequences:**  
- An index of schema version 2 is reported stale and rebuilt.  
- Moving or removing a term changes the identity of the terms below it, so every reference to them must change in the same commit; `whisper validate` reports each one left behind.  
- An update of the index writes the expanded entries of the items under a moved or removed term again (AD-160).  
- Routing, themes, feeds, menus, and widgets build archives on `Visitors::archive` and `Visitors::filtered`.

## 9.55 AD-054 — Content Kinds Are Named by Slug, and Custom Items Share the Post and Page Shapes
**Context:**  
Sites declare kinds of content of their own, as WordPress's custom post types, with typed fields as its custom meta fields (Principle IV, X). Ingestion, indexing, validation, visibility, and taxonomies must treat a declared type exactly as posts and pages, and a site must not be able to break a rule that posts and pages keep (specs/013-custom-content-types FR-001–FR-006).

**Decision:**  
`domain::content::ContentKind` is `Post`, `Page`, or `Custom(TypeSlug)`, a type's slug of 1–64 ASCII lowercase letters, digits, and `-`, which is also its folder under `content/`. `site.toml` declares each type under `[types.<slug>]` with a name and whether it is hierarchical; a dated type's items are `Post`s and a hierarchical type's are `Page`s, so they have the same fields, statuses, visibility, sticky flags or parents, and checks, and only the kind in their identity differs. `ContentTypes` holds posts, pages, then the declared types by slug, each with its `FieldDeclaration`s, declared under `[fields.<kind>.<name>]` for posts and pages too. An item's values are the `fields` table of its front matter, parsed once by type into `FieldValue`s, checked against their declarations, and stored with the item; references are checked against the whole content set. The content index, its keys, and every `ContentIndex` query take a kind, and the build records the types, so an index built with other declarations is refused as `other_configuration`. Specification: `specs/013-custom-content-types/`.

**Rationale:**  
- Two shapes keep one code path for every kind: a new type adds data, not code, and can do nothing a post or page cannot.  
- A slug is readable in paths, references, and listings, stable across branches, and needs no counter.  
- Grouping values under `fields` keeps them apart from built-in fields and taxonomies, so adding a built-in field later can never collide with a site's field.  
- Rejected: one generic item with arbitrary fields (every check written twice and no shared visibility rules); custom values at the top level of front matter (collisions with built-in fields and taxonomies); numeric type identifiers (unstable across branches).

**Consequences:**  
- `Post` and `Page` now name shapes as well as kinds (TD-26).  
- An index of schema version 3 is reported stale and rebuilt.  
- Who may edit each type waits for the admin client and the policy's per-type actions (TD-27).  
- Templates, routing, feeds, and the admin editor read the types and their fields from `whisper type list` or `ContentTypes`, whose JSON is described by `docs/schemas/content-types.schema.json`.

## 9.56 AD-055 — Queryable Fields Are Indexed by Value in the Kind's Order
**Context:**  
Sites list the items of a type whose fields meet conditions, such as recipes of one cuisine, sorted by a field, such as servings; the first 20 visible items of any type, under up to 3 conditions or sorted by any queryable field, must be answered as quickly as one lookup on a site of 10,000 items (specs/013-custom-content-types SC-002), and custom fields may add at most a quarter to a rebuild (SC-003).

**Decision:**  
A field declared `queryable = true`, at most 8 a kind and never `long_text`, `address`, or `media`, is indexed. For each visible item, the index holds a tag per value of each of its queryable fields, defaults included, and a list's tag per element, ordered by kind, field, and an order-preserving encoding of the value (`application::index::sort_bytes`); an item without a value has a tag after every value. Each kind has a list of its order, in which each item has a rank. A sort reads the tags upwards or downwards and puts the items of one tag in the order of their ranks, so that ties keep the kind's order both ways. Until 2026-12-25, each field also had a list of its items upwards and one downwards, which cost most of what custom fields add to a rebuild. A `FieldQuery` holds up to 8 conditions (equal to a value, a list containing a value, or an inclusive range) and an optional sort; `Visitors::query` checks it against the type's fields and refuses with a `QueryError` naming the field. A sort alone, or one equality alone, reads the tags it needs and stops at the page's last item; several conditions find all their matches first and put them in order. Specification: `specs/013-custom-content-types/`.

**Rationale:**  
- An order-preserving encoding makes a sort or an equality the reading of a run of tags, whatever the type.  
- Storing defaults and list elements as tags makes a query see each item as visitors do, with no rule special to the index.  
- The reference and the fake decide with `FieldQuery::matches`, and the conformance suite and the equivalence gate check that every index answers as they do.  
- Rejected: a secondary index per pair of fields (grows with the square of the fields); scanning every item of a kind per query (bounded by the kind's size, not the page's); a separate query language (the conditions needed are few and typed).

**Consequences:**  
- Rebuilds write one tag per queryable value; the rebuild reference test holds them within SC-003.  
- Several conditions read every match, however small the page (TD-57); at most 8 queryable fields a kind keep the lists bounded.  
- An update of the index writes an item's entries again when its values or visibility change, as for its archive entries (AD-160).  
- Search (feature 30) and themes build on `Visitors::query`.

## 9.57 AD-056 — Fixed Addresses Are Stored by Folded Key; Archives and Numbered Pages Are Recognized by Shape
**Context:**  
Sites move from WordPress and must keep their addresses: posts under a structure such as `/{year}/{month}/{day}/{slug}/` or `/{category}/{slug}/`, pages at their parents' slugs, term, date, and author archives, listings, and numbered pages of each. Resolving any of them must take under 10 ms on a site of 10,000 items with 500 terms (specs/014-permalinks-url-resolution SC-001), with no repository scan per request, and must answer a hidden item exactly as a missing one (FR-008). Computing the addresses may add at most 10 % to a rebuild (SC-004).

**Decision:**  
`domain::address` computes every address from `site.toml` (`Permalinks`, and each type's and taxonomy's `base` and `permalink`) and an item's slug, date, author, first category, and parents, through one view, `Addresses`, used by the content check, the rebuild, and the reference model alike. Addresses are written percent-encoded in Unicode composed form, and compared by an `AddressKey`, each segment folded to lowercase composed form. At rebuild, the index stores the key of every item's, term archive's, and listing's address with its `Target`, and the build records the permalinks. A request is parsed into a `RequestPath` (at most 2,048 bytes, refused before decoding, with no encoded `/`, control character, empty, or dot segment); a trailing `<page_base>/<n>/` is split off; the rest is looked up by key, or else read as the shape of a date or author archive. `Visitors::resolve` then finds the target at the moment: an item while visible and only on page 1, a term archive while the term is defined or holds a visible item, and a listing, a date or author archive, or a numbered page while it holds a visible item at its offset; date and author archives read the queries `between` and `by_author`. A request written otherwise than its target's canonical address is a `Redirect` there. Specification: `specs/014-permalinks-url-resolution/`.

**Rationale:**  
- One lookup and the start of at most one list per request keep resolution as quick as a lookup, whatever the site's size.  
- Storing only fixed addresses keeps them to one per item, term, and kind; archives of dates and authors are unbounded in shape and recognized instead.  
- Folding keys makes `/About/` and `/about/` one address, as visitors expect, while the canonical form stays the one written.  
- Deciding visibility after the lookup, at a supplied moment, answers hidden and missing alike and needs no rebuild when time passes (AD-052).  
- Rejected: matching every request against every structure at request time (grows with the settings and is ambiguous); storing every archive page (unbounded); routes declared by themes for content (feature 31 builds themes on resolution instead).

**Consequences:**  
- The index schema becomes 5; an index built with other permalinks is refused as built with another configuration until rebuilt.  
- The reference model in `testkit::resolution` and the index conformance suite check every resolution and these queries on the fake and on the index; the equivalence gate's snapshot covers addresses and authors.  
- An update of the index writes the addresses of an item, and of the pages below it, again when its slug, date, category, or parent changes (AD-160).  
- An empty kind's listing is not found. The home address was not either until feature 32: now it always is something (AD-130).

## 9.58 AD-057 — Address Collisions and Reserved Shapes Are Content Problems
**Context:**  
Addresses compared without capitals or how accents are stored can meet: two items of different kinds, an item and a term archive or a type's listing, or an item whose address takes the shape of a date archive, a numbered page, or a base an archive uses. A structure with `{category}` gives no address to a post without a category when the site has no default category. Answering any of these at request time would make what an address names depend on the order of the files.

**Decision:**  
The content check computes every item's address with the same `Addresses` view the rebuild uses and reports, at each item, `address-collision` (at both items, or at the item for a term archive or listing), `reserved-address` (a date or numbered-page shape, or an address under the author base or a taxonomy's base), and `no-address`, each with the slug's position and its fix. Settings that could only collide, equal bases and `{category}` outside posts, are configuration problems (`same-base`, `bad-structure`). `whisper validate` reports them, and `whisper rebuild-index` refuses a site that has any, as for every content problem.

**Rationale:**  
- Every address names one thing, so resolution needs no tie-break and the reference model and the index agree.  
- Authors see a collision, with its fix, before it is published, as for every other content problem.  
- Rejected: first file wins (depends on order); renaming one item silently (changes an address without the author knowing).

**Consequences:**  
- Renaming a base or changing the structure can make a valid site invalid; `whisper validate` says which items to change.  
- An update of the index applies the same rules to all items before it writes anything (AD-160).

## 9.59 AD-058 — Automatic Redirects Are Derived from Git History at Each Rebuild
**Context:**  
An address changes with an item's slug, date, category, or parent, with a file's name, and with the site's permalink settings, and a visitor of the old one must reach the item in one step (specs/015-redirects FR-001, SC-001). The index is derived: deleted and rebuilt, it must hold the same redirects (FR-005), and ingestion writes nothing into the repository. A rebuild of 10,000 items with 1,000 commits must stay under 60 seconds (SC-003).

**Decision:**  
Each rebuild walks the first-parent line of the checked-out commit, oldest first, through three reads of the `SiteRepository` port: `line` (the commits, with their times), `changed_files` (the files one commit changed from its first parent, with their blobs), and `read_blob`. Where a commit changes a file, or a setting that shapes addresses, only the items that may leave their address are read, as the earlier commit has them, with that commit's settings and terms and the same `Addresses` view the rebuild uses; an address counts if visitors could see it just before the next commit's time. An item keeps its identity by its path, or across a rename when its body is not empty, byte for byte the same, and unique among the files the commit removed and added. Each address that no longer names its target is stored in the index under its key as a `StoredRedirect`, with every `Holder` that had it, the last to leave first, and the commit since which it does not; page bases that were in use are kept in the build record. The home address is left out, and so are archives of dates and authors, which have no stored address. `permalinks.automatic_redirects = false` reads no history; a clone without its whole history is refused with that way out. Specification: `specs/015-redirects/`.

**Rationale:**  
- Git already holds every address a site ever had: the same commit always gives the same redirects, on every instance, and the rebuild equivalence gate covers them.  
- Reading only what may have changed makes the cost follow the changes, not commits times items.  
- A byte-equal body is a rule an author can predict, and never sends a visitor to a similar but different item.  
- Rejected: writing redirects into `site.toml` or a file at ingestion (commits made by the system, signed by whom, and conflicts between branches); comparing only the previous index with the new one (lost when the index is deleted, and different on each instance); rename detection by similarity (guesses, and changes with its threshold).

**Consequences:**  
- The index schema becomes 7; an index built with other redirect settings is refused as built with another configuration until rebuilt.  
- A file renamed and edited in one commit leaves no redirect; its author declares one or uses two commits. Feature 97 changes this: redirects then follow the ID of the item (AD-182).  
- History rewritten before the trusted commit changes the redirects with it.  
- The reference model in `testkit::resolution` derives former addresses from whole commits, and a property test compares it with the rebuild on generated histories.  
- The index keeps the former addresses as they were found, so an update adds those of the new commits and does not walk the whole line (AD-160).

## 9.60 AD-059 — Content Wins over Declared Redirects, Which Win over Automatic Ones
**Context:**  
One address may be that of visible content, be declared as a redirect, lie below one that redirects everything, and have named another item in an earlier commit. What it answers must not depend on the order of files or reads, must reveal nothing of hidden content, and must take under 10 ms with 10,000 redirects of each kind (specs/015-redirects FR-007, FR-009, SC-002).

**Decision:**  
`Visitors::resolve` answers with the first of: what visitors see at the address; the redirect declared from exactly it, or else the nearest one above it that covers everything below; the last to leave the address of those that had it and that visitors see, also for a numbered page of an archive's old address or with an earlier page base; and not found. A declared redirect to an address of the site is followed by the same rules, at most 10 times, and the visitor is sent to the last address, for good only if every declared redirect on the way is. Each step is a point read by key, at most one for each of 32 segments. The settings' check refuses loops, longer chains, duplicates, and bad addresses, and the content check a redirect from an address that content, hidden or not, or an archive or listing has (`redirect-hides-content`). An automatic redirect that a declared one always answers first is not stored.

**Rationale:**  
- Publishing at an address always works: no old redirect can hide new content.  
- What an owner writes wins over what the system derives, so every automatic redirect can be overruled.  
- Deciding each step at the moment, as for all visitor queries (AD-052), answers an old address of a hidden item as not found, like any other.  
- One step for the visitor avoids chains, which search engines and browsers limit.  
- Rejected: redirects before content, as a web server's rules are (a forgotten rule hides a new page); patterns and regular expressions (cannot be checked for loops and conflicts, nor found by key).

**Consequences:**  
- A redirect of everything below an address may stand above real content, which is still seen.  
- A destination that names nothing the site knows is still answered as declared, since a file, a theme's, or a plugin's route may be there; `whisper redirect list` marks it.  
- The server (feature 18) chooses the HTTP status and what becomes of the query.

## 9.61 AD-060 — Content Is Sanitized Last, Whatever Its Format
**Context:**  
A body is written by people of different trust, by agents, and later by other source formats, and its HTML is shown on the site's own origin. It must not run script, load over an insecure connection, reach out of its place in the page, or take time out of step with its size (specs/016-content-rendering FR-002 to FR-004, FR-015, SC-002, SC-005).

**Decision:**  
`adapter-markup` implements the `ContentMarkup` port in three steps. Convert: `comrak` reads Markdown, and each piece of HTML in it is read by itself and written as whole tags. Finish: one pass checks the limits, resolves addresses, and gives headings their anchors. Sanitize: `ammonia`, with the site's `PermittedHtml`, builds the tree a browser would and writes only what is permitted; this repeats until the result no longer changes, and nothing changes it afterwards. At most 100 elements may be open at once, at most 100 attributes be on a tag, and formatting to open again and `&` in text are bounded by what a browser's algorithm would do with them. `inspect` judges a body by the same rules with positions, for `whisper validate` and the rebuild.

**Rationale:**  
- A sanitizer at the end covers every format and every mistake of the steps before it.  
- Only a real HTML tree shows that balanced text such as `<li><li></li></li>` closes a theme's element.  
- The sanitizer's parser takes time out of step with size on four kinds of input; limits refuse them, where cutting would lose content.  
- Rejected: a sanitizer of our own; turning HTML in Markdown off; a time limit, which would make one body valid on one server and not on another.

**Consequences:**  
- Another format replaces the first step only.  
- `comrak` and `ammonia` each have one principal maintainer (TD-30), and the limits stand in for fixes of theirs (TD-31).  
- Property tests hold `inspect` and the sanitizer together: a body without a problem loses nothing.

## 9.62 AD-061 — Links between Items Are Written as Files and Resolved When Rendered
**Context:**  
An item's address changes with its slug, date, and the permalink settings. A link written as an address breaks or redirects, cannot be followed in an editor or on GitHub, and cannot be checked without computing every address (specs/016-content-rendering FR-005 to FR-010).

**Decision:**  
A link to an item is the relative path of its file. `LinkTarget::of`, a pure rule of `domain`, classifies what is written; the content check reports a file that does not exist or differs in capitals; and `Visitors::render` asks for the item's address at the moment, one point read for each. An item visitors do not see, or without an address, leaves the link's text alone. A path to `media/` becomes an address below `/media/`, which no item may take. An address on the site is kept as written, with the base path added.

**Rationale:**  
- The same link works in an editor, on GitHub, and on the site, whatever its settings.  
- Deciding at the moment, as for all visitor queries (AD-052), reveals nothing of hidden content.  
- Rejected: rewriting links when an item moves (commits by the system); storing resolved links in the index (stale when a linked item appears).

**Consequences:**  
- Moving a file breaks links to it, and `whisper validate` names each one.  
- A rendered item depends on the moment; keeping and reusing it is part of feature 18.  
- Whether a file in `media/` exists is checked since AD-151.

## 9.63 AD-062 — Sites May Permit More HTML above a Fixed Floor
**Context:**  
Some sites embed videos, forms, or styled elements, and one list cannot suit all. But a site's settings must not be able to make its content unsafe by mistake (specs/016-content-rendering FR-003, FR-003a).

**Decision:**  
`[html]` in `site.toml` adds elements and attributes to the built-in list. The names are types of `domain`, `ElementName` and `AttributeName`, that cannot hold what runs script, changes the page as a whole, or smuggles markup past a parser: `script`, `style`, `object`, `svg`, `template`, `on…`, `srcdoc`, and the others `docs/guide/configuration.md` lists. The address rules apply to every attribute that holds one, `style` keeps only properties of text, colour, and size, and the content of `iframe` and `textarea` is dropped.

**Rationale:**  
- Making the floor a type means no setting, test, or adapter can get below it.  
- Additions are part of the fingerprint, so a changed list is a changed configuration.  
- Rejected: a fixed list (sites would turn to plugins for an embed); a switch that turns sanitizing off.

**Consequences:**  
- An `<iframe>` a site permits shows another site's page; its owner answers for that.  
- Taking an addition away makes the content that used it a problem at the next check.

## 9.64 AD-063 — Performance Is Gated on Instructions, Compared with the Commit a Change Starts From
**Context:**  
Performance is second only to safety, and a merge gate must fail on an unexplained regression (Principles VII and VIII). Times on shared CI runners differ by tens of percent from run to run, so a gate on time either fails at random or misses what matters (specs/017-performance-benchmarks).

**Decision:**  
The cost of a benchmark is the number of instructions it takes, counted by Valgrind's Cachegrind in a release build: the count of the process with the benchmark's rounds, less the count without. `cargo xtask check` measures the working tree and its merge base with `main` in one run, and fails when a benchmark takes over 5 % more, or is gone, unless an entry the change adds to `benchmark-explanations.toml` allows it with a reason.

**Rationale:**  
- The count differs by well under 1 % between runs, whatever else the machine does, so a 5 % limit does not fail at random.  
- Measuring both commits on the same machine with the same tools needs no stored numbers, which would go stale with each runner image or compiler.  
- An explanation lives in the pull request, where its reviewer judges it, and cannot excuse a later change.  
- Rejected: gating on time (noise); numbers in the repository (they conflict, and belong to one machine); an external service (a dependency for a merge gate); Criterion and similar libraries (none needed for a count, and their statistics are for times).

**Consequences:**  
- The gate runs on Linux only; on macOS and Windows `cargo xtask benchmarks` shows times.  
- Each run builds two commits in release.  
- Slow growth over many changes, each within 5 %, passes; the reference and performance tests hold the absolute bounds.  
- What instructions do not show is accepted (TD-32).

## 9.65 AD-064 — The Server Answers from One Verified Commit
**Context:**  
A server must serve only verified commits, always start in the same order, and never change its configuration while it runs (Principles XI and XIII). The working copy can change at any time, by a pull or by hand (specs/018-server-runtime).

**Decision:**  
`application::serving::start` prepares everything before the server listens: the repository, its commits' signers, its integrity, then the configuration, policy, and index of the environment's commit, all read from Git objects. `ServedSite` holds that commit's index, media, and settings, which do not change until the server stops. Media are read from the commit too: the first request for a file writes it to a cache named by its blob, and all are sent from there. Startup reports a fingerprint of the whole state.

**Rationale:**  
- Every answer agrees with every other, whatever is pulled or edited meanwhile.  
- The index is reused when it is of the commit, so a start is quick, and rebuilt by itself when it is not.  
- A fingerprint over what was indexed, and not only over the inputs, shows when two platforms index differently.  
- Rejected: serving media from the working copy (it changes); reading them from Git for each request (a file cannot be read in pieces, so each visitor would cost its size in memory); following new commits now (feature 39).

**Consequences:**  
- A new commit was served after a restart. Since features 39 and 40 none needs that: the state, or the whole instance, is exchanged, and each request keeps the one that it began with (AD-160, AD-161, AD-167).  
- The index has schema version 8, which holds the digest of its content.  
- A media file is read whole once (TD-33), and integrity checks grow with the history (TD-34).  
- `clone_from` clones beside the destination and renames, so a start that is interrupted leaves nothing half-made.

## 9.66 AD-065 — HTTP on `hyper`, Without a Framework
**Context:**  
The server needs routing of its own, since every address is resolved by the index, and limits on what a visitor may take.

**Decision:**  
`adapter-http` uses `hyper` and `tokio`. (It began with HTTP/1.1 and without encryption, which was left to a proxy; AD-070 and AD-071 replace that.) Requests are answered on up to 64 blocking threads, as the index and the files are read without `async`; only the adapter knows of `async`. How many pages are made at the same moment is AD-144. `/_whisper/` holds the server's own addresses. Limits hold for each connection and for all together.

**Rationale:**  
- A framework's router would have one route.  
- `hyper` gives the limits on time and size that slow and hostile visitors call for, and leaves the rest to us.  
- Rejected: `axum` (its router and extractors unused); an `async` core (`domain` and `application` stay free of a runtime, Principle XV).

**Consequences:**  
- What a framework brings, such as limits for HTTP/2, is configured or written here.  
- Limits for each visitor's address are the ingress controller's (AD-069).

## 9.67 AD-066 — Content Is Kept in Memory for an Interval
**Context:**  
An item's HTML is the same for every visitor until the commit changes or an item it depends on appears. Making it for each request would waste most of the latency budget. Since 2026-12-24 the index holds it (AD-123), and what is kept in memory saves reading it, and making it before its moment.

**Decision:**  
An item's HTML comes with its *validity*: the interval between the latest change of visibility, of the item or of one it links to, at or before the moment, and the earliest after it. The port `RenderedItems` keeps results with their validity; `adapter-cache` implements it in memory, at most 4 MiB, dropping what was not used for longest. Those who ask for the same item at once wait for the one that reads or makes it.

**Rationale:**  
- A scheduled post appears in the links of others at its very moment, with no timer and no clearing.  
- The interval is compared with the request's moment and not with a clock, so a test or a preview at another moment is right as well.  
- Rejected: writing to the index when an item appears (it is only read while serving; what AD-123 stores needs no such write); a caching library (they expire by their own clock).

**Consequences:**  
- The content of a restarted server is read again as it is asked for.  
- The limit was 32 MiB until themes began to ask for rendered content (feature 25). An idle server then took more than its 50 MB (P-03), so the limit is 4 MiB, and an item whose HTML is over 512 KiB is read for each request, or rendered before its moment.  
- Mutable state stays in an adapter: the core has none (Principle XV).

## 9.68 AD-067 — The Build Refuses a Way from a Request to a Model
**Context:**  
No request may reach the model gateway (Principle VI), which review alone cannot hold as the code grows.

**Decision:**  
`crates/xtask/request-path.toml` names the crates a request runs through and the modules that answer it. The `dependency-graph` guardrail fails when one of those crates reaches a crate that speaks to models, or `adapter-models`; `source-rules` fails when `application::serving`, or a module it uses, uses `application::models`.

**Rationale:**  
- The rule holds before the code of the model gateway exists, so it is written against the names the constitution gives.  
- It costs nothing at run time, and its fixtures show that each breach fails.

**Consequences:**  
- A new crate or module on the request path is added to the file with the change that adds it.  
- The gateway (feature 68) must keep to the reserved names, `adapter-models` and `application::models`.

## 9.69 AD-068 — Only the Ingress Controller Makes a Request That Can Be Answered
**Context:**  
Every external request must be checked before any handler runs (Principle IX). A check that each route has to call is forgotten by one of them sooner or later.

**Decision:**  
The ingress controller is the module `ingress` of `adapter-http`. The code that answers takes an `Admitted`, whose fields are private to that module, so there is one way from a connection to an answer. The order of the checks is fixed, with the cheapest and the visitor's allowance first, and the first that fails decides the answer. Bodies are never read.

**Rationale:**  
- A route around the checks does not compile, for routes not written yet as well.  
- The rules themselves (allowance, whose request it is, which website may read what) are pure functions in `domain`, tested without a connection.  
- Rejected: a crate of its own (adapters may not depend on one another, and a port between the two would have one implementation); layers of `tower` (a dependency, and an order that is only a convention).

**Consequences:**  
- Features that read bodies (endpoints of plugins do, forms will) extend `Admitted`, and with it the checks.  
- A refusal that `hyper` makes while it reads the head is answered before the visitor is known, and uses no allowance; the limit on connections bounds it.

## 9.70 AD-069 — Visitors Are Limited by Address, in Memory, and Named Only by Trusted Proxies
**Context:**  
One visitor could take all connections or answers. Visitors have no account, and most servers stand behind a proxy, where all connections come from one address.

**Decision:**  
A visitor is an IPv4 address or a 64-bit network of IPv6. Of each, only the moment is kept when the allowance will be full again; that gives a burst and a steady rate. At most 200,000 are remembered, about 10 MB, and those nearest to a full allowance go first. `X-Forwarded-For` is believed only from `server.trusted_proxies`, by default the same machine, and is read from the right up to the first address that is not a trusted proxy. When a trusted proxy names nobody, nobody is limited, and one warning says so.

**Rationale:**  
- The default is right for a server alone and for one behind a proxy on the same machine, with no setting.  
- A visitor cannot pretend to be another: what they write stands left of what the proxy adds.  
- Limiting all visitors together, when the proxy is set up wrongly, would close the site to everyone.  
- Rejected: a counter for each minute (twice the limit at its turn); counters shared between servers (a store on the request path); the `Forwarded` header (proxies do not send it unasked).

**Consequences:**  
- Each server counts for itself (TD-36).  
- People behind one address share an allowance, so the default is far above what a reader needs.  
- The limits are site configuration, so a change of them is a commit. The index is used on (AD-169).

## 9.71 AD-070 — There Is No Way to Serve Others Unencrypted
**Context:**  
Safety is the first goal of WhisperCMS. A server that others can reach in plain text lets anyone on the way read what visitors do, and change what they get. A warning is overlooked, and leaving encryption to a proxy leaves the mistake possible.

**Decision:**  
The settings lead to one value, `ServingWay`: this machine only, one's own certificate, an automatic certificate, or behind a proxy that encrypts. Every other combination is refused at the start and by `whisper validate`, with the ways on. The HTTP adapter is built from `Listening`, which needs a loopback address, a certificate, or the list of proxies that alone are answered. No option turns this off.

**Rationale:**  
- A new site works at once on the machine it is written on, and the step to the internet cannot be done wrongly without noticing.  
- As the types have no case for everyone in plain text, later code cannot add it by accident.  
- For a proxy on another machine, the operator must say that it encrypts, as the server cannot see it. Only the named machines are answered, so a forgotten firewall shows nothing.  
- Rejected: a warning; a setting `allow_insecure`; counting private networks as safe (others are in them too).

**Consequences:**  
- A server started in a container for a proxy outside of it must name that proxy.  
- Settings of earlier builds that listened for others in plain text are refused.  
- What the named proxy does is the operator's to answer for.

## 9.72 AD-071 — HTTPS and HTTP/2 with `hyper` and `rustls`, Not Pingora
**Context:**  
Earlier notes named Pingora, a framework for proxies. The server must encrypt and speak HTTP/2 on macOS, Windows, and Linux.

**Decision:**  
`adapter-http` adds `rustls` (with `aws-lc-rs`, through `tokio-rustls`) and the `http2` feature of `hyper`. Versions and methods are those that `rustls` offers by default. Limits that the libraries do not have are ours: for cancelled requests, for frames without a purpose, for answers nobody reads, and for how much of the server one visitor takes.

**Rationale:**  
- Pingora supports Windows only in part, and is made for passing requests on, which this server does not do; its cache and balancing would be unused.  
- `hyper` was there already, and `rustls` already encrypts the way to Git remotes. `rustls` has no weak method that one could switch on.  
- HTTP/2 multiplies what one connection can ask for, so each known attack has a test.  
- Rejected: HTTP/2 in plain text (no browser speaks it); HTTP/3 for now (a second transport, for a gain on poor networks only).

**Consequences:**  
- When `hyper` or `rustls` change, the attacks' tests and the checks from outside say whether the limits still hold (TD-40).  
- Programs older than TLS 1.2 cannot open a site.

## 9.73 AD-072 — The Server Keeps Its Certificates Itself
**Context:**  
Encryption that calls for a second program and a timer is left out or ends unnoticed. Certificates live ever shorter.

**Decision:**  
The server obtains certificates from Let's Encrypt or any authority that speaks ACME, shows the proofs on its own ports, and renews when a third of the life is left or when the authority advises it. `adapter-acme` uses `instant-acme` for the protocol; when to ask and what to accept is decided by pure code in `domain` and `application`. What is kept is one secret in the secrets store. Certificates from elsewhere are read from files and looked at again every 30 seconds.

**Rationale:**  
- Five settings and one start lead from a local site to one on the internet.  
- The moment to ask next is kept before each attempt, so that restarts cannot run into the authority's limits.  
- The secrets store is already encrypted, closed to extensions, and backed up.  
- Rejected: `certbot` beside the server (a second thing to install, not on every system); `rustls-acme` (its own cache and timing, which are what must follow our rules); proofs through DNS (needs the rights to each provider).

**Consequences:**  
- The terms of the authority must be accepted in the settings; nobody accepts them for the operator.  
- The host names of a site are public, as authorities list every certificate.  
- A server without a protection key for its secrets store does not start with an automatic certificate.

## 9.74 AD-073 — One Use Case Checks Extension Packages, in the Application Circle
**Context:**  
Packages are checked by publishers, at an install, by `whisper validate`, and at every start. Earlier notes gave the check to the extension host, which runs modules.

**Decision:**  
`check_package` in `application::extensions` is the only check, with ports for files, documents, signatures, and modules. Only it can make a `CheckedPackage`, and only from one can a package be loaded or installed. The extension host gets packages that have passed.

**Rationale:**  
- What an install accepts is what a start accepts, with the same reasons in the same words.  
- The rules are tested without a WebAssembly runtime, and commands need none.  
- The type keeps later code from loading a package around the check.  
- Rejected: a check in the host (the commands would need the runtime); trusting the check of the install (the files lie in a repository that others write to).

**Consequences:**  
- Every start reads and checks all packages: about 60 ms for 20 extensions of 1 MB.  
- A refused package never stops a start; the site is served without it.

## 9.75 AD-074 — A Package Is a Folder with a Signed List of Digests
**Context:**  
A package has several files, lies in a Git repository, and must be what its publisher signed.

**Decision:**  
A package is a folder. `files.sha256` lists every file with its SHA-256, in one exact form that `sha256sum` reads, and the publisher signs the list with `ssh-keygen` in the namespace `whispercms-extension`. The digest of the list identifies the package. `whisper extension seal` writes the list and shows the line that signs it.

**Rationale:**  
- Changes are readable in Git, and anyone can check a package with standard tools.  
- WhisperCMS never handles a publisher's private key; keys in hardware and agents work.  
- The namespace keeps a signature made for something else, such as a commit, from passing for a package.  
- Rejected: an archive (opaque in Git, and unpacking is a risk of its own); signing with keys of a certificate authority or of a registry (an outside party that a site would depend on).

**Consequences:**  
- The rules for names hold for every platform, so that a package is the same on each.  
- Git must not change line ends in `extensions/`; the install sees to that.

## 9.76 AD-075 — The Policy Names Trusted Publishers, and No Command Adds One
**Context:**  
A signature says that a key signed. Somebody has to decide whose key it is, and whether to trust them.

**Decision:**  
Policy files of the kind `publishers` give each publisher's name their keys. A new site trusts nobody. An install with an unknown publisher or key is refused, and shows the key's fingerprint and the lines to add. No command adds them, and nothing is trusted because it came first.

**Rationale:**  
- The decision is a signed commit that can be reviewed and taken back, under the same rules as roles.  
- Removing a key stops its packages at the next start, wherever they were installed.  
- Rejected: trust on first use (the moment when an attacker would come); a central list (a marketplace may later vouch for keys, but a site must not need one).

**Consequences:**  
- The first extension of a publisher takes one more step, with a comparison that only a person can make.  
- Trust has no date on which it ends (TD-42).  
- Since feature 32, two commands write trust in one publisher, the WhisperCMS project itself (AD-133). For every other publisher, all of this holds unchanged.

## 9.77 AD-076 — Modules Are Core WebAssembly 2.0, Limited by Counted Work
**Context:**  
Modules come from outside. Checking one can be made to take long and much memory, and what is valid depends on the proposals that a checker knows.

**Decision:**  
A module is a core module of WebAssembly 2.0 without vector instructions, which the engine is built without (AD-077); components and later proposals are refused. So are a start section, a memory that begins larger than an invocation may have, and imports and exports that do not fit the host interface. `adapter-wasm` checks it with `wasmparser`, which cannot run anything. The entries of each section, and the work of checking the code, are counted and limited before they are looked at. No limit is a time.

**Rationale:**  
- A limit in seconds would refuse on a slow machine what a fast one accepts, and two servers would serve different sites.  
- A fixed set of features means that a module accepted today is accepted by every server of the site.  
- Rejected: the component model (its interfaces still change; it can be added as a later version of the host interface); letting the engine check alone (it would run only on servers, and without our limits).

**Consequences:**  
- Memory for checking is kept from one module to the next and given back at the end, so that many large modules take no more than a few.  
- The checker and the engine must agree on what is valid: both use one version of `wasmparser`.

## 9.78 AD-077 — Extensions Run in an Interpreter on Every Platform
**Context:**  
The server runs on macOS, Windows, and Linux, and admin clients will also run extensions, on iOS and iPadOS without code made at run time. The engine is the wall between untrusted code and everything else.

**Decision:**  
`adapter-sandbox` runs modules with `wasmi`, an interpreter written in Rust, behind the port `Sandbox`, and leaves out its vector instructions. Every invocation has a new instance, and each loaded module an engine of its own.

**Rationale:**  
- An interpreter makes no machine code, so no mistake in such code can open the wall, and no memory has to be executable.  
- One engine behaves alike everywhere, with the same count of work (AD-078), and a preview shows what the server does.  
- Preparing 20 modules of 1 MB takes 3 ms. Wasmtime took 2.6 to 23 s, where a start may take one, and whoever can change a cache of its machine code controls the server.  
- Rejected: Wasmtime with its interpreter Pulley (far slower to prepare); Wasmtime compiled on servers and interpreted elsewhere (two behaviours); a process for each extension (iOS does not allow it, and each costs memory).

**Consequences:**  
- Code runs 5 to 6 times slower than compiled. Heavy work stays in the host.  
- Behind the port, the engine can be replaced if measurements of real extensions ask for it.  
- A flaw in the engine is a hole in the wall (R-26).

## 9.79 AD-078 — Work Is Counted in Units, and Time Is a Second Limit
**Context:**  
An extension must not hold a server up. A limit in time alone ends the same invocation in different places on different machines, and on a busy one at random.

**Decision:**  
An invocation may do 20 million units of work: one for an instruction, and more for what takes longer. The engine gets them in portions of 200,000, and the host looks at the clock between two and begins none in the last twentieth of the time, so that none takes longer than 100 ms. A call that may do only a part of the work, as a handler of a request may, gets portions that are smaller by as much, so its shorter time holds as well. Both are failures. Making the instance is counted too. 16 invocations run at once; others wait within their own time.

**Changed (2026-12-27):**  
By AD-158, the 100 ms are processor time, and by the clock an invocation has 1 s. No more invocations run at once than there are processors, and at most 16.

**Rationale:**  
- What an extension can do is the same everywhere and can be tested by its publisher.  
- Portions need no thread and no signal, and no `unsafe`.  
- Rejected: a thread that interrupts (its moment differs each time); limits that a site can set (an extension would work on one site and not on another; TD-44).

**Consequences:**  
- The most work takes 4 to 15 ms, measured with modules made to be slow, so time only matters on slow or overloaded machines.  
- The costs are part of the behaviour: changing them, or the engine, can end an extension that worked.

## 9.80 AD-079 — A Capability Is Requested in the Manifest and Granted by Name in the Policy
**Context:**  
Administrators have to see what an extension wants and decide, and later versions must not get more unnoticed.

**Decision:**  
Each capability is one module of imports, such as `whispercms:log`. The manifest requests it as `required` or `optional`, and the check refuses a module that imports more than it requests. The policy grants capabilities to one extension by its full name, in files of the kind `grants`. Commands show the lines to add, and add none. Grants apply from the next start on, and are part of the fingerprint.

**Rationale:**  
- What a module can reach is visible in the module itself, so the manifest cannot hide it.  
- A grant is a signed commit that can be reviewed and taken back, like trust in a publisher (AD-075).  
- `optional` lets an administrator refuse something and still use the extension.  
- Rejected: grants for all extensions or for a publisher (the next one installed would have them unseen); asking at a terminal (nothing would record who agreed).

**Consequences:**  
- A first install takes one more step.  
- Without an optional grant the function is there and says no, so every extension has to look at what it returns.  
- Grants that nothing uses are reported by `whisper validate`.

## 9.81 AD-080 — Quarantine Begins With Repeated Failures and Ends With a Trial
**Context:**  
The constitution asks for failing extensions to be put in quarantine. A single failure may come from one odd request. An extension that always fails would cost its whole budget each time.

**Decision:**  
Five failures within a minute begin a quarantine of a minute. Then one invocation is let through; another only once that one has ended, or after 5 s without a word of it (1 s until 2026-12-27, which an endpoint that waits for a service could exceed). If it succeeds, the extension is in use; if not, the quarantine is twice as long, up to an hour. The rules are a pure function in `domain`; `adapter-sandbox` keeps the state of each extension in memory.

**Rationale:**  
- A broken extension is invoked at most ten times in an hour, and one that recovers comes back without anyone.  
- Rejected: for good at the first failure (one visitor could switch an extension off); for good after several (a fault of a moment would need a person).

**Consequences:**  
- Whether an extension runs depends on the moment, so it is told in the log as an error, and counted.  
- A new start forgets the quarantine, and tries the extension once anyway.

**To be changed by feature 91 (decided on 2026-12-29):** only the part that fails is paused, such as one endpoint, route, or event handler, and the whole extension only when several of its parts fail (IX.8).

## 9.82 AD-081 — A Request Runs in Four Phases That Are Types, and Its Handlers Share a Budget
**Context:**  
Plugins see each request at fixed moments: when it arrives, when its content is found, before its answer is sent, and after. A phase that is skipped or run twice would let a handler see or change what it should not. Handlers on the request path cost time that every visitor waits for, and their number is not known in advance.

**Decision:**  
`application` has the trait `RequestPhases` with the phases `observe`, `propose`, `apply`, and `finalize`. Each gives a type, `Observed`, `Proposed`, or `Applied`, that only the next takes and nothing else can make, so the compiler refuses an order that skips or repeats one. `adapter-http` is generic over the trait, with no `dyn`; it gathers the facts of a request only when the trait `observes`, runs `finalize` on a blocking thread when the body is dropped, and calls `closing` once when it stops listening. `EventBus` implements it. The handlers of `request.received`, `content.resolved`, and `response.answering` share `RequestBudget::STANDARD`, 40 million units and 50 ms, in equal shares fixed by their number at startup, each at most what one invocation may take; those of `response.sent` have a budget of the same size of their own; system events get the limits of one invocation.

**Changed (2026-12-27):**  
By AD-094, there is a fifth phase, *answer*, between *propose* and *apply*. By AD-158, the 50 ms are processor time, and all plugins that a request calls have 1 s together by the clock.

**Rationale:**  
- A mistake in the order is a compile error, not a test that might miss it.  
- Static dispatch costs nothing when there is no subscription: a site without them costs under 2 % (reference test).  
- Fixed shares do not depend on what other handlers did, so the same request is treated alike every time.  
- Rejected: a pool that each handler draws from until it is empty (the last ones would go without, and the result would depend on the others); a budget for each handler alone (the delay of an answer would grow with the number of extensions).

**Consequences:**  
- 20 handlers that use all they may take at most 50 ms (P-18; of processor time since AD-158), and 20 that do nothing by at most 2 ms.  
- A share that is not used, because the extension is in quarantine or no place is free, is given to no one.  
- With many handlers each gets little, and a heavy one fails and is quarantined sooner.  
- Proposals (feature 26) fill *apply*; today it does nothing.  
- AD-094 adds the phase *answer*, in which `response.answering` is handled, and replaces the question whether the trait `observes` with facts that are gathered when a handler needs them.

## 9.83 AD-082 — A Handler Reads Its Event as Canonical JSON Through One Host Call
**Context:**  
Extensions may be written in any language that compiles to WebAssembly. The host must not write into a module's memory where the module did not ask, and two servers must give extensions the same bytes for the same facts.

**Decision:**  
WhisperCMS calls `whispercms_event(event, length)`; the module calls `read(address, capacity)` of `whispercms:events`, which copies the data to its memory only if it fits and returns its length either way. This is host interface 0.3.0. The data is JSON without spaces, with keys in a fixed order, made by `Event` in `domain` with an encoder of its own. It is at most 16 KiB, and each value at most 4 KiB; longer values are cut at a character, and `cut` names them.

**Rationale:**  
- Every language reads JSON, and the documentation shows the data as it is.  
- The limits apply to the very bytes that a module reads, and `domain` needs no new dependency.  
- A module chooses where the data goes, so the host writes nowhere else.  
- Rejected: a binary layout of our own (every author would write a reader); MessagePack or CBOR (a library in every module for little gain at 16 KiB).

**Consequences:**  
- A module that wants the data copies it once more than with shared memory.  
- `milliseconds` of `response.sent` depends on the machine; all else is the same everywhere.  
- The kit for writing extensions will read it for authors (TD-45).

## 9.84 AD-083 — Events of Requests Need `observe-requests` and Pass Only Listed Headers
**Context:**  
A request says much about a visitor: their address, cookies, credentials, and what they read. An extension should learn of it only when the administrator agrees, and never what would let it act as the visitor.

**Decision:**  
`request.received`, `content.resolved`, `response.answering`, and `response.sent` need the capability `observe-requests`, which has no function: it decides whether the subscriptions are kept. Without it, an extension that requires it is not loaded; one that requests it as optional is loaded without those subscriptions, with a warning at the start. The data passes only the method, path, query, and listed headers: of a request `accept`, `accept-language`, `content-length`, `content-type`, `if-modified-since`, `if-none-match`, `origin`, `referer`, and `user-agent`; of an answer `cache-control`, `content-length`, `content-type`, `etag`, `last-modified`, and `location`. Never a cookie, credential, the visitor's address, or the body.

**Rationale:**  
- A list of what passes cannot leak a header that nobody thought of; a list of what is kept out could.  
- The grant is a signed commit that can be reviewed, like every other (AD-079).  
- Rejected: all headers but some (a new header would pass unseen); events of requests for every extension (an administrator would not see who reads them).

**Consequences:**  
- `referer` and `user-agent` still say something about a visitor (R-27).  
- An extension that needs another header needs a new version of the host interface.  
- A million random requests are tested: none passes anything outside the list.

**To be changed by feature 115 (AD-186, 2026-12-29):** the fixed list keeps the headers that are known to be safe, without `referer` and `user-agent`. An extension names any other that it wants, and the site grants it or does not. Single cookies and the visitor's address can be granted too.

## 9.85 AD-084 — Themes' Templates Are in a Language the Host Owns
**Context:**  
A theme presents the site through templates. If themes brought their own engines, each would run untrusted code that writes HTML, and no host rule could say how values are escaped. Writing a new language would cost years of work that authors would then have to learn.

**Decision:**  
The manifest's `template_language` names the language of a theme's templates; this version has `jinja`, the language of Jinja and Twig. The host renders it with `minijinja`, pinned to one minor release in `adapter-templates`, behind a guard of our own that lexes and parses each template, refuses every tag, filter, and call that is not listed, and writes the escapers into its outputs before the engine compiles it. The port `TemplateEngine` hides the engine from the core.

**Rationale:**  
- Jinja and Twig are what most theme authors know, with layouts, blocks, and partials.  
- `minijinja` counts work with fuel, so every machine stops a template at the same point.  
- The guard keeps the language that themes may use small and the same across releases of the engine.  
- Rejected: an engine in each theme's module (no host escaping, and much slower); our own engine now (the cost); Liquid as well (no work budget in its Rust engine; it can come later as a second language).

**Consequences:**  
- `minijinja` has one principal maintainer (TD-50), and its updates must pass the conformance suite and the documentation's checked-in bytes.  
- A mistake in the guard could let something through that the engine runs (R-28).  
- A page renders in at most four times the instructions that the same page written by hand in Rust takes (3.0× when measured).

## 9.86 AD-085 — Escaping Is Chosen When Compiling, by Place
**Context:**  
A value is safe in one place of HTML and dangerous in another: text, an attribute, an address, a script. Escaping everything the same way either breaks pages or lets script through, and marking values as safe moves the danger to every author.

**Decision:**  
The guard walks each template with an HTML state machine, as browsers read HTML, and gives every output the escaper of its place: entities in text and quoted attributes; a scheme check for the start of an address (`http`, `https`, `mailto`, `tel`, or relative; anything else becomes `about:invalid#whisper`); percent-encoding later in an address; a check of each address in `srcset`. Outputs in `<script>`, `<style>`, comments, event attributes, `style`, unquoted attributes, and names are refused with help. Branches, loops, and blocks must end in the state where they begin. There is no `safe`: only HTML the host cleaned (`CleanedHtml`) is shown unescaped, and only in text.

**Rationale:**  
- This is the approach of Go's `html/template`, made smaller by refusing the places where escaping is hard to get right.  
- Deciding when compiling costs nothing while rendering, and a template that cannot be made safe is refused before it is installed.  
- Rejected: escaping the page after rendering (a template's markup and a value's can no longer be told apart); escaping JavaScript and CSS values (TD-48).

**Since 2026-12-30:** AD-188 says what happens where browsers do not agree, which attributes of HTMX count as script or as addresses, and how an address of several parts is judged.

**Consequences:**  
- Themes put values for scripts in `data-` attributes.  
- A million random templates with hostile values are rendered and read back by a browser-grade HTML parser in the tests: none adds anything.

## 9.87 AD-086 — Templates Are Compiled in the Package Check
**Context:**  
A theme whose templates do not compile must be found before visitors see it, and validate, install, and serve must not disagree about a theme.

**Decision:**  
Checking a theme's package compiles its templates, after its files have matched their list and its manifest has been read; their problems join the package's other problems, each at its file, line, and column. Loading keeps the compiled templates in the loaded extension, and the server keeps them for its life, beside the extension's module. A theme whose templates do not compile is left out at the start with a warning, as any other refused package is.

**Rationale:**  
- One check gives one answer in every command.  
- Compiling a theme of a hundred templates takes a few milliseconds, which a start can afford and a request cannot.  
- Rejected: compiling on first use (a broken theme would be found by a visitor).

**Consequences:**  
- A site without a theme compiles nothing and holds no engine.  
- Templates change only with a new package, so nothing is recompiled while serving.

## 9.88 AD-087 — One SDK per Language; the Build, the Manifest, and the Harness Are `whisper`'s
**Context:**  
Without an SDK a plugin is written against raw WebAssembly imports and exports, with memory addresses, event numbers, and JSON, which only an expert can do and every author would get wrong in a different way (TD-45). WordPress reaches many developers who write JavaScript and PHP, not Rust. Whatever an SDK offers, it must not widen what an extension can do.

**Decision:**  
Authors get one SDK per language, with the same events and commands: the crate `whispercms` for Rust, with `whispercms-test` for its tests, and the package `@whispercms/sdk` for AssemblyScript, a language with the syntax of TypeScript. Each holds only what has to run inside a module or an author's test: typed event data, typed commands, handler registration, and the dispatcher. Starting, building, and testing a plugin are `whisper extension new`, `build`, and `test`, for every language, with use cases in `application` and the new adapter `adapter-toolchain`. The SDKs have a role of their own, `sdk`, outside the circles: they depend on no workspace crate, and none depends on them.

**Rationale:**  
- One build and one harness cannot disagree between languages, and reuse the host's own checks.  
- AssemblyScript compiles to small modules that need nothing the host does not offer, and reaches authors who know TypeScript.  
- `Host` is a trait implemented by a zero-sized type, so a command compiles to the import call.  
- The SDK depends on no host crate, so a module carries nothing of WhisperCMS; tests against the host's tables keep it in step instead (R-29).  
- Rejected: a build tool in each language, a Cargo subcommand and an npm script (two manifest generators that could disagree, and neither could reuse the host's checks); the SDK depending on `domain` for the names of events (its dependencies in every module).

**Consequences:**  
- Every extension-facing feature adds its API to both SDKs; the parity tests fail until it does.  
- The bridge of the Rust SDK is `unsafe`, as only FFI reaches imports; it is the smallest module that can hold it, on the allowlist, and runs only in WebAssembly (TD-51).  
- Building AssemblyScript needs Node.js 24 and AssemblyScript 0.28 on the author's computer and in CI; neither is linked into WhisperCMS.

## 9.89 AD-088 — A Plugin's Manifest Is Generated
**Context:**  
A manifest written by hand drifts from its code: a handler that never runs because its event is missing, or a plugin that is refused because it uses what it did not request. What a module requests is decided by its imports, which the host checks at load anyway.

**Decision:**  
`whisper extension build` writes `extension.toml`: its events from the handlers (the custom section `whispercms-sdk` that `plugin!` writes, or the AssemblyScript exports), its host interface from the SDK, its capabilities from the module's imports, plus `observe-requests` when a handled event needs it, and its identity, version, name, description, licence, and home page from the project's settings. A capability is `optional` when the settings say so, and `required` otherwise; a setting that names a capability the module does not use stops the build. The manifest is written in a fixed order, then parsed and checked by the code of `whisper extension validate`, and the module is checked by the host's `ModuleReader`. The build writes only `extension.toml` and `module.wasm`, removes a stale seal, and never seals or signs.

**Rationale:**  
- The build cannot accept what a site would refuse, and refuses it with the same problem codes.  
- Need is the author's decision, not a fact of the code, so it belongs in the settings, the same in both languages.  
- Rejected: marking a capability optional in code (different syntax in each language for one flag); probing the module at build time to learn its handlers (a new count in the sandbox, where the section and the exports are static facts).

**Consequences:**  
- Every SDK plugin requests `log`, through which both SDKs write their failure messages.  
- The same sources give the same manifest on every platform; a Rust module is the same only on one platform (TD-52).  
- A new project's first build writes its `Cargo.lock`, as `--locked` is passed only when one exists; later builds keep to it.

## 9.90 AD-089 — The Harness Is the Server's Own Path, With Language-Neutral Test Files
**Context:**  
An author must see what a plugin does before it reaches a site: which handlers run, what they log, what they are denied, and when they run out of their budget. A fake host that imitates the server would have to be kept in step with it, and would differ in exactly the cases that matter.

**Decision:**  
`whisper extension test` checks the built package as a server does, but for its list of files and its signature, and runs each test with the server's grants decision, sandbox, invocation path, quarantine, and budgets, with one plugin and the grants the test gives. Events are made by the host's own constructors. `invoke_observed` returns what the sandbox gave beside what `invoke` returns, and the server keeps calling `invoke`. Tests are TOML files, the same for every language; `whispercms-test` writes a Rust test as such a file and runs the same command. The plugin's warning and error lines go to standard error through the CLI's telemetry, as a server writes them.

**Rationale:**  
- A plugin behaves alike in the harness and on a server by construction, and tests run the same plugins both ways to show it.  
- Test files give the inputs that a server takes from a request, not raw JSON, so they cannot describe data no host would send.  
- `over-budget` lets a test of a runaway handler give the same result on every machine.  
- The Rust library composes no adapters, so it is not a composition root outside the binaries, and builds in seconds.  
- Rejected: a separate fake host (two implementations to keep in step); linking the harness into authors' tests (the sandbox, `application`, and their dependencies in every plugin's tests).

**Consequences:**  
- The harness runs unsigned packages, but only in `whisper extension test`, on the author's computer; `serve` and `install` still require the publisher's signature.  
- A test needs a built package and `whisper` on the author's computer.  
- Needs no site, server, network, or key.

## 9.91 AD-090 — The SDKs Are Used From the Repository Until the First Release
**Context:**  
Authors need the SDKs before WhisperCMS has a release. Publishing to a registry commits to names and versions that the first release should decide. npm cannot install a package from a subfolder of a Git repository.

**Decision:**  
Until the first release, the SDKs are used from the repository by its Git address, at a tag or commit: Cargo finds `whispercms` in the workspace; npm installs `@whispercms/sdk` from the repository, whose root `package.json` is that of the package, `private`, with `index.ts` and `entry.ts` re-exporting the sources in `sdk/assemblyscript/assembly/`. `whisper extension new` uses the tag of its own version, or a local checkout with `--sdk PATH`. Nothing is published to a registry.

**Rationale:**  
- One repository and one version for the host and both SDKs, so they cannot drift.  
- `"private": true` forbids publishing by mistake.  
- Rejected: a separate repository or branch for the AssemblyScript SDK (publishing outside the repository, and a copy that could drift); copying the SDK into each project (authors would edit it, and could not upgrade).

**Consequences:**  
- The repository's root is an npm package without dependencies of its own, so it needs no `node_modules`.  
- The first release adds tags and registry publishing.

## 9.92 AD-091 — The Host Resolves Addresses, and Themes Bind Handlers to Page Kinds
**Context:**  
AD-056 gives every item, archive, and listing one address, computed from the settings. A theme must decide how each looks, and may want addresses of its own, such as `/projects/<name>/`.

**Decision:**  
The host resolves an address, and what it finds is a page kind: `home`, `post`, `page`, an item or the listing of a declared type, an archive, or *not found*. The manifest lists `routes`, such as `GET post` or `GET /projects/{name}/`, and the module is called with the number of one. `GET fallback` is required. The order at serving is fixed: the health address, media, assets, the content index with its redirects, the theme's own addresses, *not found*. `whisper validate` reports an address of a theme that the site could need (`route-taken`).

**Rationale:**  
- Content wins because it is asked first, with no rule of its own.  
- The routes can be read before the module runs, by a reviewer and by `install`.  
- Rejected: patterns that themes declare for content, as rewrite rules do (two owners of one address, and links that change with the theme); asking the module for its routes (it would run before it is trusted).

**Consequences:**  
- Another theme changes the look of a site, and none of its addresses.  
- A page kind that a theme does not know goes to its `fallback`.  
- At a start only routes with a fixed address are compared with the content, as a warning; patterns are compared by `whisper validate`.  
- `GET` is the only method today. Forms come with a later feature.

## 9.93 AD-092 — A Theme's Answer Is Data
**Context:**  
A handler decides what a page shows, and is untrusted. If it wrote HTML, no rule of the host could say what is in it. Copying bodies into the module and out again would also take most of an invocation's work.

**Decision:**  
An answer is JSON: a status, listed headers, and a template with its context, or a redirect within the site. In a context, `{"$value": "found.item.body"}` stands for the host's own value at that path, and other fields whose names begin with `$` are refused. What a handler reads has the same references in place of HTML.

**Rationale:**  
- A theme can only point at HTML that the host cleaned; there is no way to write some.  
- A handler that passes on what was found reads a short request, and nothing of the body.  
- Rejected: HTML with a signature (keys and copies for the same effect); a response stream written by the theme (half a page when it fails).

**Consequences:**  
- Nothing is sent before the whole answer is known to be good.  
- A theme cannot take a body apart, for example to put something after its second paragraph.

## 9.94 AD-093 — Lookups Borrow the Request's Index and Moment
**Context:**  
Pages show more than what is at their address: other posts of an author, the newest items, a page's text in a footer. All of it must be what visitors see, at one moment.

**Decision:**  
`find` and `read` of `whispercms:content`, under the capability `read-content`, answer a lookup while the handler runs: an item by its address, or a page of items by type, term, author, date, and queryable fields. `Sandbox::run` takes the call's *surroundings*, a generic parameter that borrows the request's `Visitors` query. A call has at most 20 lookups, 100 items each (20 with bodies), and 8 MiB of bodies.

**Rationale:**  
- The same index and moment serve the resolution, the handler, and the rendering, so a page never mixes two states.  
- Static dispatch and a borrow, with no copy of the site for each call.  
- Rejected: gathering every datum that a theme might want (work for nothing); pausing the module at each lookup (more states to be wrong in).

**Consequences:**  
- What is hidden cannot be told from what does not exist.  
- The time of lookups counts towards the invocation's limit.

## 9.95 AD-094 — Requests Get the Phase *Answer*
**Context:**  
AD-081 had plugins handle all events before an answer is sent, after it was worked out. With themes, working out the answer is the expensive part, and plugins are to add to what a page shows (feature 26).

**Decision:**  
`RequestPhases` has five phases: `observe`, `propose`, `answer`, `apply`, and `finalize`. In *propose*, `request.received` and `content.resolved` are handled. In *answer*, the theme's handler runs and the page is rendered, or the host answers itself; then `response.answering` is handled. The budget of the handlers, their shares, and their data stay as they were. The facts of an event are gathered through closures, only when a handler subscribes. When no handler hears `response.sent`, which `finalizes` tells, `finalize` runs at once instead of on a blocking thread.

**Rationale:**  
- An event tells of what is about to happen, and not of what is over.  
- The order stays one of types, which the compiler checks.  
- Rejected: the theme's handler in *observe* (`request.received` would come after the page was made).

**Consequences:**  
- This changes AD-081. Plugins made before need no change.

## 9.96 AD-095 — Assets Are Served From the Verified Commit, at Versioned Addresses
**Context:**  
Style sheets, scripts, and fonts are part of a theme's signed package. Browsers should keep them for long, and take a new one at once when the theme changes.

**Decision:**  
A file of the active theme's `assets/` is read from the served commit, as media is, through the port `SiteFiles`. `asset("site.css")` in a template gives `/assets/site.css?v=…`, with 16 digits of the file's SHA-256 from the signed list. With the right version the answer may be kept for a year; otherwise it is `no-cache` with an `ETag`. A template that names an asset that is not there is a problem of the package. HTML is not a type that assets may have.

**Rationale:**  
- The package was checked against that commit, and the bytes of a commit cannot change.  
- Nothing is held in memory but the list of the package.  
- Rejected: the version in the path (relative addresses in a style sheet would carry the version of another file).

**Consequences:**  
- Content cannot be at `/assets/` or below it while a theme has assets (`assets-taken`).  
- A style sheet that names another asset by a relative address gets it without a version, and browsers ask again for it.

## 9.97 AD-096 — Built-in Pages Show the Content Without a Theme
**Context:**  
A theme is untrusted code that can fail, be quarantined, or be missing. Visitors come for the content.

**Decision:**  
Four templates in the `whisper` program show an item, a listing, and *not found*. They are compiled at the start by the engine that themes use, and rendered with the same data. They are shown whenever `themes::answer` has no page for a page kind, whatever the reason, with `Cache-Control: no-store`. An address of the theme's own has none: it gets a short error page. Every such answer is counted and, for a failure, logged with the route and the reason.

**Changed (2026-12-27):**  
There are five templates of pages, as feature 30 added the search page, and two of feeds since feature 31, for RSS and Atom.

**Rationale:**  
- What breaks a theme cannot break them: no untrusted code, no budget, no files of the site.  
- One rule for a failure, a quarantine, no free place, and no theme.  
- Rejected: a default theme behind the active one (it is a module too, and can fail); the theme's last good pages (only those seen before, and old); a quarantine for each route, as IX.8 then put the whole extension in quarantine (feature 91 changes that, see AD-080).

**Consequences:**  
- A site needs no theme to be read.  
- A page that a theme hides from visitors is shown while the theme fails (R-30). Hiding is what drafts are for.  
- Declared fields are not shown, as only a theme knows what they mean.

## 9.98 AD-097 — Proposals Are Typed Values, Applied by the Host
**Context:**  
WordPress plugins change pages with filters: code of every plugin runs over the page, and any of them can break or take over all of it. Plugins here are untrusted, and still have to add a header or a notice.

**Decision:**  
A plugin calls `propose` with the JSON of one proposal: a status, a redirect, a header, or an insertion at one of four places. The host reads it at once into a type of `domain::proposal` that can hold only what is permitted, and answers with a number: taken, or why not. HTML is cleaned by the sanitizer of content, and refused if that would remove anything. After the page is made, the host applies what was taken and accepted. It finds the places with the tokenizer of a browser's parser, and only when something is to be inserted.

**Rationale:**  
- A wrong proposal is told to the plugin that makes it, in its tests already.  
- The rest of the system never sees an unchecked proposal.  
- Rejected: selectors for any element (a plugin would depend on the inner form of a theme, and parsing whole pages is slow); giving the page to plugins (large copies, and they could remove things); proposals as the return value of a handler (one mistake would refuse all of them).

**Consequences:**  
- Plugins can add to a page, and never change or remove what the theme made.  
- A handler that fails loses all its proposals, so there is no half of a change.  
- The list of headers and entries grows only with new versions of the host interface.

## 9.99 AD-098 — Themes Decide by Rules, and Silence Accepts
**Context:**  
The constitution gives the theme the last word on proposals. Asking a theme's handler for each page would be a second invocation, with its own budget and failures.

**Decision:**  
The manifest of a theme has the table `accepts` with nine switches: statuses, redirects, headers, content policies, scripts, and each of the four places. A switch is on unless it says `false`. The host applies them.

**Changed (2026-12-27):**  
For pages there are eleven switches, since features 34 and 35 added `menus` and `widgets`. Feature 31 added eight of their own for feeds, in the table `accepts.feeds`.

**Rationale:**  
- Rules can be read before a theme is installed, and `whisper validate` can say that a plugin and a theme do not suit each other.  
- A theme that does not know of plugins works with all of them, as visitors of other systems expect.  
- Rejected: a handler of the theme that filters (cost, and a further way to fail); accepting only what is listed (every plugin would need changes to every theme).

**Consequences:**  
- A theme cannot decide by the content of a proposal or by the plugin it comes from. The administrator decides on plugins, by grants.  
- A rule for single plugins can be added to the table later.

## 9.100 AD-099 — Scripts Need a Capability of Their Own
**Context:**  
A script on a page can do everything that a visitor can do there, and reads what the visitor enters. It runs outside the sandbox. Still, counting visits or a comment form needs one.

**Decision:**  
`add-scripts` is a capability apart from `propose-responses`. Its grant in the policy has a list `scripts` of `https` addresses, and a proposal with any other address is refused. A plugin names the addresses it wants in its manifest, so that a review shows them. Scripts written in the page are never possible.

**Rationale:**  
- Whoever grants it is told in plain words what whoever controls the address can do.  
- Rejected: one capability for all proposals (the danger would be hidden among harmless things); any address (a flaw in a plugin would be a flaw of the site); adding the address to the theme's content policy (a plugin would loosen what the theme forbids).

**Consequences:**  
- Another address needs a new, signed policy.  
- A theme whose policy does not permit the script stops it in the browser.  
- What is at the address may change later (R-31).

## 9.101 AD-100 — A Status or Redirect Is Decided Before the Page Is Made
**Context:**  
A plugin may say that something is gone. If this were applied to the finished page, the visitor would get the content with the status 410, or the theme would have made a page for nothing.

**Decision:**  
Statuses and redirects can be proposed in `request.received` and `content.resolved` only. After both, the first that the theme accepts is decided. For a status, the theme makes its page of *not found* with `request.status`, and knows nothing of what was found. The status of the answer is the plugin's.

**Rationale:**  
- The page and its status agree, in every theme, without work for its author.  
- Hidden content cannot leak from the theme.  
- Rejected: a status in `response.answering` (the page is made); a page of the plugin's own (presentation is the theme's).

**Consequences:**  
- A theme that fails for this page shows the built-in page of the content (AD-096), so a proposed status is no safe way to withdraw something. The guides say so.  
- A later proposal of another plugin is a conflict, and is told as one.

## 9.102 AD-101 — The Administrator Orders Plugins
**Context:**  
The handlers of an event ran in the order of names. Now the order decides who wins, and what comes first on a page.

**Decision:**  
`site.plugin_order` names plugins that run first, in its order. All others follow in the order of their names. It holds for every event, and for applying proposals. An entry that is no installed plugin stops nothing, and is reported.

**Rationale:**  
- One list in the signed configuration can be reviewed.  
- Rejected: priorities that plugins declare, as in WordPress (they race for the first place); an order for each event (hard to follow, and nobody asked for it).

**Consequences:**  
- A new plugin comes after those that are named, whatever its name is.  
- A plugin cannot ask to be before another; its guide can.

## 9.103 AD-102 — Events of Plugins Are Commands, Sent After the Current Event
**Context:**  
Plugins want to build on each other: a shop says that something was sold, and others count it or send a message. In WordPress, one plugin calls hooks of its own, and the others run inside it, with its rights, its time, and every circle that comes of it.

**Decision:**  
A plugin declares its events in its manifest, and `emit` hands one to the host, which checks it and copies it. When all handlers of the current event of WhisperCMS have ended, and before the next one, the bus sends what was emitted, in a fixed order. A handler of such an event may do what its phase allows, but not emit. If the emitting handler fails, nothing of it is sent.

**Rationale:**  
- No plugin runs inside another, waits for another, or learns whether anyone listens.  
- One level is enough for what hooks of plugins are used for, and circles are impossible instead of limited.  
- The same events come in the same order everywhere.  
- Rejected: a call from plugin to plugin (the constitution forbids it); sending at once (a handler inside a handler); several levels with a limit (circles that stop at a number, and a budget that nobody can foresee); a queue that outlives the request (needs a store, and is a task for agents and scheduled work).

**Consequences:**  
- A plugin cannot ask another for an answer.  
- What is emitted in `response.answering` comes too late for a status or a redirect.  
- While a request is handled, only plugins with `observe-requests` hear, so no plugin passes on what the site did not permit (AD-083).

## 9.104 AD-103 — A Subscription Names the Values It Uses
**Context:**  
Two plugins of different authors are updated at different times. Someone must notice when they no longer fit.

**Decision:**  
A subscription names the event by its full name, and the values that it uses with their types. It fits when the other plugin declares them so. Other values are neither compared nor handed over. A required subscription that does not fit keeps the plugin from being loaded, and so, in turn, those that need its events; an optional one is left out.

**Rationale:**  
- An event can get more values, and nobody has to do anything.  
- The declaration, the check, and the types in the code of both languages are one thing.  
- A plugin gets no more than it said it reads.  
- Rejected: versions of events, or of the other plugin (they say that something changed, not whether it matters); checking when the event is sent (visitors would find the mistake).

**Consequences:**  
- A value that is taken away or gets another type breaks those that use it (R-32); a new event beside the old one does not.  
- What an event means can change without its types, and no check finds that.

## 9.105 AD-104 — The Emitter Pays for Those Who Listen
**Context:**  
One handler can emit 16 events, and many plugins can listen to each. The handlers of a request share 40 million units and 50 ms (AD-081).

**Decision:**  
The calls that the events of one handler cause share equally what that handler left of its own work and time. If a part would be less than 100,000 units or 0.1 ms, none of the calls is made. A listener that uses up its part is stopped, which is no failure and does not lead to quarantine.

**Rationale:**  
- The budget of a request stays what it was, and no other plugin has less because of an event.  
- A plugin cannot bring another into quarantine by leaving it too little.  
- All or none is easier to understand than a list that ends somewhere.  
- Rejected: a budget of its own for events (requests would wait longer); a part of everyone's share (a plugin could slow others by emitting).

**Consequences:**  
- A plugin with many listeners does well to end soon; the guide says so.  
- How much time is left depends on the machine, and how much work does not. Both are told in the log and in `whisper.extension.handled`.

## 9.106 AD-105 — Endpoints Have One Fixed Place for Each Plugin
**Context:**  
Services need an address of a plugin that stays the same. Content, themes, redirects, and other plugins have addresses too, and they change.

**Decision:**  
The endpoints of a plugin are at `/_whisper/plugins/<publisher>/<name>/`, from the top of the host whatever the site's base address is. Nothing else can be there. Everything below `/_whisper/` that is neither the server's own nor an endpoint is a plain 404 of the server's own, for every method, of which no extension learns. An address belongs to at most one endpoint, which is decided when the package is checked.

**Rationale:**  
- No conflict has to be found, reported, or resolved, now or after an update.  
- The address shows whose it is, and a proxy can treat all of them alike.  
- `POST` is accepted at these addresses only, so nothing changes for the rest of the site.  
- Rejected: addresses that plugins choose anywhere (conflicts with content that is written later); an order of plugins (which one answers would depend on what is installed); a separate port (another thing to open and encrypt).

**Consequences:**  
- Addresses are long, and cannot be made to look like pages.  
- Before, the theme's page for *not found* answered below `/_whisper/`; now the server does.

## 9.107 AD-106 — A Message Is Read in Full Before Anything of It Runs
**Context:**  
Anybody can send messages, as slowly and as large as they like. Handlers have few places and little time.

**Decision:**  
The web server reads the message on the asynchronous side, within 30 seconds, the endpoint's limit of at most 1 MiB, 4 MiB for one caller, and 64 MiB for all. What can be refused without it is refused first. Only a whole message whose proof is right waits for a place, at most one second. Endpoints have places of their own, at most half of the processors and never more than 8, and their own sandbox.

**Rationale:**  
- A caller who sends slowly holds memory within a limit, and no thread, no place, and no time of a plugin.  
- Pages and events never wait for endpoints, whatever callers do.  
- A handler sees one whole value, and cannot act on half a message.  
- Rejected: streaming the message into the module (a place for as long as the caller likes, and work before the proof is checked); reading on a blocking thread (100 slow callers would take them all).

**Consequences:**  
- An endpoint cannot receive files over 1 MiB; media are added to the repository, or with the tools of their service (AD-150).  
- When endpoints are busy, callers get 503 with `Retry-After`, sooner than pages would.

## 9.108 AD-107 — WhisperCMS Checks Who Sent a Message
**Context:**  
Services prove with a shared secret that a message is theirs. In WordPress, each plugin stores the secret and checks the proof itself, and some forget it, or compare in a way that gives the secret away.

**Decision:**  
A manifest names one of five forms of signature, or a header with a token, and what it calls the secret. The administrator stores the secret in the secrets store, as `plugin.<publisher>.<name>.<secret>`. `domain::proof` checks the proof before the plugin runs, and only it can make the value `Proven`, without which no handler is asked. Every refusal is the same 401. A signature with a time is refused more than 5 minutes from now.

**Rationale:**  
- A plugin that names a proof cannot forget the check, and a path in the server without it does not compile.  
- No secret is ever in the sandbox, so no plugin can lose one (Principle IX).  
- Reports can say which addresses anybody can use, because the manifest says it.  
- Rejected: giving plugins the secret, or a host call that signs (both put the check back into every plugin); any scheme described in the manifest (a language for cryptography, which would be used wrongly).

**Consequences:**  
- A service with a form of its own needs a new version of WhisperCMS, or a token.  
- A changed secret needs a new start of the server.  
- The same message can come twice within the 5 minutes, and always from services without a time; what is done with it must bear that.

## 9.109 AD-108 — Endpoints Answer with Data, Never with a Part of the Site
**Context:**  
An endpoint is at the site's own host. A page or a script from there could read what the site's pages can, and act for whoever is signed in.

**Decision:**  
An answer has a status, a type, and headers from fixed lists, without HTML, scripts, style sheets, and cookies. Redirects stay on the site. Each answer has `X-Content-Type-Options: nosniff` and a `Content-Security-Policy` with `sandbox`, which a plugin cannot change. Caches keep nothing unless the plugin says so, and never the answer to a proven message. The whole answer is checked before any of it is sent.

**Rationale:**  
- Pages stay the theme's (constitution, plugins and themes), and a plugin is no way around the rules for scripts (AD-099).  
- What callers do need, such as JSON, calendars, feeds, and pictures, is on the list.  
- Rejected: any type with the plugin's word that it is harmless; another host for endpoints (a second name and certificate for every site).

**Consequences:**  
- A plugin cannot offer a page or a file of a type that is not listed.  
- A new type is a small, reviewed change, and nothing that exists breaks.

## 9.110 AD-109 — Plugins Hand Calls Over, and WhisperCMS Makes Them
**Context:**  
Plugins send emails, check payments, and ask other services. In WordPress they do so while a visitor waits, and one slow service makes the whole site slow.

**Decision:**  
The host function `call` checks a call, reserves room for it, and returns. The call is made after the handler came to its end, by one thread that asks `application::extensions::outbound` what is due. That decides without I/O, with the time as an argument: turns, shares, repeats, and pauses. What came of the call is told to the export `whispercms_outcome`, in a phase of its own. `response.answering` permits no calls.

**Rationale:**  
- No visitor waits for a service, whatever plugins do (Principle VI).  
- A handler that fails leaves nothing behind, as with proposals and events.  
- Shares are fixed at the start, so one plugin cannot take the room of another.  
- Rejected: a call that blocks the handler (it holds a place for as long as the service likes); an asynchronous interface for plugins (`wasmi` has none, and both SDKs would need a runtime).

**Consequences:**  
- A plugin handles an answer in another function than the one that asked, with a note to know it by.  
- Calls that wait are in memory only, and lost in a crash (TD-53).  
- A call can arrive twice, as after a lost answer nobody knows whether it did.

## 9.111 AD-110 — The Address That Is Checked Is the One That Is Called
**Context:**  
Whoever controls a name can let it lead to `127.0.0.1` or into the operator's network, also between a check and the call.

**Decision:**  
`adapter-outbound` makes each call on a connection of its own, with `hyper`'s client for HTTP/1.1. It looks the name up once, keeps the addresses that `domain::service::is_public` permits, or all if the grant says `internal`, and connects to one of these. It follows no redirect, keeps no cookie, and repeats nothing by itself. The host proves its name with a certificate that the operating system trusts. Through a proxy the server cannot see the address; there the certificate takes the place of that check, as nothing is sent before it was given.

**Rationale:**  
- Between the check and the connection there is nothing that could look up again.  
- What a client does not have cannot be used against it.  
- Rejected: `reqwest` with a resolver of our own (needs `dyn`, is not asked for hosts that are addresses, and redirects and proxies must each be switched off and stay so).

**Consequences:**  
- Each call pays for a handshake. Connections can be kept later, behind the port.  
- Services that speak only HTTP/2 cannot be called.  
- Behind a proxy, a false name can still cause a connection into the operator's network, on which only the beginning of encryption is sent; the guide advises to let the proxy forbid it.

## 9.112 AD-111 — A Handler That Waits Is Stopped, and Holds No Place
**Context:**  
Some answers need a service, such as whether an order was paid. Endpoints have at most 8 places, and on a small server only one.

**Decision:**  
Only endpoints may wait, with the capability `wait-for-services` and a grant that says so for the service. `wait` ends the run of the module with a trap of the host, the sandbox gives its place back, and so does the web server, through the port `HandlerPlace`. When the answer is there, or 2.5 seconds are over, both places are taken again and the module goes on where it was. One request waits at most 3 seconds, and 8 handlers wait at a time, 2 of one plugin.

**Rationale:**  
- An instance that is stopped does nothing, so it needs no place, and other endpoints are handled meanwhile.  
- Pages cannot wait: the phase of a call is checked by the host, and tests try every phase.  
- Rejected: blocking in the host function (simple, but one slow service would stop all endpoints).

**Consequences:**  
- A handler that waits keeps its memory, up to 16 MiB each.  
- If no place is free in time after the answer, the caller gets 503 though the service was called.

## 9.113 AD-112 — The Model Gateway Is for Agents; Plugins Call What They Are Granted
**Context:**  
Until constitution 5.0.0, every model request had to go through the model gateway, and no request path could reach a model. A plugin that calls services could call one that is a model, and nobody can tell from a host name whether it is.

**Decision:**  
The rules of the gateway hold for agents. A plugin may call any service that an administrator granted by name, one that is or uses a model included, under the rules for every service. An endpoint may wait for it if that was granted too. The gateway itself, its credentials, and its budgets stay out of reach of plugins, and of every handler of a page.

**Rationale:**  
- A rule that cannot be checked protects nobody; a grant that names the host can be reviewed.  
- If access was asked for and granted, it is honored: the administrator decides.  
- Pages stay as fast and as predictable as before.

**Consequences:**  
- What a plugin sends to a model, and what it makes of the answer, has not the controls that agents have (R-34).  
- What a model answers is untrusted, and is checked like everything else that a plugin proposes.

## 9.114 AD-113 — One Setting Names the Proxy on the Way Out
**Context:**  
Many servers reach the internet only through a proxy. Git and telemetry use the variables `HTTPS_PROXY`, `ALL_PROXY`, and `NO_PROXY` already; calls to services and automatic certificates had no way through.

**Decision:**  
`[outbound]` in the instance settings names the proxy, its user, and what is reached without it; the password is a secret. Without the setting, the usual variables count, read by the same matcher as those of Git. Both `adapter-outbound` and `adapter-acme` ask the proxy for a tunnel and encrypt inside it. Services granted as `internal` are always called directly. A proxy that cannot be used is a warning at the start, and what needs it fails with a reason of its own.

**Rationale:**  
- The proxy learns the names of hosts and nothing else.  
- To go around a proxy that does not work would break the rule for which it is there.  
- Rejected: only the variables (the password would be in the environment); a proxy for each plugin (nobody asked for it).

**Consequences:**  
- A server with `HTTPS_PROXY` obtains its certificate through that proxy from this version on.  
- SOCKS, and proxies that ask for a Windows login, are not supported.  
- Git and telemetry do not read the setting.

## 9.115 AD-114 — Dates Are Stored in UTC; the Site's Time Zone Only Shows Them
**Context:**  
Front matter and field declarations could give a date as a day or a local time, meant in the site's time zone, or with any offset, and it was kept as written. The instant of a stored date then depended on another file: a changed `site.time_zone` moved every local date. An offset is not a time zone either: `+02:00` is the distance from UTC at one moment, not the rules for other dates.

**Decision:**  
A date in a content file, and a default, minimum, or maximum of a date field in `site.toml`, is a date and time in UTC. `ContentDate` is an instant and nothing else, and is always written in UTC; the index stores the same text (schema version 9). `site.time_zone`, an IANA name, holds the rules that turn an instant into local time, for permalinks, date archives, templates, and listings. A date in another form is refused. Specification: `specs/009-posts-and-pages/`.

**Rationale:**  
- A date means the same instant on its own, on every machine, under every setting.  
- Daylight saving and changes of the law are the time zone database's business, for each date.  
- Rejected: accepting other forms and converting them on reading (the file would still hold a local time or an offset); storing a zone name with each date (the site has one).

**Consequences:**  
- The content schema is version 2. Version 1 was in no release, so nothing reads it and nothing converts it: in a site made with a development build, dates are rewritten by hand, and commits from before say nothing about former addresses of items with such dates.  
- Authors who write files by hand write UTC. Editors convert from and to the site's time zone.  
- `whisper content list` shows dates in the site's time zone, and in UTC in JSON. `--at` and the queries of themes still take local times: they are asked, not stored.

## 9.116 AD-115 — Settings Are in Files of Their Own, Shared and for Each Environment
**Context:**  
Plugins and themes have things that a site must choose: a currency, a colour, the number of the provider's shop. Some differ between environments, which are branches of one repository, so what is merged takes its files along.

**Decision:**  
The manifest declares settings with types and rules, which are those of custom fields and a few more (`[settings.<name>]`). `settings/<publisher>/<name>/settings.toml` has the values for every environment, and `settings.<environment>.toml` beside it what differs in one. One function in `application::extensions::settings` finds, reads, and checks them for a start, `whisper validate`, and an install. An extension whose settings are wrong in the served environment is not loaded, as one whose package is wrong. Specification: `specs/029-extension-configuration/`.

**Rationale:**  
- All files are in every branch, and each environment reads the ones meant for it.  
- Signer rules work on paths, so somebody can be let change one extension's settings, or those for `staging`, and nothing else.  
- An install replaces `extensions/<publisher>/<name>/` and never touches settings.  
- Rejected: a table in `site.toml` (one mistake would make the site invalid, and whoever may change it may change everything); a different file on each branch under one name (every merge would be a conflict or a wrong value); the last value that was right in the place of a wrong one (the site would not be what its commit says).

**Consequences:**  
- Settings change with a commit, and have an effect at the next start.  
- Whoever can read the repository can read settings; secrets stay in the secrets store (R-35).  
- Until there are pages for settings, they are written by hand (TD-54).

## 9.117 AD-116 — Code Reads One Setting at a Time, and Only Its Own
**Context:**  
Every handler runs in a new instance, so nothing that was read is kept. An extension may have 100 settings and 64 KiB of values, and must not learn those of another.

**Decision:**  
`whispercms:settings.read(name, …)` copies one checked value as JSON, with its default if the site gives none. It needs the capability `read-settings`, and every phase allows it. The values are made into texts once, at the start, and are part of what the extension has access to; the name is looked up only there. The SDKs give typed values: `setting!` in Rust, and classes that the build writes in AssemblyScript.

**Rationale:**  
- A handler that needs one value of a hundred pays for one.  
- There is no function that writes, and no way to name another extension, so there is nothing to check at each call.  
- Rejected: all values as one text (each handler would parse all of it, in WebAssembly); values in the module's memory before it runs (each module would pay, also for what it never reads).

**Consequences:**  
- Reading is counted as work, so an extension that reads much has less left for the rest.  
- Without the capability a read is denied, and gives no default that would hide it.

## 9.118 AD-117 — Values Reach a Style Only Through the Filter `css`
**Context:**  
Templates refused every value in a style (AD-085), so a theme could not show the colour that a site chose.

**Decision:**  
An output in `<style>` or in `style="…"` is accepted when `css` is its last filter. The filter shows a colour of `#` and hexadecimal digits, or a number, and nothing for a missing value; anything else stops the rendering.

**Rationale:**  
- What it writes has only `#`, digits, letters from `a` to `f`, `-`, and `.`, which can end neither a rule, a comment, a string, nor the element.  
- It checks the value and not where it comes from, so it is as safe for what a handler gives.  
- Rejected: an escaper for any text in a style (much to get right, and nobody asked); styles that WhisperCMS writes by itself (names and places are the theme's).

**Consequences:**  
- Names of fonts and addresses cannot be in a style from a setting (TD-48).

## 9.119 AD-118 — The Content Index Is a `tantivy` Index, for Lookups and Lists as Well as for Search
**Context:**  
The content index was a `redb` database (AD-051), and full-text search was to come beside it. `redb` lets one process open a file, so commands could not read the index while a server ran, and it has one principal maintainer. `tantivy` had been set aside for lookups and ordered lists as heavy, which nobody had measured.

**Decision (2026-12-24):**  
`tantivy` 0.27 is the engine of the content index, with only the features `mmap` and `lz4-compression`. Each item, term, address, and redirect is a document that is found by its key. Every ordered list is a field whose keys sort as the list does: a list that begins at a moment is read from a key on, and one that is read in both directions is there twice. Several conditions are met as sets. The rules of AD-051 stay: one commit makes a rebuild whole, and nothing is migrated. `tantivy`'s own merging is off; after the commit the index is merged into one segment and old files are removed. Every checksum is checked when the index is opened. One process rebuilds, under a lock that ends with it; any process may read at any time. Specification: `specs/030-site-search/`, research R1, R7, and R15.

**Rationale:**  
- There is one derived store, one rebuild, and one commit for pages and searches, so they never show different states.  
- With 10,000 items, the first page of a list takes 8 to 22 µs and an address 0.9 µs, against 6 to 13 µs and 0.6 µs with `redb`: far within the 10 ms of P-08. A rebuild takes as long, and the index a quarter of the space.  
- A prototype was killed 60 times while it rebuilt, and opened 4,356 times during rebuilds of another process: no state was broken. Of 1,200 damaged files, the checksums found every one that mattered.  
- It is widely used, has two maintainers, is pure Rust, and builds for every desktop and mobile target.  
- Rejected: `redb` with word lists of our own (about 500 lines that a maintained crate has); `redb` and `tantivy` side by side (two stores to keep equal); SQLite with FTS5 (C on every mobile target, and counts that include hidden items); LMDB (C, and `unsafe` across the FFI boundary); `sled` (no stable release in years); `fjall` (made for many writes, and the index is written at once and read often).

**Consequences:**  
- Commands that read the index work while a server runs. A second server on one site directory is still refused, by a lock of the server's own, `serve.lock`.  
- The files of the index are mapped into memory (R-37).  
- Several conditions read every match, so their cost grows with the site (TD-57).  
- The lock file has 41 more crates, and the program is about 5 MB larger.  
- An index of schema version 9 is not read; the next start or `whisper rebuild-index` builds it again.

## 9.120 AD-119 — A Search Counts Only What Visitors See, and Scores in Whole Numbers
**Context:**  
How well an item matches depends on how rare its words are and on how long the items are on average. Counted over every item of the index, those numbers tell of drafts, private items, and scheduled ones: an order that changes when somebody writes a draft says what the draft has. And floating-point sums may differ between processors, so that two servers of one site would order results differently.

**Decision (2026-12-24):**  
A search first finds which items are visible at its moment. Every count is over these alone: how many there are, how many have a word, and their average length. The scores of `tantivy` are never asked for. `domain::search::rank` computes the published formula BM25 in whole numbers, its logarithm included. A word counts 8 times in the title and 4 times in the excerpt or the name of a term; another form of it counts half. Equal scores go by date, the newest first, then by address, then by the item's folder and path. Specification: `specs/030-site-search/`, research R8 and R9.

**Rationale:**  
- A test adds hidden items to random sites and expects the same bytes for 10,000 searches.  
- The index says which items have a word and how often; the domain says what that is worth, without I/O and without the engine.  
- Rejected: the scores of the engine (they count hidden items); filtering its results afterwards (the counts stay wrong, and so do the pages); an index for each moment.

**Consequences:**  
- A search reads every match, so its cost grows with the site: with 10,000 posts of 10 KB, the costliest takes about 20 ms on the development machine.  
- The weights are few and in one place. A collection of 46 searches in three languages guards them.

## 9.121 AD-120 — A Site Has One Language, and Its Words Follow That Language's Published Rules
**Context:**  
Visitors write `boat` and mean `boats`. Which forms belong together depends on the language, and so do the letters that are letters of their own and the words that are too common to look for.

**Decision (2026-12-24):**  
`language` under `[site]` names the site's language by its standard code. For 18 languages, `domain` applies the rules of the Snowball project through the crate `frostem`, which is pinned to one exact version and used in one private module. The lists of very common words are text files in `domain`: 13 of Snowball, and five of our own for Arabic, Greek, Romanian, Tamil, and Turkish. In any other language, or without one, a word is found only as it is, whatever its case and accents, and `whisper validate` says so. In writing without spaces, each two characters that follow each other are a word. Specification: `specs/030-site-search/`, research R2, R4, and R5.

**Rationale:**  
- The index and every search must use the same rules, so they are a pure function in the domain, as Unicode normalization is, and not a port that could have two implementations.  
- Published rules can be tested: 20 pairs of words for each language, and a checksum that says when an update changes them.  
- Rejected: guessing the language of each text (wrong for short ones); dictionaries (megabytes, and an index would depend on their version); rules of our own beside the published ones.

**Consequences:**  
- Irregular forms are not found: `child` does not find `children` (TD-56).  
- An update of `frostem` that changes a stem needs a new schema version of the index.  
- `frostem` has one publisher (TD-55).

## 9.122 AD-121 — A Word Is Stored Without Accents, With the Stems of Both Spellings
**Context:**  
Visitors leave accents out, and accents should make no difference. But the published rules need them: `songèrent` and `songera` have one stem, `songerent` has another. Removing accents first would lose 20 % of the pairs that the rules find in French, and 12 % in Spanish.

**Decision (2026-12-24):**  
A word is stored without accents, except on the letters that the site's language counts as its own, such as `ñ` in Spanish. Its stems are those of the word as written and of the word without accents. The index also keeps, for each word without accents, the stem that visible items give it as they write it. A search for a word uses all three: so `songerent` finds what `songèrent` finds. Specification: `specs/030-site-search/`, research R3.

**Rationale:**  
- Nothing is lost for those who type accents, nor for those who do not.  
- Only what visible items write counts, so this tells nothing of hidden ones (AD-119).  
- Rejected: removing accents first (the losses above); keeping them (many leave them out).

**Consequences:**  
- An index has up to two stems for each word. How often an item has another form is the larger number of the two, so no occurrence counts twice.

## 9.123 AD-122 — Searches Have Places of Their Own
**Context:**  
A search costs up to a hundred times as much as a page. Ten visitors with costly ones could take ten processors, and everybody else would wait.

**Decision (2026-12-24):**  
At most half of the processors search at the same moment, at least one and at most eight. At most 48 more searches wait, up to one second; then the search page answers 503 with `Retry-After: 1`. A theme's lookup by words waits at most 20 ms and is then told `busy`, as its handler has a tenth of a second and holds a place that readers need. A search has at most 200 characters and 10 words. Specification: `specs/030-site-search/`, research R10.

**Rationale:**  
- Of the 64 threads that answer requests, eight or more are always free for pages.  
- Fifty visitors who search at the same moment all get an answer: 95 % within 6 ms on the development machine.  
- Rejected: no limit (pages would wait); a limit for each visitor alone (many visitors together do the same); sixteen that wait, as first planned (some of fifty visitors were refused).

**Consequences:**  
- On a machine with few processors, many costly searches at once make some visitors try again; pages stay fast.  
- Feeds take the same places since feature 31 (AD-129).

## 9.124 AD-123 — The Index Stores the Final HTML of Each Item
**Context:**  
Content was rendered when it was first asked for, and kept only in memory (AD-066). A site with more content than fits there rendered it again and again, and every restart began from nothing. The HTML depends on the moment: a link to a scheduled item is plain text until that item appears.

**Decision (2026-12-24):**  
A rebuild renders each item once and stores the *final* HTML and outline: the one with links to all items that visitors see at some moment. Beside it is the moment from which it is right, the latest at which one of the linked items appears, or none. A request first asks whether visitors see the item, then reads what is kept in memory, else what the index stores if its moment has come, and else renders the Markdown, which stays in the index. The build record has a digest of the HTML that the site permits, so other settings build the index again. Specification: `specs/030-site-search/`, research R17.

**Rationale:**  
- Reading takes about a twentieth of the time of rendering, for the first request as for the last.  
- The final HTML does not depend on when the index is built, so equal commits give equal indexes.  
- Nothing is written when a scheduled item appears.  
- Rejected: marks in the place of links to scheduled items, filled in at each request (a second way to write HTML after the sanitizer); the HTML of the moment of the rebuild (two builds of one commit would differ); a larger memory cache (over the 50 MB of an idle server, and lost at a restart).

**Consequences:**  
- A rebuild takes longer and the index is about half as large again.  
- The sanitizer runs before the HTML is stored, so whoever can write to the folder of the index can change pages (R-38).  
- A change of how WhisperCMS renders needs a new schema version of the index; a test with a checksum over the HTML of the published Markdown examples says so.  
- `whisper content render` renders afresh, also items that visitors do not see.

## 9.125 AD-124 — A Feed Is Found Through Its Page
**Context:**  
Each term, each author, each type, and the site has a feed in two formats. Their addresses could be stored in the index, as those of pages are.

**Decision (2026-12-25):**  
A feed is not stored. The resolver takes the ending of a feed off the path, resolves the rest as it does for a page, and adds the ending again. WordPress's other endings, such as `feed/rss2/`, and `/?feed=rss2` lead there. Specification: `specs/031-feeds/`, research R1 and R2.

**Rationale:**  
- A feed exists exactly when its page does, and a page that has moved takes its feed with it.  
- The index does not grow.  
- Rejected: addresses of feeds in the index (two more for each term and author, and a second truth about what exists).

**Consequences:**  
- A stored address wins over a feed's. `whisper validate` names what is in the way.  
- When the site changes its word for feeds, old addresses lead nowhere, unless the owner adds redirects (TD-58).

## 9.126 AD-125 — The Identity of an Entry Is Made of Its Host and File
**Context:**  
A reader knows an entry by its identity. If that changes, everybody sees old entries as new ones. Addresses change with the structure of permalinks, with slugs, and with dates.

**Decision (2026-12-25):**  
The identity is a UUID of version 8, made with SHA-256 of the site's host, its base path, the kind of the item, and the path of its file. That of a feed is made of what it lists. Specification: `specs/031-feeds/`, research R4.

**Rationale:**  
- It survives a new slug, date, title, structure of addresses, and the change to HTTPS, and is the same in both formats.  
- It needs no stored state, and does not show the name of the file.  
- Rejected: the address (changes too often); an identity in the front matter (every file would have to change, and a copy of a post would have the same).

**Consequences:**  
- A renamed file or another host makes entries new for readers, once (R-39).

**To be changed by feature 97 (AD-182, 2026-12-29):** the identity follows the ID of the item, which is the path of its file unless the file names another. Entries stay the same for readers.

## 9.127 AD-126 — Feeds Have a Built-In Form, a Theme's Form, and Additions of Plugins, and Are Checked as a Whole
**Context:**  
Themes and plugins should have the same freedom for feeds that they have for pages. But a browser shows a broken page as well as it can, while a reader drops a broken feed, and nobody at the site sees it.

**Decision (2026-12-25):**  
WhisperCMS makes a feed of its own in each format. A theme with a route for feeds makes them instead, and plugins add to them. A new port, `FeedMarkup`, reads the finished feed of a theme, and each feed with additions, before anything is sent: well-formed XML, the elements that the format needs, their dates and addresses, only entries that were given for this answer, no scripts, and only permitted HTML in texts. If a theme's feed fails, the reader gets the built-in one, and the theme's failure counts as for a page. The adapter uses `roxmltree`. Specification: `specs/031-feeds/`, research R5, R9 to R11, and R13.

**Rationale:**  
- A subscriber always gets a correct feed, whatever an extension does.  
- `roxmltree` refused all 21 documents that must be refused; the faster `quick-xml` let 17 of them through.  
- The built-in feed is not checked for each request: tests prove it for 10,000 random sites.  
- Rejected: a description of the feed instead of a template (themes would lose their templates); sending what the theme made without a look.

**Consequences:**  
- The check of the largest feed takes about 3 ms.  
- A theme's feed at an address of its own has no built-in form, so its failure is an error page.

## 9.128 AD-127 — Themes Write XML in Templates of Their Own Sort
**Context:**  
The guard of templates knows HTML: which element holds text, where an address stands, and what a browser forgives. XML has other rules.

**Decision (2026-12-25):**  
A template whose file ends in `.xml` is one of XML. A reader of its own finds the place of each value when the theme is checked: values stand in text and in quoted attributes and are escaped there, and nowhere else. HTML of the site is escaped like any text, as feeds carry it. The filters `rss_date` and `atom_date` write dates as the formats need them. Templates of XML and of HTML do not include each other. Specification: `specs/031-feeds/`, research R6.

**Rationale:**  
- An author finds a misplaced value when the theme is built, and not when a reader asks.  
- The language, its limits, and its tools stay the same for authors.  
- Rejected: escaping without a look at the place (a value in the name of an element would break the feed only for some titles).

**Consequences:**  
- The route decides which sort an answer needs. An answer with the other one is refused.

## 9.129 AD-128 — What Plugins Add to Feeds Comes From a Fixed Table
**Context:**  
Podcasts, licenses, and credits have elements of their own in several namespaces. Plugins could add any XML.

**Decision (2026-12-25):**  
A plugin proposes one element of a table of 43 rows, with a text and attributes that are each checked by their sort, for the feed or for its entries; or HTML at the start or the end of an entry's text, by the rules of content. WhisperCMS writes the element, with its namespace, as each format needs it. An element that can be there once, and is there, is a conflict: the feed's own wins, then the first plugin's. Specification: `specs/031-feeds/`, research R12.

**Rationale:**  
- Everybody can say what a feed means, and two plugins cannot contradict each other unseen.  
- A plugin works with every theme, whatever prefixes its templates use.  
- Rejected: any well-formed XML (nobody could judge it); text at a place in the file (every theme writes another one).

**Consequences:**  
- An element that is not in the table needs a new version of WhisperCMS, or a theme that writes it.  
- Elements that publish an e-mail address are left out on purpose.

## 9.130 AD-129 — Feeds and Searches Share the Places for Costly Requests
**Context:**  
The largest feed costs many times as much as a page, and readers ask at the full hour, all at once.

**Decision (2026-12-25):**  
A feed takes one of the places that searches have (AD-122), waits as long, and is answered with 503 and `Retry-After` when there is none in time. A plugin's status or redirect needs none. Specification: `specs/031-feeds/`, research R15.

**Rationale:**  
- One bound protects the pages from both together. Two bounds would add up.  
- Rejected: finished feeds kept in memory (up to 4 MiB each, over the limit of an idle server, and one for each format, term, and author; and handlers may answer each request in another way).

**Consequences:**  
- Many costly searches can make a reader come back a second later, and the reverse.

## 9.131 AD-130 — Site and Moment Decide What Is at the Home Address
**Context:**  
Owners want a page of theirs at the home address and the posts elsewhere. A new site has no posts at all, and answered its home address as not found (TD-28).

**Decision (2026-12-25):**  
`[front_page]` in `site.toml` names a page, and perhaps a second one at whose address the latest posts are. It is in force at a moment while visitors see the first page then. The visitors' view of the index decides it for each request, so addresses, redirects, listings, facts for themes, and commands agree. The index stores what the site says, and not what is in force. Without posts, the home address shows an empty listing. Specification: `specs/032-default-theme/`, research R1 to R3.

**Rationale:**  
- A scheduled front page appears by itself, and a hidden one leaves no trace.  
- Every theme, and the built-in pages, have the same addresses.  
- Rejected: a setting of the theme (addresses would change with the look); addresses in the index as they are at the rebuild (they would be wrong at the next moment).

**Consequences:**  
- Addresses of the front page and the posts are those of a moment. Whoever writes one must ask the visitors' view.  
- A site without the setting reads nothing more.

## 9.132 AD-131 — The Host Chooses the Template by the Hierarchy When the Theme Asks
**Context:**  
In WordPress, a file `category-news.php` changes how one category looks. Here, a handler named each template.

**Decision (2026-12-25):**  
A theme whose manifest says `hierarchy = true` may answer without naming a template. The host then takes the first name of a fixed list for the page that the theme has. The names are WordPress's; a term below others has its whole path first, and a slug in another script is written as domain names write it. An item can ask for a template that the theme offers. Specification: `specs/032-default-theme/`, research R4 to R7.

**Rationale:**  
- One more file is enough, without code, in every language.  
- One implementation, which both SDKs, the harness, and `whisper theme names` use.  
- Names are compared with those of compiled templates. Nothing that visitors or authors write reaches a path.  
- Rejected: the list in each SDK (two implementations to keep alike, and more work in the sandbox).

**Consequences:**  
- The list is part of the host interface (0.3.9): names are added, and never change their order.  
- A template with a mistyped name is never used. The build and the check say so.

## 9.133 AD-132 — The Default Theme Is Built From the Starter, Signed by the Project, and Held in the Program
**Context:**  
A new site had only the built-in pages. The starter of themes was nearly a whole theme already.

**Decision (2026-12-25):**  
The starter in AssemblyScript, filled with the identity `whispercms/default`, is the default theme's only source. `cargo xtask default-theme build` builds it, the project's owner signs it with a key of their own, and the package is in the repository and in the program. `whisper` writes it into a site, where it is an extension like any other. A test compares the package with what the source gives, and checks its signature. Specification: `specs/032-default-theme/`, research R10, R11, R15.

**Rationale:**  
- What authors start from is what owners use, so it is tested once and stays good.  
- The theme has no rights that others lack. The sandbox, the policy, and the signature hold for it.  
- A site keeps its version until its owner takes a new one: no update of the program changes a site.  
- Rejected: a theme inside the program that no site lists (it would be trusted without a decision); a download (it needs a network and a server).

**Consequences:**  
- A change of the starter or of its SDK needs a new signature (TD-60, R-40).

## 9.134 AD-133 — Two Commands Write Trust in the Project
**Context:**  
AD-075 says that no command adds a publisher. Then a new site could show the default theme only after its owner compared a key.

**Decision (2026-12-25):**  
`whisper init` and `whisper theme add` write the project's public key and the grants of the default theme into the policy, in two files of their own. They say what each means and how to take it back. They never replace a key, commit nothing, and `--no-theme` leaves all of it out. Specification: `specs/032-default-theme/`, research R12, R13.

**Rationale:**  
- The key comes with the program that the owner runs already, and whoever could change the one could change the other.  
- Trust still begins with a commit that a person signs, and can be reviewed and taken back.  
- Rejected: trust that the server assumes (no commit would show it); a question at the start (nobody can compare the key with anything better).

**Consequences:**  
- For every other publisher, AD-075 holds unchanged.

## 9.135 AD-134 — One Pinned Chromium Checks Accessibility
**Context:**  
Contrast, sizes, and what a script changes can be seen only in a browser. Results of a checker differ between versions of browsers.

**Decision (2026-12-25):**  
The guardrail `accessibility` opens every page of the default theme's test sites in one named build of Chromium, with `axe-core`. It fetches the build once, checks its SHA-256, and keeps it outside the repository, for every branch. It runs on macOS and Linux locally, and on Linux in CI. Tests without a browser check the pages on every platform. Specification: `specs/032-default-theme/`, research R14.

**Rationale:**  
- The same build finds the same everywhere, and a new one is a change that can be reviewed.  
- Rejected: any browser that is installed (results would differ between machines); a driver for browsers (one more large dependency); no browser (nothing would look at colours).

**Consequences:**  
- Other browsers are not checked by machine.  
- A machine finds only a part. The guide lists what people check, when, and with what.

## 9.136 AD-135 — A Child Theme and Its Parent Become One Theme When a Server Starts
**Context:**  
A site's owner wants to change some parts of a theme and still get its new versions. Something must decide for each part whose it is.

**Decision (2026-12-25):**  
A theme can name one other theme as its parent, with the versions that fit. After both packages were checked alone, `themes::inherit` makes one resolved theme of them: one set of compiled templates, one table of assets, one list of offers, one set of acceptance rules, and the settings of both. There is one level: a parent has no parent. A pair that does not fit makes the child a refused extension, so the site is shown with the built-in pages, and `whisper validate` and `whisper extension install` tell it before a commit. Specification: `specs/033-child-themes/`, research R3, R5, R6, R9.

**Rationale:**  
- A request sees one theme, as before, so it costs nothing more.  
- Each package stays as its publisher signed it.  
- Rejected: asking the child and then the parent at each lookup (slower, and partials that a parent includes would need it inside the engine); a merged package on the disk (nobody signed it); several levels (WordPress has one, and each more makes it harder to say where a part is from).

**Consequences:**  
- A new version of a parent can make a child unusable. An install that would do so is refused.  
- A copy of a file does not get the repairs of its original (R-41, TD-62).

## 9.137 AD-136 — A Child Theme Has No Code
**Context:**  
In WordPress, the code of a child runs beside that of its parent, and each can break the other.

**Decision (2026-12-25):**  
A child has no module, no routes, no events, and no capability but `read-settings`, for settings of its own. The parent's code answers, with the parent's name, grants, state, and quarantine. A child has other values for the parent's settings in `[defaults]`, which count where the site says nothing. Specification: `specs/033-child-themes/`, research R1, R7, R8.

**Rationale:**  
- Changing the look needs no compiler and no trust in more code.  
- It is always clear whose code did something, and who granted what.  
- Rejected: code of the child before that of the parent (two modules for a page, and the questions of whose answer counts and whose grants hold).

**Consequences:**  
- Who needs other values in templates, or other addresses, writes a theme or a plugin.

## 9.138 AD-137 — `parent:` Names a Parent's Own Template
**Context:**  
A child that has a template `layout` often wants to fill a block of the parent's `layout`, not to copy it.

**Decision (2026-12-25):**  
In `extends` and `include` of a child's templates, `parent:` before a name means the parent's own template. Every other name, also in the parent's templates, is that of the resolved theme. Originals are compiled only when a template of the child names them, and are never chosen, offered, or listed. Specification: `specs/033-child-themes/`, research R4.

**Rationale:**  
- No file can have a name with `:`, so nothing that was valid changes its meaning.  
- The check of missing templates and circles covers it as it is.  
- Rejected: `{% extends "layout" %}` meaning the parent's when it is in `layout` itself (one line with two meanings, and nothing for partials); the publisher in the name (long, and wrong when a parent is renamed).

**Consequences:**  
- A parent that renames or deletes a template is noticed by its children at the check.

## 9.139 AD-138 — Menus Belong to the Site, Locations to the Theme
**Context:**  
Owners want links in an order of their own on every page. What may be shown is known only to the host; how it looks is up to the theme.

**Decision (2026-12-25):**  
Menus are named lists in `site.toml`, and `[menu_locations]` assigns them. A theme declares locations with a description in its manifest, and its templates get `menus` with the entries of each. An entry names its target: an item by its file, a term, a listing, the front page, or an address. The host finds out label and address, and leaves out what visitors do not see, with everything below it. What leads to nothing is an error of `whisper validate`, but stops neither a server nor a new index. Plugins propose entries for the start or the end of a location, as other response proposals, before the page is made. Specification: `specs/034-navigation-menus/`, research R1, R2, R5, R7 to R9, R11.

**Rationale:**  
- A menu is versioned, signed, and checked like the rest of the site, and stays when the theme changes.  
- Links stay right when an address changes, and no theme can show hidden content by mistake.  
- Rejected: a file for each menu (one more kind of file for a few lines); HTML from the host (the look is the theme's); plugins that change the whole menu, as filters in WordPress do (nobody could say who removed an entry).

**Consequences:**  
- An entry can disappear without anybody noticing (R-42).  
- A changed menu is served by a new instance (AD-167).

## 9.140 AD-139 — Menus Are Prepared Once and Marked for Each Page
**Context:**  
A menu of 100 entries on every page would cost 100 lookups for each, and what visitors see changes with time, not only with commits.

**Decision (2026-12-25):**  
All assigned menus are prepared together, with labels, addresses, and ready values, and kept in `RenderedItems`, the store of one served commit. They hold until the next moment at which something that they could show appears. For a page, an index from address to entries finds those to mark; only they and those above them are made anew. Specification: `specs/034-navigation-menus/`, research R3, R4.

**Rationale:**  
- A page with 100 entries in both locations is answered as fast as one without.  
- A scheduled page is in the menu at its moment, without a timer.  
- Rejected: menus in the index (it would depend on the moment); menus with the facts about the site, which are made once (scheduled items would never appear).

**Consequences:**  
- A new commit has a new store, so nothing old has to be found and thrown away.

## 9.141 AD-140 — Templates May Loop Recursively, at One Place of the HTML
**Context:**  
Entries have entries below them. The guard of templates refuses macros and includes in a circle, so a theme would need a loop for each level.

**Decision (2026-12-25):**  
`{% for … recursive %}` with `loop(…)` is permitted. The call must be a whole output, directly in its loop, where the HTML is at the same place as at the start of the loop. The fuel, the size of the page, and the depth of the engine stop a loop that never ends. Specification: `specs/034-navigation-menus/`, research R6.

**Rationale:**  
- The escaper of each output is chosen once and is right on every level.  
- It is the syntax of Jinja, which authors know.  
- Rejected: a flat list with levels (the template opens and closes lists by counting, which the guard cannot check).

**Consequences:**  
- An `if` or `else` of such a loop counts only for the outermost values; the guide says so.

## 9.142 AD-141 — Regions Belong to the Theme, Widgets to the Site
**Context:**  
Owners want blocks beside the content, such as the newest posts, a search, or what a plugin has. A place for them is part of the look; what is there is a choice of the owner.

**Decision (2026-12-26):**  
A theme declares regions with a description in its manifest, and `[regions]` in `site.toml` lists the widgets of each, in order. Seven kinds are of WhisperCMS. A plugin declares the widgets that it offers, and the owner places them as `publisher/name:widget`; what a plugin gives for one that is not placed is shown nowhere. A theme can refuse those of plugins. The built-in pages have no regions. A widget that names what is not there, or has HTML that is not permitted, is an error of `whisper validate`, but stops neither a server nor a new index. Specification: `specs/035-theme-regions-widgets/`, research R1, R2, R7 to R9, R11.

**Rationale:**  
- It is the rule of menus (AD-138): the placement is versioned and signed, and stays when the theme changes.  
- Nothing gets onto a page beside the content that the owner did not put there.  
- Rejected: plugins that place themselves (the owner would not know why something is there); regions that a site declares (no template would show them); a file for each widget (one more kind of file for a line).

**Consequences:**  
- A widget can disappear without anybody noticing (R-43).  
- A region has the same widgets on every page (TD-64), and a changed one is served by a new instance (AD-167).

## 9.143 AD-142 — Every Widget Has a Plain Form
**Context:**  
Themes should be able to give each kind of widget a look of its own. But plugins offer widgets that no theme knows, and later versions add kinds.

**Decision (2026-12-26):**  
Each widget comes to templates with its title, its kind, its plain form in HTML, and the values that the plain form was made of. The plain form has no `id`, `class`, or landmark, and is right for screen readers by itself. A theme shows it unchanged, or makes its own form from the values. The default theme has a partial for each kind of WhisperCMS. Specification: `specs/035-theme-regions-widgets/`, research R3, R7, R10.

**Rationale:**  
- A region takes a theme four lines, and shows every widget that there is or will be.  
- A child theme changes the look of one kind with one small file.  
- Rejected: values only (a theme would show nothing for a kind that it does not know); HTML only (the look is the theme's); templates of plugins (a plugin would decide the look of a page).

**Consequences:**  
- The plain forms are an interface: a change of their elements can be seen in themes.

## 9.144 AD-143 — Widgets and Menus Are Prepared Together
**Context:**  
The categories and archives of a site with 10,000 posts take many lookups, and are the same on every page but for the mark of the current link. What visitors see changes with time.

**Decision (2026-12-26):**  
The widgets of WhisperCMS are prepared with the menus (AD-139) and kept in the same place of `RenderedItems`, with one interval in which both hold: until the next item appears. For a page, an index from address to links finds the widgets with a current one; only those are made anew, and all others are shared. Months are found from the newest post backwards, a lookup for each month that is shown. Specification: `specs/035-theme-regions-widgets/`, research R4 to R6.

**Rationale:**  
- A page with a widget of each kind is answered about as fast as one without.  
- A scheduled post is in every list at its moment, without a timer.  
- Rejected: widgets in the index (they depend on the moment); a store for each widget (more to keep in step, for nothing that a visitor notices).

**Consequences:**  
- The first page after a start, or after an item appears, takes a little longer.

## 9.145 AD-144 — As Many Pages at Once as the Processors Are Good For
**Context:**  
Pages were made on up to 64 threads at once, whatever the machine. Making a page is almost only work for the processor: about a quarter of a millisecond of it. With 50 visitors on four processors, the threads interrupted each other, and the slowest twentieth of the pages took three times as long as the average. On a slow machine that was more than the 50 ms that the specifications allow.

**Decision (2026-12-26):**  
At most four pages for each processor are made at the same moment, and at most 64 (`Limits::pages`). More wait, the first to come first, without a thread. A search or a feed gives its place back as soon as it is known to be one, as it waits for a place among the costly ones (AD-122, AD-129). Health, endpoints, and what runs after an answer do not need a place.

**Rationale:**  
- A page that has begun is finished soon, instead of all being finished late.  
- More than one for each processor, as a page may wait for the disk. Four and sixteen for four processors were measured, and thirty-two and more were worse.  
- Rejected: fewer threads (searches and feeds wait on them, and would keep pages from being made).

**Consequences:**  
- With up to four processors, the 16 answers of one visitor can take every place. Whoever comes next is the next to get one.

## 9.146 AD-145 — A Component Is a Tag in Markdown That a Plugin Declares as Data
**Context:**  
Authors want more than Markdown has: notices, facts of a recipe, buttons. Shortcodes of WordPress run code of a plugin on each page, and leave their brackets in the text when the plugin is gone. Its blocks keep HTML and JSON in comments, which other tools cannot edit well.

**Decision (2026-12-26):**  
A component is written as a tag, `<acme-shop-notice kind="warning">`, with Markdown inside. Its name begins with the id of its plugin, so two plugins rarely claim one, and none can take that of another unnoticed. The plugin's manifest declares each component with its values, their types, and a plain form in a small language with values, one inside, and conditions. The host checks each use and makes the HTML. Specification: `specs/036-content-components/`, research R1 to R5.

**Rationale:**  
- An unknown tag is something that Markdown already allows, and other tools show what stands inside it.  
- A declaration can be checked before anything is published. It needs no grant, no budget, and no quarantine.  
- Rejected: brackets as in WordPress (they stay in the text of every other tool); directives with colons (few tools know them); code of plugins for each component (slower, and different on each request); components of the core (they belong to plugins).

**Consequences:**  
- A component shows only what is written in the post. What depends on the moment or the visitor is a widget, or the theme's.  
- The name, the values, and the plain form of a component are an interface for the content of every site that uses it (R-44).

## 9.147 AD-146 — A Mistake in a Component Costs Only the Component
**Context:**  
A plugin can be removed, or its new version can drop a value, while hundreds of posts use its components.

**Decision (2026-12-26):**  
`whisper validate` refuses a wrong use. A server never does: it leaves out the component, shows what stands inside it, and logs once at its start how many it could not show. A plain form of a component with an inside must have it exactly once on every way through its conditions, and is refused otherwise. A form of a theme that fails gives way to the plain form. Specification: `specs/036-content-components/`, research R4, R6.

**Rationale:**  
- What visitors came for are the words of the author, and they are always there.  
- Taking away a plugin never takes away a page, and putting it back brings the components back without a change of content.  
- Rejected: refusing the commit (one plugin could stop a site from publishing); showing the tag (visitors can do nothing with it).

**Consequences:**  
- A theme's form can still leave out the inside, as a theme decides what a page shows. The guide warns of it.

## 9.148 AD-147 — The Index Has the Plain Form, and a Page the Theme's
**Context:**  
The index has the finished HTML of each item (AD-123). A theme should give components its own look, and can change without the content.

**Decision (2026-12-26):**  
The index stores the HTML with every component in its plain form, and beside it the places of the uses, with their values. When a page is made, those with a template `templates/components/<tag>.html` in the theme are rendered and put at their places, from the inside out. The index is made again when what the plugins declare or a pattern changes, as it is for a change of the configuration. Specification: `specs/036-content-components/`, research R8, R9.

**Rationale:**  
- A site without components does what it did before, and a theme without such templates needs no work for them.  
- Feeds, excerpts, the search, and built-in pages have a form that needs no theme.  
- Rejected: forms of the theme in the index (a change of the theme would make it anew); looking for tags in finished HTML (an author could write what looks like one).

**Consequences:**  
- The index has schema version 14, and is a little larger where components are used.

## 9.149 AD-148 — Patterns Are Files Without an Address
**Context:**  
Some texts stand in many posts, such as an invitation to a newsletter. WordPress has synced patterns for them, which are items in its database.

**Decision (2026-12-26):**  
A pattern is a Markdown file in `content/patterns/`, without front matter, shown with the core's own tag `<use-pattern name="…" />`. It has no address, no status, and no place in lists, and its text is found by the search in the posts that show it. Its links are read from its own folder. Specification: `specs/036-content-components/`, research R7.

**Rationale:**  
- One change reaches every post, and Git shows who made it.  
- The tag looks like a component, so authors learn one form.  
- Rejected: an item with a type of its own (it would have an address to hide); an include with a path (an editor's mistake could reach any file).

**Consequences:**  
- `patterns` cannot be the name of a content type. The change of a pattern makes the index anew.

## 9.150 AD-149 — Content Names Media With a Service by a Name That the Site Chooses
**Context:**  
Content that holds the addresses of a service has to be changed in every file when the service or the account changes. WordPress stores whole addresses in its posts, and moving a site needs a search and replace in the database.

**Decision (2026-12-26):**  
Content writes `library:photos/2026/start.jpg`. The site names each library in `site.toml`, with the plugin that knows its addresses and the values that this plugin asks for, such as an account. A file in `media/` is written as before, by its path. Specification: `specs/037-media-references/`, research R1, R7.

**Rationale:**  
- A change of the service is one change in `site.toml`, and Git shows it.  
- The word tells the author where a medium is, and what no check can find.  
- One provider can serve several libraries with different accounts.  
- Rejected: the plugin's name in content (it changes with the plugin); `media:` (it is the folder in the repository) and `assets:` (these are the theme's); a file with facts for each medium (the service has them already).

**Consequences:**  
- The names of media with a service must stay the same when a site changes the service.  
- The name of a library is an interface for the content that uses it.

## 9.151 AD-150 — A Media Provider Is a Declaration, and Visitors Load From the Service
**Context:**  
Each picture on each page needs an address, often several for different widths. Code of a plugin for each would need a budget, could fail, and could answer differently from moment to moment.

**Decision (2026-12-26):**  
A provider declares in its manifest a form for addresses, such as `https://{account}.photocloud.example/{name}`, with the widths that the service offers. The host makes the addresses. It never calls the service, stores nothing of it, and passes nothing on: browsers load the media directly. The policy must grant `serve-media` with the hosts. A name can hold anything, as it is escaped part by part, and no name can lead to another host. Specification: `specs/037-media-references/`, research R6, R8, R9.

**Rationale:**  
- An address costs a page almost nothing, and is the same every time (constitution XI).  
- An outage of the service touches only its media, not the site.  
- The hosts are known before anything is served, so the owner decides who sees the network addresses of the visitors.  
- Rejected: code for each address; the server as a go-between (it would carry every video); a way to add media through WhisperCMS (services have their own tools for that).

**Consequences:**  
- Services that need signed addresses cannot be used (TD-66), and missing media are not found (R-45).  
- A provider in quarantine goes on, as none of its code runs for an address.  
- If a library cannot be used, pictures are their texts and links their words, until it can.

## 9.152 AD-151 — A Picture Without a Text Makes Content Invalid
**Context:**  
People who do not see a picture depend on its text. In most systems the text can be left out, and often is.

**Decision (2026-12-26):**  
Every picture in content has a text of at most 1,000 characters, or says that it is decorative: `alt=""` in HTML, `decorative = true` in front matter. `![](…)` says neither, and is an error, as are a component that shows a picture without a text, and a file in `media/` that is not there. The site is then not valid, as for every other error in content. A text that is only the name of the file gives a notice. Specification: `specs/037-media-references/`, research R2 to R4.

**Rationale:**  
- WCAG 2.2, criterion 1.1.1, asks for it, and it is cheapest to write when the picture is added.  
- "Decorative" said on purpose can be told from "forgotten".  
- Rejected: only a notice (nobody has to read it); a text made by a program (it does not know why the picture is there).

**Consequences:**  
- Content from before that has pictures without texts must be corrected before it is served again. `whisper validate` names every place.  
- Whether a text is a good one, no check can say. The guide helps with it.

## 9.153 AD-152 — The Size of a Picture Is Read From Its Beginning and Kept in the Index
**Context:**  
Without its width and height, a picture moves the text below it when it has loaded, and a browser cannot choose between variants well. The media of a commit are read from Git, which keeps files compressed.

**Decision (2026-12-26):**  
When the index is made, the first 64 KiB of each local picture that content names are read from Git, or 1 MiB if the size is not in them, and `imagesize` finds the width and height, behind the port `PictureReader`. The turn that a telephone notes in a photo counts. The index keeps them with the size of the file in the record of each item. Specification: `specs/037-media-references/`, research R5, R10.

**Rationale:**  
- Reading the beginning of a file is about as fast for a large one as for a small one.  
- A page needs no more reads than before, and the server keeps nothing more in memory.  
- `imagesize` has one owner, which III.3 of the constitution advises against. It has no dependencies and no `unsafe`, and the user approved it. The alternatives bring 20 crates or about 400 lines of our own.

**Consequences:**  
- The index has schema version 15.  
- A picture over 64 MiB, or one whose size cannot be read, has none, which is no problem of the content.

## 9.154 AD-153 — The Sitemap Is Written When Something Changes, and Stored Finished
**Context:**  
WordPress makes its sitemap at each request. Here code of plugins can decide about each entry, which for 10,000 items takes seconds. Kept in memory, the sitemap would grow with the site.

**Decision (2026-12-27):**  
A thread of the server writes all files when something changed that they depend on: content, configuration, extensions with their settings and grants, or what visitors see at the moment. It looks every half minute, and at once at the start. The finished files are in the content index, behind the port `SitemapStore`, with the key that they were made for. A set is stored whole or not at all. Requests read a file in pieces, and get status 503 until the first set is there. Files of another key are never sent. Specification: `specs/038-sitemaps-discovery/`, research R1 to R3.

**Rationale:**  
- The time of a request does not depend on plugins or on the size of the site.  
- A restart without a change writes nothing and asks no plugin.  
- The files are derived, as the rest of the index, so that nothing new has to be backed up.  
- Rejected: writing at each request; files in memory; a store of its own (IV asks to prefer the one that is there).

**Consequences:**  
- The index has schema version 16.  
- By AD-163, the files are in an index of their own beside that of the content.  
- An item whose moment comes is in the sitemap within a minute, not at once.  
- Each change writes everything again (TD-68).

## 9.155 AD-154 — One Environment Is Public, and Every Other Asks Search Engines to Stay Away
**Context:**  
Copies of a site for trying things out end up in search results, as somebody forgot a setting.

**Decision (2026-12-27):**  
The public environment is the one that `discovery.public_environment` names, or `production`, or the only one. If none is, the site is not valid. In every other one, and everywhere with `search_engines = false`, each answer has `X-Robots-Tag: noindex, nofollow`, and there is no sitemap. `robots.txt` lets crawlers read on, as they would not learn of it otherwise. Specification: `specs/038-sitemaps-discovery/`, research R11.

**Rationale:**  
- A header needs no theme, and works for pictures, feeds, and errors.  
- Rejected: a setting for each environment (it is forgotten just where it matters).

**Consequences:**  
- A site with several environments, none of them called `production`, must name its public one.  
- It protects nothing: the guide says so (R-46 is the opposite mistake).

## 9.156 AD-155 — Extensions Filter the Sitemap Through Typed Events, and the Host Writes the Files
**Context:**  
Plugins for WordPress leave items out by custom fields, and add addresses. They get the finished list, and can break it.

**Decision (2026-12-27):**  
Two events, `sitemap.entries` with up to 20 entries and `sitemap.additions`, go to plugins, and to the theme that shows the site, with the capability `guide-crawlers`. One call takes their answer: numbers to leave out, or addresses to add. The host checks each answer, and adds only what visitors find and the sitemap does not have by itself. If an answer fails, the sitemap is made again without anything of that extension. When a group is too much for one invocation, it is asked about fewer entries. What crawlers may not read is not asked for but declared in the manifest, so that `robots.txt` never waits for code. A link with the relation `canonical` that a plugin proposes takes the place of the one in the page. Specification: `specs/038-sitemaps-discovery/`, research R4, R5, R10.

**Rationale:**  
- An invocation for each entry would start 10,000 instances; all entries at once would not fit into the limits of one.  
- With all decisions of an extension or none, the result does not depend on where it failed.  
- Filters have places of their own in the sandbox, so they never take one from a page.  
- Rejected: a declaration (it cannot read an item); the files as text (an extension could make them invalid).

**Consequences:**  
- A failed filter shows what it would have left out (R-47).  
- Themes have events for the first time, these two and no others. With another theme, what the first one decided is gone, so the guide leaves decisions about content to plugins.

## 9.157 AD-156 — Rules for All Crawlers Are Repeated for Each Named One
**Context:**  
A crawler that finds its own name in `robots.txt` ignores the rules for all (RFC 9309). An owner who adds one rule for one crawler would open everything else to it.

**Decision (2026-12-27):**  
The rules for all, and the server's own addresses, are written again for each crawler with a name. Rules of extensions can only forbid. One that could take away what the owner allows is left out, with a notice, and so is one that shuts out all crawlers. Specification: `specs/038-sitemaps-discovery/`, research R10.

**Rationale:**  
- It is what an owner means by "all".  
- Rejected: to explain the standard in the guide (nobody would read it in time).

**Consequences:**  
- The file grows with each name. The settings have limits, so that it stays below the 500 KiB that every crawler reads.

## 9.158 AD-157 — Plugins Read Published Content Through the Lookups of Themes
**Context:**  
A plugin that describes a page, or decides about the sitemap, needs the item with its text and custom fields. Until now only themes could read content (AD-093).

**Decision (2026-12-27):**  
The capability `read-content` is open to plugins, in handlers before the answer is sent, at endpoints, and in filters. They use the lookups of themes, for the moment of the request. New for both are the item that is shown, and the text of a body without markup, up to 64 KiB. Plugins do not get HTML. Specification: `specs/038-sitemaps-discovery/`, research R6, R7.

**Rationale:**  
- One place decides what visitors see, and a hidden item looks like one that does not exist.  
- A lookup is made only when a plugin asks, so others cost nothing more.  
- Rejected: content in the data of events (every plugin would pay for it).

**Consequences:**  
- A plugin that also calls services can send away all that is published (R-48).  
- Endpoints can answer with content.

## 9.159 AD-158 — An Extension Is Judged by Processor Time, and Not by the Clock
**Context:**  
AD-078 and AD-081 limited time by the clock. On a busy computer the system pauses threads, for 12 to 60 ms in measurements, and that was counted as the extension's own time. Handlers were stopped after 1 to 9 % of the work that they may do, so visitors got pages without what those handlers add, and five of these in a minute put a plugin in quarantine that had done nothing wrong.

**Decision (2026-12-27):**  
The limits of 100 ms for an invocation and 50 ms for the handlers of a request are processor time, as the system measures it for the thread. What waits for a place, for a service, or for the processor uses none. By the clock:

- the handlers of a request that take more than 50 ms go on, and the delay is counted (`whisper.extension.delays`) and is a warning in the log;  
- all plugins that a request calls have 1 s together. What is not done then ends as `overdue`, with a warning, and does not count towards quarantine.

No more invocations run at once than there are processors. Others wait for their turn, up to the same second. Before, 16 took turns on four processors, and the engine's locks, which spin, used up the processor time of who waited for one that was paused.

Work is still counted in units, so that code that never ends is stopped alike everywhere. The clock is looked at first, as processor time is never more than it, so the system is asked for processor time only at the beginning and the end of an invocation, or when the clock is beyond the limit. Specification: `specs/021-extension-sandbox-host/` FR-007, FR-007a, FR-023, and `specs/022-event-bus-phases/` FR-014 to FR-014b.

**Rationale:**  
- Only what an extension does itself can put it in quarantine.  
- Those after a slow handler keep their share, as it can use only its own.  
- Waiting uses no processor time, so that a limit by the clock is still needed; 1 s keeps the constitution's bound on execution time.  
- Rejected: to forgive those that had done less than half of their work (they would still be stopped, and visitors would still miss what they add).

**Consequences:**  
- A page can take longer on a computer that is too busy, instead of missing something. The log says so, without blaming anybody.  
- A thread's processor time is read through `rustix` on macOS and Linux. Windows tells it only in steps of about 16 ms, so there `winsafe` reads the cycles of the thread, which are divided by the most that this computer does in a second. `winsafe` has one owner, which III.3 of the constitution advises against. It has no dependencies, our code needs no `unsafe` with it, and the user approved it.

## 9.160 AD-159 — Adapters Keep What Threads Share; the Core Says How It Changes
**Context:**  
XV.3 of the constitution forbids shared mutable state in `domain` and `application`. An audit of all features on 2026-12-27 found some in `application`: the calls to services that wait, the places for searches and feeds, how often plugins are warned about, and the script of a trial, each behind a lock of its own. No check had noticed.

**Decision (2026-12-27):**  
`application` has two ports for it, and keeps the rules, as plain values and functions:

- `Shared<V>` holds a value that several threads change: `change` applies a function to it, `tell` does so and wakes who waits, and `wait` looks again after each of these. The port `ExtensionStates` names the adapter's type for it, so that all is resolved at compile time.  
- `Places` lets a few in at once, in the order in which they came. How many, and how long one waits, is the plain value `CostlyPlaces` of `application`; commands, which do one thing after the other, use `Alone`.

`adapter-sandbox` implements them as `Locked` and `FairPlaces`, and `testkit` has a fake and a conformance suite for each. The guardrail `source-rules` refuses locks, condition variables, cells, atomics, `static mut`, and `thread_local!` in `src/` of `domain` and `application`. What is filled once and is the same from then on, such as a `OnceLock`, is allowed, as nobody can see it change.

Constitution 6.0.0 says the same: XV.3 allows what is filled once, and its enforcement names the check.

**Rationale:**  
- The rules for calls, breakers, and warnings can be read and tested as functions from a state to the next.  
- A generic port costs nothing when the server runs; `dyn` would have been avoidable, which II.3 forbids.  
- Rejected: to allow such state in the constitution (nothing would then keep the core free of it); a port for each use (four ports with the same three functions).

**Consequences:**  
- `SiteView`, `ServedSite`, and `Outbound` have one more type parameter each.  
- New state that threads share needs an adapter, or one of these two ports.

## 9.161 AD-160 — An Update of the Index Reads Only What Changed, and Gives What a Rebuild Gives
**Context:**  
A running server must take up new content without a restart (feature 39), within seconds for 10,000 posts, and the index must be the one that a rebuild makes (IV, XI). Checking all content for each commit takes 3.3 seconds there, nearly all of it for reading files that did not change.

**Decision (2026-12-27):**  
`application::index::update` reads and checks the files that a commit changes, and those that asked for something that is gone. It takes every other item from the index, applies the rules between all items with the code of a rebuild, and writes the records that differ, through the port `IndexUpdate`, in one commit or not at all. Each record has a *state* in the index: a digest of what it was made from and of what is stored. While the HTML of an item is made, everything that it asks of the site is written down, and says later what depends on what. The digest of the index is that of all states in the order of their keys. Former addresses are kept as they are found, so only new commits are walked. A problem ends the update, with the report that a whole check gives. Specification: `specs/039-live-content-updates/`, research R1 to R5.

**Rationale:**  
- An update and a rebuild share every function that makes a record, so they cannot drift apart; 10,000 random histories compare them after each commit.  
- What an item asks for has one way through the code, so no kind of link can be forgotten.  
- Rejected: a rebuild for each commit (seconds of work each time); a check of all content for each commit (the same); the parsed site in memory (more than an idle server may take).

**Consequences:**  
- The index has schema version 17. TD-24, TD-25, and TD-29 are paid.  
- *Since 2026-12-28 (schema version 19)*: each item is also in the index without its body, in records that lie next to each other. An update and the sitemap read all items but no body, and had to unpack all of them.  
- Each commit compares all items with each other (TD-69).  
- If more than half of the items must be made again, an update is a rebuild.  
- After changes the index has more pieces, which a server merges once it is quiet.

## 9.162 AD-161 — A Request Keeps the State That It Began With
**Context:**  
While a commit is taken up, requests are answered. A page from two commits would be one that nobody published.

**Decision (2026-12-27):**  
`ServedSite` stays unchangeable. `application::live::Live` holds the present one behind the port `Shared` (AD-159). `adapter-http` takes it once, when a request begins, through the trait `Current`, and uses it for all that the request needs. Taking up a commit exchanges the pointer. The old state goes with its last request. What is configured — templates, extensions with their quarantine, services — is the same in both. Specification: `specs/039-live-content-updates/`, research R7.

**Rationale:**  
- That no request waits, and none sees two states, follows from how it is built.  
- Rejected: changing the index under its readers; `arc-swap` (a new dependency, to save a lock that is held for nanoseconds); a second process (feature 40 needs none either, for configuration: AD-167).

**Consequences:**  
- For a moment two states are in memory, which share all but what differs.  
- Menus, widgets, and the numbers of listings are made again by the first request after a change.

## 9.163 AD-162 — A Server Never Asks Its Remote by Itself
**Context:**  
A server has to learn of new commits. Asking the remote on a schedule costs every host traffic for nothing, and a message from outside must not decide what is served (IX).

**Decision (2026-12-27, by the owner of the project):**  
A running server looks only at its own repository, once a minute. The host of the remote may tell it of a push: `POST /_whisper/repository/notice`, off until the operator sets it up, with a secret of at least 32 characters. The proofs are those of GitHub, GitLab, and Forgejo. A notice is digested while it is read, in constant time, kept nowhere, and never parsed. It makes the server fetch from its own remote, and nothing else. After a failure there are six more tries within about an hour. A start does not pull: it asks the remote once, on a thread of its own, and says in the log whether `whisper pull` would bring something. Specification: `specs/039-live-content-updates/`, research R9 to R12.

**Rationale:**  
- What a notice says cannot do harm, as nobody reads it; the commits are verified as always.  
- A start does not depend on the remote, and serves what an operator has seen.  
- Rejected: asking on a schedule; watching the folder for changes (differs on each platform, and misses some); an endpoint of a plugin (plugins get no Git).

**Consequences:**  
- A notice that does not arrive leaves the site old until the next one (R-49).  
- What is pushed is public within seconds (R-50).  
- To serve the newest state of the remote after a restart, somebody runs `whisper pull` first.

**To be changed by feature 92 (decided on 2026-12-29):** a server with notices set up also asks its remote every 15 minutes whether there is something new. One without notices still never asks by itself.

## 9.164 AD-163 — The Sitemap Has an Index of Its Own
**Context:**  
The finished sitemap was stored in the content index (AD-153), in which only one writer can be open. A filter of an extension can take minutes (TD-68), and new content would wait for it.

**Decision (2026-12-27):**  
The files are in a second index in the folder `sitemap/` of the index, behind the same port. Writing that is under way when content changes is given up between two groups of entries, and begins again. This replaces that part of AD-153. Specification: `specs/039-live-content-updates/`, research R6.

**Rationale:**  
- Two writers do not wait for each other.  
- Rejected: stopping a filter in the middle of its work; asking all filters before the writer is opened (memory would grow with the site).

**Consequences:**  
- Both are one derived store with one owner, and are removed together.

## 9.165 AD-164 — Plugins Are Told of the Difference Between Two States, Not of Commits
**Context:**  
Plugins that report new pages, or empty a cache elsewhere, need to know what was published. A commit says which files changed, among them drafts, and not that a scheduled post has come or that a link began to lead somewhere.

**Decision (2026-12-27):**  
A thread compares what visitors found when plugins were told last with what they find now, only through `Visitors`, and sends `content.changed` in parts of at most 50 changes. The event needs the capability `follow-content`. What was told last is one note, the environment, the commit, and the moment, in `ops/told.toml`, written after plugins were told. After a start on another commit, the state of the noted one is built again in the background and compared. The note is authoritative, as it is not in Git, and the first part of the operational store, which `adapter-ops` owns. Specification: `specs/039-live-content-updates/`, research R13 and R14.

**Changed on 2026-12-29:** feature 57 was to take the note over into its engine. It stays a file (AD-175).

**Rationale:**  
- A hidden item can be named only by becoming visible.  
- While a slow plugin works, further commits add up to one difference, and no queue grows.  
- Rejected: an event for each commit; the content in the event (every plugin would pay for it); keeping digests of all items (derivable from Git, and megabytes for each change); a database for one record.

**Consequences:**  
- A plugin can be told twice if a server ends at the wrong moment (R-51).  
- A start after a change builds the former state again (TD-70).  
- Each server of a site tells for itself (AD-174).

## 9.166 AD-165 — Libraries Are Built Without Line Tables for Development and Tests
**Context:**  
The build caches of CI took nearly all of the 10 GB that GitHub allows. Above that it removes the oldest, and a run without them takes more than twice as long.

**Decision (2026-12-27):**  
In the `dev` profile, libraries are built with `debug = false`. Our own crates keep their line tables. Specification: `specs/039-live-content-updates/`, research R16.

**Rationale:**  
- The build files of a crate that uses the index take 942 MB instead of 1,564 MB, and no longer to build.  
- Rejected: a new cache for each change of `Cargo.lock` (each would build everything); libraries without optimization (tests take longer).

**Consequences:**  
- In the backtrace of a panic, the lines of libraries have no line number.

## 9.167 AD-166 — On Linux the Server Has glibc Give Freed Memory Back
**Context:**  
Each update of the index has threads that take about 14 MB and end. The allocator of glibc keeps that for later threads, in several places, so a server that took up hundreds of commits held up to four times what it uses. Only functions of glibc itself change that.

**Decision (2026-12-28):**  
The module `memory` of `whisper` calls `mallopt` once at the beginning of the program, so that blocks from 128 KiB on go back at once, and `malloc_trim` after a start, an update, a tidying, and a writing of the sitemap. It is on the `unsafe` allowlist and does nothing on other systems. Specification: `specs/039-live-content-updates/`, research R20.

**Rationale:**  
- An idle server with HTTPS takes 37 MB instead of 45 MB, and as much after 300 commits.  
- Neither function takes a pointer or touches what the program holds.  
- Rejected: `GLIBC_TUNABLES` (does little for an idle server, and whoever runs one would have to set it); another allocator (a dependency in C, and `mimalloc` took more).

**Consequences:**  
- `whisper` denies `unsafe` where it forbade it, and the allowlist check keeps it to this one module.  
- Miri runs no functions of a C library, so the entry says that it cannot check this one, and `cargo xtask check` names it as unchecked.

## 9.168 AD-167 — Two Instances Live in One Process, and a Swap Exchanges a Pointer
**Context:**  
AD-027 asks for a new instance that takes the traffic over once it is ready. That can be a process, or a value in the one that runs.

**Decision (2026-12-28):**  
The server is one process, which owns ports, connections, the certificate, what is counted for each visitor, and the fetcher. An *instance* is a value: site, theme, plugins, index, and rules, none of which changes but the content. `adapter-http` takes the present one through the trait `Instances` once, when a request begins. A swap makes a second instance, tries it, and exchanges the pointer. The former one ends after its last request, after 10 minutes, or when it would be the third to wait. The thread that looks for commits makes one swap at a time; a newer commit is looked at right after. Specification: `specs/040-blue-green-swaps/`, research R1, R2, R5, R7, and R8.

**Rationale:**  
- Requests on open connections can go to the new instance, which no handover between processes can do.  
- It is the same on all three platforms. Handing over a listening socket needs `unsafe` or a new dependency, and a service manager would see its program end.  
- Rejected: a parent process that passes traffic on (one more process for each request); giving up a swap for a newer commit (a site with frequent commits might never change).

**Consequences:**  
- A crash of the process ends both instances. Extensions cannot cause one, as they run in a sandbox with limits.  
- For a moment the server needs memory for two instances (R-19).  
- Settings of the machine, secrets, and a new version still need a restart.  
- A thread that takes too long cannot be ended from outside. Its result is thrown away, and no other swap begins before it ends.

## 9.169 AD-168 — Each Instance Has an Index Folder of Its Own
**Context:**  
The present instance must stay untouched when the new one fails, and may still read its index minutes after the swap.

**Decision (2026-12-28):**  
`index/` has numbered folders, each a whole index with its sitemap, and the file `present`, which names the one to begin with and is written at the exchange. Whoever uses a folder holds a shared lock on a file in it. One that nobody holds and that is not present is removed: at a start, after a swap, and when the thread that writes the sitemap of a former instance ends, as an extension that it asks may outlast the swap. Specification: `specs/040-blue-green-swaps/`, research R3.

**Rationale:**  
- The system frees locks however a process ends, so nothing has to be cleaned up by who was killed.  
- Nothing open is renamed or removed, which Windows refuses.  
- Rejected: one folder that is rebuilt after a failure; two fixed folders (the next swap would wait for the last visitor of the former instance); links in the place of copies (Windows cannot remove a file while another name of it is mapped).

**Consequences:**  
- During a swap the index is on the disk twice.  
- `whisper rebuild-index` beside a server builds a new folder; the server uses it at its next start.

## 9.170 AD-169 — The Settings That Shape the Index Decide Whether It Is Used On
**Context:**  
The index belonged to the configuration as a whole, so a new title built it from the beginning (TD-37).

**Decision (2026-12-28):**  
An index is used on, by an update as in AD-160, if what shapes it is the same: time zone, taxonomies, types, permalinks, redirects, language, permitted HTML, components, media sources, and the names of authors. It records all of these. Otherwise it is built. Specification: `specs/040-blue-green-swaps/`, research R4.

**Consequences:**  
- A setting that newly shapes the index must be recorded in it. The tests that compare an updated index with a rebuilt one, also over random changes of the configuration, find one that is forgotten.

## 9.171 AD-170 — A New Instance Must Show Sample Pages, Made Without Plugins
**Context:**  
A theme can load without an error and fail at every post.

**Decision (2026-12-28):**  
Before the exchange, the new instance makes the front page, a listing, one item of each type, one archive of each taxonomy, the search, and "not found", through the operation that requests use, and without plugins. If its theme fails at one that the present instance shows, the swap has failed. Specification: `specs/040-blue-green-swaps/`, research R6.

**Rationale:**  
- A page is shown without what a failing plugin adds, so plugins cannot make one fail. Running them would count visits and could call services.  
- What was broken before is no reason to keep everything else out.

**Consequences:**  
- A fault on one particular page is not found (R-53).

## 9.172 AD-171 — Another Host Comes Into Force Only if the Certificate in Use Is for It
**Context:**  
An owner who changes the host of a site before there is a certificate for it would lose the site under both names.

**Decision (2026-12-28):**  
If the server encrypts by itself, a swap to another host fails while the certificate in use is not for it, and is tried again as after a passing failure. One's own certificate is read again for the hosts of the site that is present. An automatic one is obtained for the hosts of the start. Specification: `specs/040-blue-green-swaps/`, research R10.

**Consequences:**  
- With an automatic certificate, another host needs a restart (TD-72).

## 9.173 AD-172 — A Start Whose Newest Commit Cannot Be Served Serves the Last One That Was
**Context:**  
A mistake that a running server leaves out would be an outage at the next reboot.

**Decision (the user's, 2026-12-28):**  
`ops/served.toml` notes the environment and the commit that are served, after a start, a swap, and each taken up commit. If the newest commit cannot be served for a reason that lies in it, a start serves the noted one, if that is of the same environment and lies between the trusted commit and the verified head of the branch. It compares the two as a swap does. For a reason that can pass, it fails as before. `adapter-ops` implements the port `ServedStore`; the note stays a file of its own server (AD-175). Specification: `specs/040-blue-green-swaps/`, research R13.

**Rationale:**  
- It opens no way to a state that nobody verified, nor to one that was not served.  
- The commit cannot be derived from Git, so it may not be in the index (IV). What plugins were told lags behind, so it needs a note of its own.

**Consequences:**  
- A server that starts is no proof that the newest commit works. The start, the log, and a metric say when it does not (R-52).  
- An extension that a broken commit was to remove stays in force. A commit that only withdraws something is not broken by that (AD-173).

## 9.174 AD-173 — Withdrawing a Right Always Takes Effect
**Context:**  
A swap fails if an extension is refused that the present instance has. So a right that an extension cannot be without could not be taken away.

**Decision (the user's, 2026-12-28):**  
If the new policy would refuse the package that the present instance runs, as it does not trust its key any more or does not grant a right that it needs, the extension is withdrawn: the swap goes ahead without it and without what cannot be loaded without it, and the log warns. Without the theme, visitors get the built-in pages, and no sample pages are compared. A start judges the same way against the commit that was served last. Every other refusal is a fault, and the swap fails. Specification: `specs/040-blue-green-swaps/`, FR-028, research R15.

**Rationale:**  
- Whoever withdraws a right does it for safety, so it must not wait for the extension to agree.  
- The question is asked of the package that runs, not of the new one. A new version that wants more than was granted is a fault, as nobody took anything away.

**Consequences:**  
- A right of the theme that is withdrawn by mistake changes how the site looks at once. A commit that grants it again brings the theme back.

## 9.175 AD-174 — Scaling Out Is the Operator's Concern
**Context:**  
AD-033 had one primary instance for each site, to which others forward, and from which they replicate. It needs trust between servers, queues, replicas, and a way to pass the role on, all before the first store exists. A review of the architecture on 2026-12-29 asked whether that is ours to do.

**Decision (the user's, 2026-12-29):**  
WhisperCMS says nothing about how many servers a site has, where their data is, or which of them run scheduled events and agents. It has no primary server, forwards nothing between servers, and replicates nothing. Engines stay embedded (IV.5), and operators who scale the operational store do so with tools beside the program. This replaces AD-033 and rule IV.8 of the constitution of version 6.

**Rationale:**  
- If scaling out is the operator's concern, it has to be wholly theirs. A rule such as "only one server accepts submissions" would decide for them.  
- For an engine such as SQLite, there are enough programs that replicate and back up without a change of the application.  
- Rejected: a setting that turns events and agents off on a server; engines that are a service of their own.

**Consequences:**  
- By itself, each server emits its own events and runs its own agents. Plugins to which that matters have to coordinate, for example through the operational store, if the operator has scaled it. The guide says so (feature 65).  
- **Added on 2026-12-30:** since AD-179, nothing that visitors send reaches Git, and so other servers. Behind two servers, a comment that was sent to one does not appear on the other. A site with data of plugins therefore runs on one server, unless its operator shares the store with a tool that lets every server write; most tools for SQLite let one. The guide says so plainly (features 57 and 65). An engine that is a service of its own (IV.5) is looked at again only if somebody needs it.  
- How a machine is divided between servers is the operator's concern too, with systemd or containers. A limit gets a setting only if a measurement shows that one is missing (feature 87).

## 9.176 AD-175 — Data of One Server Is Never Kept in a Store of the Site
**Context:**  
`ops/told.toml` and `ops/served.toml` were to move into the engine of feature 57 (AD-164, AD-172). They say what *this* server told its plugins and served last. In a store that several servers share, they would overwrite each other's, and a start could come back to a commit that another server had served.

**Decision (the user's, 2026-12-29):**  
Authoritative data belongs to the site, in one environment, or to one server, and a store has only one sort ([7](07_deployment_view.md#all-stored-data-and-to-whom-it-belongs)). The two notes stay files for good. The operational store of the site does not open for another environment than its own.

**Rationale:**  
- A small file that is replaced whole does all that one record needs.  
- Rejected: a permanent ID for each server, by which a shared store could keep the notes apart. Nothing else needs one yet.

**Consequences:**  
- `adapter-ops` has two sorts of storage. Backups of a server include `ops/` beside those of the store.

## 9.177 AD-176 — Git Says Whether a Change Proposal Was Applied, and the Review Branch Is Cleared
**Replaced by AD-178 on 2026-12-29.** Nothing of it was built. It is kept for its reasons.

**Context:**  
An approved change is written in Git and in the operational store, which cannot be done in one step. A crash in between could apply it twice, or leave it waiting though it is published. Besides, a comment that waits for approval is on the review branch, and visitors can write anything into it, so rejected text with personal details would stay in Git for good.

**Decision (the user's, 2026-12-29):**  
The commit of an applied change carries the ID of its proposal, and after a crash the server looks there before it tries again. Each step is recorded before and after it; committed and pushed are separate states. What no longer applies as it was approved goes back to a person. Permission is checked again when the change is applied. The review branch is cleared regularly of what is decided. Features 58 and 59 build it.

**Rationale:**  
- Only the commit makes a change real, so it is the one place to ask.  
- The review branch is never served and the audit log keeps the decisions, so clearing it takes nothing from the site.  
- Rejected: leaving the text on the branch and saying so in the guide; only a reference on the branch, as administrators could not read what they decide on.

**Consequences:**  
- Copies of the review branch that were pulled before keep the text until they are cleared too.  
- Approved text stays in Git, as other content does, and the privacy guide says so (feature 64).

## 9.178 AD-177 — What Leaves the Server Needs the Rights of That Moment, From an Instance That Serves
**Context:**  
Plugins of a new instance are told `system.started` before it is certain that it will serve the site, and can call services at once. The old instance keeps the rights that it was made with while it finishes its requests, for up to 10 minutes, though AD-173 has a withdrawn right take effect always.

**Decision (the user's, 2026-12-29):**  
Before anything leaves the server or is saved, the rights in force at that moment are checked, not those from when the work began. What plugins of a new instance hand over waits until it serves the site, and is dropped if it never does. The old instance gets a short time to finish calls that wait and are still allowed. Feature 82 builds this for calls to services; features 57 to 64, 83, and 103 keep to it for changes and saved calls.

**Rationale:**  
- Calls wait in a queue anyway, and their time counts from the first attempt, so plugins notice nothing.  
- Rejected: a second event for the moment when an instance begins to serve, which would change the SDK and every plugin that calls something at its start.

**Consequences:**  
- The promise is that nothing goes out from an instance that never served, not that it goes out exactly once: a restart, or another server, tells plugins of a start again.  
- Pages that were already asked for are finished with the old rights. A call that was sent cannot be taken back.

## 9.179 AD-178 — The Server Creates Only Operational Data
**Context:**  
Until now, whatever extensions wanted to change on a server became a change proposal, which policy or an administrator decided, and which the server then committed to Git (AD-018, AD-026, AD-028, AD-176). For that, a server exposed to the internet needs the right to write to the repository, a branch for reviews, and a way to keep Git and its store in step.

**Decision (the user's, 2026-12-29):**  
A server never creates or changes anything that makes up the site, and never writes to the Git remote.
- **On a server**, extensions, agents included, change only operational data of their own. What they do by themselves is an **automation**, which they declare and an administrator approves in the signed policy. There is always an approval, of the single step or of the automation.
- **In an admin client**, extensions and agents prepare changes. The administrator commits them to a branch, which is then merged.
- **A program outside**, such as a CI job or an AI tool, publishes through Git, with a key and an identity of its own and a role in the policy.

This replaces AD-026, AD-028, and AD-176, and the part of AD-018 about results of agents. Features 53, 58, 60, 95, and 105 build it; feature 59 is dropped.

**Rationale:**  
- A server that was broken into cannot change the site, as it has neither a key to sign with nor the right to write.  
- Everything in Git has one sort of origin: a commit that somebody signed, whom the policy allows it.  
- The review branch, the matching of store and Git after a crash, and text of visitors in Git all go.  
- Rejected: servers that commit what an automation was approved for, as then a server creates content.

**Consequences:**  
- A plugin on a server cannot write a post. It can show its own data as a page, if it was granted that (feature 103), or the work is done outside and goes through Git.  
- Agents work in admin clients first. This settles where they run.  
- The actions `proposal.*` in the policy's catalog have no use, and feature 58 takes them out.

## 9.180 AD-179 — Comments Are a Matter of Plugins
**Context:**  
Comments were planned for the core, with approved text in Git. There are services for comments, and many ways to handle them. Text of visitors in Git cannot be erased without rewriting history.

**Decision (the user's, 2026-12-29):**  
The core has no comments. WhisperCMS provides a comments plugin of its own that does what WordPress does, signed and offered by the project, but not installed unasked (feature 62). It uses only what every plugin can use: data of its own in the operational store (60), forms (61), and the online area (63). Nothing that visitors send enters Git. The operational store holds the data of all extensions, isolated from each other, so there is no separate store for them.

**Rationale:**  
- A site takes the plugin, a service, or nothing.  
- Whatever our own plugin needs, others can use as well, and it shows whether that is enough.  
- What a person sent is in one place, so one command can export or erase it across all plugins (feature 64).

**Consequences:**  
- What the host offers to plugins has to be enough for a whole moderation before the launch.  
- If the operational store is lost, comments are lost with it, so backups matter more (R-15).  
- Backups keep what was erased until they expire, and the guide says so.

## 9.181 AD-180 — Data of Plugins Is Administered Online, the Core Never
**Context:**  
Administration is local-first, and there is no remote admin API (AD-006). Comments and form entries arise on the server, though, never enter Git, and somebody has to work with them, also from a phone.

**Decision (the user's, 2026-12-29):**  
A server can offer an **online area** in which people work with the data that plugins keep there. It is off by default, encrypted, and reached only under a host name of its own. The settings of a plugin can be seen there and not changed: they go through Git as before. The core signs people in with passkeys, whose public half is in the policy, and checks each action against the policy. How the area looks is decided by a **management theme**, which is not the site's theme; WhisperCMS provides one, which a child theme can adapt. Plugins bring their screens in a plain form, as with components.

**Rationale:**  
- What can change the site stays out of reach of the network.  
- A passkey is no secret that a server could lose, and the policy stays the only place that says who may do what.  
- Themes do online what they do anyway, so there is no second way to draw pages.  
- Under a host name of its own, script on the site cannot reach the area.  
- Rejected: the data of servers in admin clients, which needs a channel between them; screens that each plugin draws alone.

**Consequences:**  
- A server with the area on has a sign-in that can be attacked. It needs limits, an audit log, and tests of its own (R-54).  
- The forms, the management theme, and the plain form of screens become part of what the host offers to extensions.

## 9.182 AD-181 — The Interface of the Admin Client Is Chosen by Trial, for Each System
**Context:**  
The admin client is for six systems. Which technology shows it was open, and documentation does not tell what goes wrong in daily use. Stores for phones may refuse apps that run extensions.

**Decision (the user's, 2026-12-29):**  
- Requirements first, then reports of real faults, then the same small piece on the real core, tried on real devices. Each system needs a good solution, not necessarily the same one, so native interfaces and mixes count in full. macOS, Windows, and Linux are decided before feature 42, in feature 100, and phones before feature 43.  
- As much as possible is in the shared core, and one list of expected behaviors is tested against every interface. An interface may be in another language than Rust.  
- Running extensions is a part of its own. The app works without it, and CI checks that. The preview is strictly separate from the administration.  
- Phones and tablets follow after the first public launch. Shared code is built for them all along, and screens are designed for small sizes from the start.  
- The app creates its signing key, and pushes over HTTPS itself, with an installed `git` in reserve on desktop systems.

**Rationale:**  
- People administer with this tool every day, so the limits of one technology on one system are no small matter.  
- Extensions run as they do in a browser, and do not change what the app is for. If a store refuses them all the same, only the preview moves to a preview server.  
- Rejected: deciding from documentation; a web server on the machine for administration; one technology for all as a requirement.

**Consequences:**  
- There may be several interfaces to maintain, which is why so much belongs in the core.  
- Until phones follow, a phone can be used for the online area only (AD-180).

## 9.183 AD-182 — Every Item Has an ID, Which Is Its Path Unless the File Names Another
**Context:**  
Items are known by the path of their file (feature 31, research R4). If a file is renamed and edited in one commit, redirects, entries of feeds, and what plugins keep about it lose track.

**Decision (the user's, 2026-12-29):**  
Every item always has an ID. By default it is the path of its file, and the file can name another. Redirects, feeds, revisions, and data of plugins follow the ID. The same ID twice is an error. Tools of WhisperCMS that rename a file write the old ID into it. Feature 97 builds it, before the admin client.

**Rationale:**  
- Nobody has to write or invent an ID, and nothing has to be added to files that exist.  
- Rejected: IDs only for those who want them; random ones in every file.

**Consequences:**  
- Who renames a file by hand and wants to keep its history names the old path in it.

## 9.184 AD-183 — A Site Can Accept Merges Made by a Hosting Service
**Context:**  
A merge made with the button of a hosting service is signed by the service, whose key belongs to no admin, so servers refuse it (TD-21).

**Decision (the user's, 2026-12-29):**  
A site can turn on that such merges are accepted, if every commit in them is signed and allowed, they change only content and media, and each file comes unchanged from one of the two sides. The signature of the service counts for nothing. Feature 101 builds it.

**Rationale:**  
- Everything in such a merge was signed by somebody who may change it, and the merge adds nothing.  
- Rejected: trusting the key of the service, with which it could sign anything.

**Consequences:**  
- Whoever may merge at the service decides when signed content goes live, and which of two signed versions of a file is taken. The guide says so.  
- Edits made on the service's website and squashed commits stay refused, as does every such merge that changes settings, extensions, or the policy.

## 9.185 AD-184 — From 1.0 On, the Host Interface Only Grows
**Context:**  
An extension names the versions of the host interface that it works with, and is not loaded outside of them. The host offers exactly one version. With the next breaking one, every extension made before would stop at once, and a site whose theme is among them would show the built-in pages. In WordPress, old plugins usually go on for many years, so people who come from there expect the same.

**Decision (the user's, 2026-12-29):**  
- In the test version (feature 116) and during the preview (feature 106) the interface may break, and each break is announced.  
- With the first public launch it becomes 1.0 (feature 110). From then on it only grows: outdated parts keep working, and the build tells authors what to use in their place.  
- A breaking version is a rare exception, for what cannot be made safe or cannot work in another way, and never for tidying. The version before it is then supported for at least 24 months, unless keeping it would put sites at risk.  
- Packages built for 1.0 are loaded and run in every later version, as a merge gate.  
- Formats of settings: a program also reads the one before its own (feature 77). Data of plugins carries a version, and both versions of a plugin can read it during a swap (feature 60).  
- Both SDKs are published with the preview, with version tags (feature 106, AD-090).

**Rationale:**  
- Whoever fears an update does not update, and stays with known holes.  
- Extensions use a small, defined interface and cannot reach into the core, so the promise can be kept.  
- An extension that does not fit is still not loaded, with the reason, and never crashes the site.  
- Rejected: support for a fixed time only, such as 12 months, after which working plugins stop; loading an extension outside its range and hoping.

**Consequences:**  
- A mistake in 1.0 stays for long. The preview is the time to find it.  
- After a breaking version, two versions of the interface are kept and tested side by side. Nothing is built for that before it is needed.

## 9.186 AD-185 — Frameworks Run in the Browser, and Templates Make the Page
**Context:**  
Theme authors know HTMX, Svelte, and similar frameworks. Their scripts can be assets of a theme already, but themes and plugins see only nine request headers and set only listed ones in answers, and frameworks have headers of their own. Svelte renders on a server with JavaScript, which the sandbox does not have.

**Decision (2026-12-29, by the owner of the project):**  
A template makes every page, and a framework adds to it in the browser. The headers of a framework need a permission (AD-186). Feature 114 builds it. Feature 89 refuses values in attributes that HTMX runs as code.

**Rationale:**  
- A page can be read without scripts, by people and by search engines.  
- Rejected: a JavaScript engine on the server; a framework as part of WhisperCMS; permitting `eval` in pages.

**Consequences:**  
- Themes cannot render Svelte components on the server, and SvelteKit sites that need a server do not work as themes.  
- A new framework needs no new version of WhisperCMS, only grants.

## 9.187 AD-186 — Headers Need a Permission, but for Safe Standard Ones
**Context:**  
What extensions see and set of headers is in fixed lists of the program. A framework or a service with headers of its own does not work until a new version. Themes get the listed ones without anybody's grant, and endpoints get what they declare.

**Decision (2026-12-29, by the owner of the project):**  
Standard headers that are known to be safe need no permission. An extension requests in its manifest any other header that it wants to receive or to set, and the site's policy grants or denies it by name. This holds for themes, plugins, and endpoints. The visitor's address has a permission of its own, and WhisperCMS supplies it. Cookies are granted one by one, by name, to read or to set. Never granted is what would let an extension act as the visitor or break the answer: to receive sign-in details and proofs, the sign-in cookie of the online area among them, and to set what the server itself answers for. Feature 115 builds it.

**Rationale:**  
- One rule for all that an extension can reach, and an administrator sees in a signed commit each header that needs a decision, and no others.  
- What nobody requested and granted stays hidden, also a header that a proxy adds and nobody thought of.  
- The address is personal data, but nobody can act as the visitor with it, so the administrator can decide. Only the server knows which proxy it trusts, and anybody can forge a header that names an address.  
- The header `Cookie` holds all cookies of a site at once, a sign-in next to a choice of colours, so it is granted only cookie by cookie.  
- Rejected: never giving cookies and addresses (as AD-083 has it: more than its reason asks for); a permission for safe standard headers too (grants that say nothing hide those that matter); fixed lists alone (each new header needs a new version); families of known frameworks (the same, and more than an extension needs); all headers but forbidden ones, without a grant (a new one would pass unseen).

**Consequences:**  
- Extensions that read `referer` or `user-agent`, which say something about a visitor, must request them, and so must endpoints any header that is not a safe one. This comes before the first version for people outside (feature 116), when nothing is promised yet (AD-184).  
- An administrator can grant a header that says more about visitors than it seems (R-27). What it tells is said before the grant.  
- Pages that depend on a cookie or an address are not kept in shared caches, and are slower for it.  
- A named cookie can still be the sign-in of another program on the same domain. The administrator is told so before the grant.  
- A new header that carries a credential must be added to those that can never be granted. Until then, the request and the grant are what guard it.

## 9.188 AD-187 — The Required Checks of `main` Have No Bypass
**Context:**  
One ruleset of GitHub held all rules for `main`, and only administrators could merge, by bypassing it as a whole. That skipped the six required checks too, so nothing but care kept a commit off `main` that had not passed them.

**Decision (2026-12-30, by the owner of the project):**  
Two rulesets protect `main`. "required checks" holds the six checks and has no bypass, for nobody. "protect main" holds the rest, such as the approval of a pull request, and administrators can still bypass it.

**Rationale:**  
- The checks are how the constitution is enforced, so they must not depend on somebody's care.  
- With one maintainer there is often nobody to approve, so that rule still needs its bypass.  
- Rejected: no bypass at all (nothing could be merged by one person); no approval at all (others with write access could merge alone).

**Consequences:**  
- If GitHub Actions is out of order, nothing can be merged until it works again. An administrator can change the ruleset, which is a step of its own and recorded by GitHub.  
- `cargo xtask required-checks` works on the ruleset "required checks".

## 9.189 AD-188 — Where Browsers Can Read a Place in Two Ways, Both Must Give the Same
**Context:**  
The guard (AD-085) read HTML as if its rules were the same everywhere. Inside `<svg>`, `<math>`, `<select>`, and `<frameset>` they are not: whether CDATA exists, and whether the content of `<title>`, `<style>`, or `<script>` is text or is read as tags, depends on every element around it, and browsers changed these rules in 2025. A review and our own search found templates in which a browser ran a value that the guard had taken for text.

**Decision (2026-12-30):**  
In these parts the guard accepts only what is the same in both readings. After CDATA, after such an element with `/>`, and after a `<` in its content, every later value is refused, and the problem names the line of the cause. The part ends with its end tag only if no browser can ignore that tag. The same principle holds for a name that depends on a branch, for `super()` and nested blocks, which must have the place that they were checked for, and for an address of several parts: a value that begins one is followed by no `:`, and one after a scheme that is not permitted is refused. A value is refused in attributes that HTMX runs, and checked as an address in those that hold one. Specification: `specs/089-page-feed-repairs/`, research R1 to R7.

**Rationale:**  
- It is sound without knowing which way a browser takes, so it holds for older and newer ones.  
- Icons, charts, and formulas as programs write them have the same meaning in both, and stay as they are.  
- Rejected: following the standard with a stack of elements and all its exceptions (much code in which each mistake is a gap, and wrong for older browsers); the tree builder of `html5ever` in the guard (it reads pages, not templates with branches); no values in drawings at all (icons with a title from the site are common); checking each finished page (costs time for every visitor).

**Consequences:**  
- Some themes that worked before are refused, with the line and what to write instead.  
- Rough random templates, made of pieces that are dangerous together, are read back by the tree builder of `html5ever` in the tests: 10,000 in each run, and 100,000 in the functional test in a release build.  
- The attributes of frameworks other than HTMX are not known (R-28).  
- Values in `hx-vals` as JSON are refused, too (TD-79).

## 9.190 AD-189 — A Content Index Belongs to the Version That Built It
**Context:**  
The index stores the final HTML of each item (AD-123), so a repair of cleaning reached a site only if somebody also raised the schema version of the index. If that was forgotten, old pages stayed as they were.

**Decision (2026-12-30):**  
The build record names the version of WhisperCMS that wrote it. An index of another version is neither used nor brought up to date. A start builds it again, once, before visitors are answered, and says why. Commands that only read the index refuse it, and name both versions.

**Rationale:**  
- Nobody has to remember anything.  
- Rejected: a digest of the program (it differs for each build and platform); only when cleaning changed (somebody has to judge that, which is how it was).

**Consequences:**  
- The first start after each update takes as long as a rebuild.  
- While a version is developed, its number stays, so a change of what is rendered still needs a new schema version. The test over the HTML of the published Markdown examples says so (AD-123).

## 9.191 AD-190 — Clock Time Is Measured on One Small Server, After Every Merge
**Context:**  
The time bounds of the specifications were checked before every merge, on GitHub's machines. These differ from each other and are shared, so tests failed now and then without a fault in the change, and a red check had stopped meaning something. Tests also got code against that noise, which made them harder to trust. And visitors on the same computer as the server took its processors from it.

**Decision (2026-12-31):**  
There are three types of tests (constitution, *Types of tests*). Functional and performance tests do not depend on the speed of the machine, and are required before a merge. Reference tests check clock time, on the reference machine: a small virtual server of the kind that most sites run on. They run after every merge. The visitors are on another computer, GitHub's or the contributor's, and a time is from the last packet of a request to the first of its answer, at the server's own connection. What fails is kept in one issue, and nothing is released while it is open. Tests have no code against noise. One of them serves a complete site with ten plugins at 600 requests a second, and reports the memory.

**Rationale:**  
- A red check of a pull request means a fault again.  
- A bound that holds on a small server holds for most operators.  
- Only code that an administrator let in runs on the server: from GitHub that of `main`, and otherwise what an administrator runs there from their own computer.  
- Rejected: a required check on the server for each pull request (anybody can propose code, so each run would need an approval, and a server that is down would stop all work); a runner of GitHub on the server (a pull request can change the workflow that decides what it runs); larger bounds on GitHub's machines (they would hide real slowdowns); visitors on the server (they took its processors from it).

**Consequences:**  
- A slowdown is found after the merge, and is repaired before the next release (TD-32).  
- Times to the first packet say nothing of how long the whole of a large answer takes on its way.  
- Fifty visitors who are far away ask less often in all than fifty on the server did.  
- The server costs a monthly fee, and an administrator sets it up by hand (`docs/contributing/engineering-standards.md`).

## 9.192 AD-191 — The Secrets Key Is in One Kind of File on Every System
**Context:**  
The protection key of the secrets store (AD-047) was in the Keychain, the Credential Manager, or the Secret Service by default. These are four libraries with four kinds of errors. Servers have none of them, so the default did not work where it matters most. Entries were named after the path of the site, so a moved site lost its key. CI needed a desktop session on Linux, and a known weakness came in with a library for it (RUSTSEC-2026-0752). Android had no source at all.

**Decision (2027-01-01):**  
WhisperCMS makes the key with the first secret, in a file of the user's data folder, `<ID>.key`, that only its owner can use, and says where it is. Each store has a random ID of 16 bytes in its head, authenticated with the rest (format version 2; version 1 is still read). An operator can name a key file or use the variable instead. Everything that chooses, makes, or changes a key holds the store's lock. A re-key writes the new key beside the old one (`<ID>.pending`), seals the store, and renames the key; every later use tries the pending key too, and finishes what was begun. On macOS and Linux, a key file is refused unless it is the user's own and nobody else's, or belongs to `root` and its group can at most read it. On Windows, `icacls` and `whoami` of the system set and read the rights, and others who can read give a warning. There is no passphrase. Specification: `specs/088-one-key-file/research.md` R1 to R10.

**Rationale:**  
- What a credential store adds on a desktop, the protection while the user is logged out, disk encryption and the system's login give as well. On a server it adds nothing.  
- The server's processes need the key without a person, so a passphrase would have to be stored beside it.  
- A file is what operators can back up, mount, and explain, and the tests are the same on every system.  
- Kubernetes gives a program that is not `root` a secret only as a file of `root` that its group can read.  
- Rejected: the credential stores as a second choice (all their costs stay); a key beside the store (each copy of the site would carry it); a name from the path of the site (it changes); a command that moves old stores (nothing was released); `unsafe` calls for the rights on Windows.

**Consequences:**  
- Whoever can read the user's files can read the key. It does not protect a server that was taken over; features 85 and 87 limit what such a process can give away.  
- Another user of the same computer has another folder, so commands run as the user of the server.  
- Early stores whose key was in a credential store are entered again.  
- On Windows, two programs of the system are needed (TD-80).
