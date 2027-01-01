# 10 Quality Requirements
## 10.1 Overview
**Summary:**  
WhisperCMS quality requirements are derived from its four immutable priorities:

1. **Safety** — protect integrity, access, and data.  
2. **Performance** — ensure predictable responsiveness and efficiency.  
3. **User Experience (UX)** — provide clarity and confidence for non-technical users.  
4. **Developer Experience (DX)** — make extension and maintenance predictable and pleasant.

No quality target may be achieved at the expense of a higher-priority goal.

## 10.2 Quality Tree
```
Quality
├── Safety
│    ├── Security Isolation
│    ├── Memory Safety
│    ├── Agent and Model Containment
│    ├── Data Integrity
│    ├── Policy Enforcement
│    ├── Privacy
│    └── Auditability
├── Performance
│    ├── Startup Time
│    ├── Request Latency
│    ├── Model-Free Request Path
│    ├── Memory Efficiency
│    └── Throughput under Load
├── User Experience
│    ├── Predictable Workflows
│    ├── Responsiveness
│    ├── Error Transparency
│    ├── Accessibility
│    ├── Admin Localization
│    └── Local-First Operation
├── Developer Experience
├── Extensibility
├── Testability
├── Observability
├── Portability
└── Maintainability
```

## 10.3 Quality Goals and Metrics

| Priority | Quality Goal | Metric / Target | Verification Method |
| -------- | ------------ | --------------- | ------------------- |
| **Safety** | Prevent privilege escalation from extensions. | 100 % of plugin actions executed inside sandbox; 0 privilege violations in penetration tests. | Static audit of sandbox policies + fuzz testing. |
|  | Ensure content integrity. | All writes represented as signed Git commits; SHA validation per commit; 100 % of served commits signed by a signer authorized for the paths they change. | Git integrity and signer checks at startup and on every pull. |
|  | Load only authentic extensions. | 0 unsigned or mismatched extension packages loaded. | Signature verification on install and every load + negative tests. |
|  | Maintain deterministic startup. | Identical checksum of configuration → identical runtime state; a configuration change is never applied to a running instance. After 1,000 random sequences of commits a running server answers as one that is started on the last of them. | Integration tests with hash verification + blue-green update tests (`random_swaps_functional`). |
|  | Keep model interaction out of the request/response cycle. | 0 model requests from the core and from handlers of page requests; 100 % of such attempts denied. | Invariant tests + audit of model gateway traces. |
|  | Contain agent actions. | 100 % of agent-originated changes to content or configuration are committed by an administrator; on a server, agents change only operational data that an approved automation names. | Integration tests + Git history and audit-log review. |
|  | Run only approved automations. | 0 automations run that are not declared and approved; a server has no way to write to Git. | Policy-engine tests + a test that a server's repository port has no push. |
|  | Keep visitor personal data out of Git. | 0 items of what visitors send, and of visitor personal data, in Git; erasure is complete in the store and names how long backups keep the data. | Check that rejects visitor personal data in committed content + erasure tests. |
|  | Keep derived data recoverable. | A `rebuild-index` from Git matches the incrementally maintained content index. | CI equivalence test. |
|  | Protect irreplaceable operational data. | Operational store backed up; every restore procedure tested. | Scheduled restore tests. |
|  | Preserve memory safety. | 0 `unsafe` outside allowlisted crates; every allowlisted use documented and Miri-tested. | Workspace lints + `unsafe` allowlist check + Miri in CI. |
| **Performance** | Keep server startup under 1 second for medium sites (< 1 000 posts). | Benchmark at 2 GHz 4-core baseline. | Continuous benchmarking pipeline. |
|  | Maintain p95 request latency < 50 ms. | With a local content index. | Load testing with synthetic traffic. |
|  | Isolate request latency from agent work. | p95 request latency stays < 50 ms while agent tasks run or the model endpoint is unavailable. | Load testing with concurrent agent tasks and a failing model endpoint. |
|  | Zero-cost optional features. | Disabled modules increase runtime memory < 2 %. | Memory profiling before releases. |
| **UX** | Enable fully offline administration. | All operations functional without network except Git sync. | QA scenarios on airplane-mode systems. |
|  | Administer and author on every supported platform. | Admin client passes the same acceptance suite on macOS, Windows, Linux, Android, iOS, and iPadOS. | CI platform matrix with devices, emulators, or simulators. |
|  | Ensure error transparency. | 100 % of recoverable errors produce actionable messages. | Manual and automated UI tests. |
|  | Keep model access under administrator control. | 100 % of model capabilities granted only after explicit confirmation. | Automated UI tests + manifest audit. |
|  | Make administration accessible. | Admin clients and the default theme meet WCAG 2.2 AA. | Automated accessibility checks + manual audit with assistive technologies. |
|  | Localize administration. | Admin client UI fully localizable, including right-to-left layouts (feature 44); extension SDK offers translatable strings (feature 53). Multilingual content remains out of core scope. | Automated UI tests in a right-to-left locale + pseudo-localization. |
| **DX** | Provide type-safe extension API. | 0 runtime panics caused by plugin API misuse. | Compile-time checks in both SDKs (misuse is a compile error or a typed result) + integration tests of built plugins. |
|  | Support fast feedback loop. | `cargo test` completes in < 60 s on dev hardware. | CI metrics. |
|  | Verify every line through contracts. | 100 % line, region, and function coverage reached only through contract tests; no exclusions. | Merged CI coverage across the platform matrix + scheduled mutation testing. |
|  | Keep code idiomatic and total. | 0 Clippy findings under `all` and `pedantic`; 0 `unwrap`/`expect`/`panic!` in non-test code. | Workspace lint table in CI. |
|  | Keep the server portable. | Server builds and passes its test suite on macOS, Windows, and Linux. | CI platform matrix. |
|  | Make agent work traceable. | 100 % of agent tasks record trigger, model interactions, changes, and outcome. | Integration tests on agent traces. |

## 10.4 Quality Scenarios
Scenarios about the admin client, agents, models, automations, and what visitors send are for planned parts ([5.1](05_building_block_view.md#planned-parts)), and are met with their features.

### 10.4.1 Safety Scenarios
| ID | Scenario | Response / Mechanism |
| --- | -------- | -------------------- |
| **S-01** | Malicious plugin attempts to leave its sandbox. | No module has a way to files, the network, or other memory; a use of a capability that is not granted is denied and logged; the site continues serving requests (AD-077, AD-079). Tests with modules made to break out on every platform, and a million random ones in the functional test. |
| **S-02** | Admin modifies core settings incorrectly. | `whisper validate` reports every mistake with its line. If such a commit reaches a server anyway, it does not start on it, and exits with status 78 before it listens. A commit whose signer may not change the settings is never served. |
| **S-03** | A request with a missing, repeated, or malformed header, a method that is not offered, or too large an address, head, or body reaches the server. | The ingress controller refuses it with its own status before anything is looked up for it: the contract tests' fake site is asked for nothing (AD-068). |
| **S-04** | Unauthorized theme attempts privileged API. | It has only the functions of the capabilities that its manifest requests and the policy grants. Any other call is denied, counted in `whisper.extension.denials`, and logged (AD-079). |
| **S-05** | Request-path handler attempts a model request. | Model gateway is not available on the request path; request denied and logged; response completes without model interaction. |
| **S-06** | Agent requests a model without a granted model capability. | Model gateway denies the request; incident recorded; no credentials exposed. |
| **S-07** | Model output leads an agent to propose a change outside its extension's capabilities. | Model output treated as untrusted; core refuses the change on schema, capability, and policy checks; nothing is kept; failure logged. |
| **S-08** | An agent attempts to approve its own automation or widen its permissions. | Denied: approvals are in the signed policy, which no extension can change; incident recorded. |
| **S-09** | A new version of a plugin declares more in an automation than was approved. | What was approved goes on; the rest stays off, and the log and `whisper validate` say so, until an administrator approves it. |
| **S-10** | Someone pushes a commit directly to the Git remote with a key not authorized for the paths it changes. | Server refuses the commit and reports it; it keeps serving the last verified commit. |
| **S-11** | A tampered or unsigned extension package is placed in the repository. | Every start checks every package; this one is not loaded, whichever file, name, list, or signature was changed; the server warns with the reason, counts it, and serves the site without it (AD-073; a test for each way to change a package, and a million damaged ones in the functional test). |
| **S-12** | A visitor submits a comment with name, email, and IP address. | All of it, the text too, is stored only in the operational store, and none of it in Git; an erasure request deletes it there. |
| **S-13** | Content holds script, a hostile address, HTML that closes the theme's elements, or a pattern made to exhaust the parser. | `whisper validate` refuses it with its line; rendered anyway, the HTML holds only what the site permits, or the body is refused as over a limit; the time stays in step with its size (AD-060; the attack catalogue and the complexity reference and performance tests). |
| **S-14** | Settings would let other machines ask for the site in plain text. | `whisper validate` reports it and the server does not start; a test goes through every combination of the settings (AD-070). |
| **S-15** | The certificate authority is unreachable, or refuses, for weeks before a certificate ends. | The certificate in use stays, the server asks again at growing intervals and says why, and warnings become errors in the last seven days (AD-072). |
| **S-16** | A theme's template shows a hostile value: markup, a quote that closes an attribute, a `javascript:` address, or text that closes an element. | Every output is escaped for its place, chosen when the theme is checked; a value inside a script, style, event attribute, attribute that HTMX runs, or unquoted attribute is refused before the theme is installed; only HTML the host cleaned is shown as it is (AD-085; a million random templates with hostile values, read back by a browser-grade parser in the functional test). |
| **S-17** | A theme tries to show HTML of its own, set a cookie or a header that is not listed, weaken the default policy, read what is hidden, or learn who asks. | None of it is possible: its answer is refused, and visitors get a built-in page; hidden content is answered as missing; the request holds no address, cookie, or credential. Every refused header and every form of answer has a test, and a theme sees the same answers for a hidden and a missing item (AD-092, AD-093). |
| **S-18** | A plugin tries to put a script, an event attribute, or an unclosed element on a page, set a cookie, loosen a policy, lead visitors to another site, or use a script from an address that was not granted. | Every one is refused when it is proposed, with a reason; what is applied never changes the theme's own part of the page (AD-097, AD-099; a million random proposals, read back by a browser-grade parser in the functional test). |
| **S-19** | A plugin emits events that it did not declare, with wrong or oversized values, from a handler of another plugin's event, or about visitors to a plugin that may not observe requests. | Each is refused with a reason or a number, or reaches nobody. No listener ever gets data that does not fit the declaration, no handler starts inside another, and there is no second level (AD-102, AD-103; a million random emissions in the functional test, and every combination of grants). |
| **S-20** | A caller sends a forged, changed, old, or repeated proof, a message that is too large or never ends, or looks for plugins; an endpoint tries to answer with a page, a cookie, a script, or a redirect to another site. | The plugin is not asked, and every refused proof gets the same bytes; an address without an endpoint looks the same whether the plugin is there or not. A bad answer is a plain 500, and nothing of it is sent (AD-105 to AD-108; the published examples of each service, and a million random proofs and answers in the functional tests). |
| **S-21** | A plugin calls hosts that are not granted, names that lead into the operator's network, or with headers and paths that would change the call; services never answer, answer without end, redirect, or send the key back. | Nothing reaches a host or an address that is not granted, and no redirect is followed. Pages are as fast as without calls and memory stays within its limit. No plugin, log, or trace ever has a key (AD-109 to AD-111; a million random hosts, paths, and headers, and services of every bad kind in the functional tests). |
| **S-22** | A site gives an extension settings that are misspelled, of a wrong type, out of range, too large, or meant for another environment; an extension tries to read those of another. | `whisper validate` names every mistake with its line, without the value. A server leaves out that extension only, and serves everything else. No name leads to the settings of another (AD-115, AD-116; a million random files and declarations in the functional tests). |
| **S-23** | A visitor searches for words that only a draft, a private, or a scheduled item has, or compares the order of results to guess what one has. | The answer has the same bytes as without that item: nothing hidden is counted, not even in how well an item matches (AD-119; 10,000 searches of random sites). What visitors search for is in no log, trace, or metric. |
| **S-24** | A theme or a plugin makes a feed that is broken, has a script or another site's HTML, names an entry that visitors may not see, or uses an identity twice. | Nothing of it reaches a reader: the theme's feed is replaced by the built-in one, and an addition is refused or left out (AD-126, AD-128; the suite of `FeedMarkup`, and a million random additions in the functional tests). A feed has the same bytes whatever is hidden (10,000 random sites). |

### 10.4.2 Performance Scenarios
| ID | Scenario | Response / Mechanism |
| --- | -------- | -------------------- |
| **P-01** | Site receives 100 concurrent visitors. | Async non-blocking handlers maintain < 50 ms p95 latency. |
| **P-02** | Plugin emits heavy computation. | It is stopped after 20 million units of work or 100 ms of processor time (AD-078, AD-158), or sooner when it handles a request's event and its share of the request's budget is used up (AD-081); while extensions attack, 95 % of requests are answered in under 50 ms (reference test). |
| **P-03** | Idle instance with no traffic. | Memory footprint < 50 MB without extensions, and at most 1.5 times its module and 100 KB more for each loaded one of ordinary code; CPU near 0 %. |
| **P-04** | Large content rebuild (10 000 pages). | `whisper rebuild-index` replaces the index in one step, within 60 s (the index reference test). It writes nothing to Git. |
| **P-05** | Agent task is slow, or the model endpoint is unavailable, while the site serves traffic. | No request waits on the task; p95 latency stays < 50 ms; task ends within its budget and the failure is logged. |
| **P-06** | No agentic extension is installed. | Agent runtime and model gateway stay idle; overhead stays within the target for zero-cost optional features. |
| **P-07** | A commit changes site configuration while 50 visitors at a time read a site of 10,000 posts. | A new instance is made on the commit, and gets the visitors only once it is ready. In 100 swaps no request fails or is cut, over new and kept connections, with and without HTTPS, and 95 % of the answers take under 50 ms meanwhile. A changed title is in force within 10 seconds after the server saw the commit on its disk, and other addresses of all posts within 60 seconds. The running instance's configuration never changes (AD-167 to AD-170; `swap_reference`, `swap_functional`). |
| **P-08** | A visitor requests any address of a site of 10,000 items with 500 terms: an item, an archive or listing page, a non-canonical form, or nothing. | One lookup and at most the start of one list answer it in under 10 ms; computing addresses adds at most 10 % to a rebuild (AD-056; the index reference test). |
| **P-09** | A visitor follows an old link to an item that moved, on a site of 10,000 items with 1,000 commits and 10,000 declared and 10,000 automatic redirects. | The visitor is sent to the present address in one step, found in under 10 ms; a full rebuild, its history included, takes under 60 seconds (AD-058, AD-059; the index reference test). |
| **P-10** | A 10 KB post with 20 links to other items is rendered on a site of 10,000 items. | Rendered in under 5 ms, and read from the index in less; the full rebuild that checks every link and renders every item stays under 60 seconds (AD-061; the index reference test). |
| **P-11** | A server starts for a site of 1,000 posts and 300 commits whose index is up to date. | It accepts requests within 1 second, not counting a remote; idle, it takes under 50 MB of memory and no processor time (`serve_reference`, `serve_performance`). |
| **P-12** | 50 visitors at a time ask for pages, archives, and media of a site of 10,000 posts. | 95 % of answers take under 50 ms (`serve_reference`). |
| **P-13** | A server is stopped while it answers. | No answer that had begun is cut off within 30 seconds, in 100 stops of 100 (`serve_functional`). |
| **P-14** | One visitor sends ten times the default limit while 50 others read a site of 10,000 posts. | That visitor is refused (429) once the allowance is used up, and 95 % of the others' answers still take under 50 ms (`serve_reference`). |
| **P-15** | A million visitors with different addresses each send a request. | The server's memory grows by at most 16 MB (`serve_performance`; AD-069). |
| **P-16** | 50 visitors at a time read a site of 10,000 posts over HTTPS, with HTTP/1.1 or HTTP/2. | 95 % of answers take under 50 ms, and an idle server takes under 50 MB (`https_reference`, `https_performance`). |
| **P-17** | A visitor attacks over HTTP/2: rapid cancelling, endless headers, floods of frames, or unread answers. | The others' answers still take under 50 ms for 95 %, and memory grows by at most 16 MB (`https_reference`, `https_performance`; AD-071). |
| **P-18** | 20 plugins handle every request's events. | Handlers that use all they may take at most 50 ms of processor time, the budget of a request, and at most 1 s by the clock on a busy computer (AD-158); handlers that do nothing add at most 2 ms; without subscriptions, events cost under 2 % (AD-081; the reference test `events_reference` and the benchmark `extensions/dispatch`). |
| **P-19** | A theme renders an ordinary post page, or a template tries to do endless work or write an endless page. | The page renders in under 1 ms at the 95th percentile, in at most four times the instructions that the same page written by hand in Rust takes; a template that would do more work or write more than 8 MiB is stopped within 100 ms and takes at most 8 MiB more memory (AD-084; `templates_reference`, `templates_performance`, the benchmarks `templates/render` and `templates/by-hand`). |
| **P-20** | 50 visitors at a time ask for the pages of a theme that looks up other content for each. | 95 % are answered in under 50 ms, handler, lookups, and rendering included (`theme_reference`). |
| **P-21** | The active theme fails for every request, or loops. | Visitors get the built-in pages, 95 % of them in under 50 ms; once the theme is in quarantine it costs nothing more. Media, redirects, and plugins are not held up (AD-096; `theme_reference`). |
| **P-22** | 20 plugins propose a header and a notice for every page. | The answer takes at most 5 ms longer than without plugins. Plugins that propose nothing cost no more than plugins that only watch (AD-097; `proposals_reference`). |
| **P-23** | A plugin emits an event of 1 KB for every request, and 20 plugins listen. | 95 % of requests take at most 3 ms longer than without them. No request spends more than 50 ms of processor time on handlers, whatever plugins emit. Without events of plugins, an answer costs what it did before (AD-104; `plugin_events_reference`, benchmark `extensions/emit`). |
| **P-24** | 50 callers at a time send messages of 10 KB to an endpoint; then 100 callers send as slowly as they can, to handlers that never end or crash. | 95 % of the answers to the first take less than 50 ms. During the second, 95 % of the pages do, and none fails (AD-106; `endpoints_reference`). A site without endpoints is as fast as before (benchmarks `serving/request` and `serving/endpoint`). |
| **P-25** | 50 visitors at a time search a site of 10,000 posts of 10 KB; then ten of them send the costliest searches without a pause. | 95 % of the searches take under 50 ms, and the costliest under 200 ms. Beside costly searches, 95 % of the pages take under 50 ms (AD-122; `search_reference`). A site without a search costs what it did before (benchmarks). |
| **P-26** | 50 readers at a time ask for the feeds of a site, those of the theme with additions of plugins among them, while visitors read pages. | 95 % of the feeds and 95 % of the pages take under 50 ms (AD-129; `feeds_reference`, benchmark `serving/feed`). A site without feeds costs what it did before. |
| **P-27** | 50 visitors at a time read pages of a site of 10,000 posts that the default theme shows. | 95 % of the pages take under 50 ms, with their links to neighbours, listings, and pages (AD-131, AD-132; `default_theme_reference`). A site without a front page setting and without this theme costs what it did before (benchmarks). |
| **P-28** | A site is shown with a child of the default theme instead of the default theme. | A server starts in at most 10 % more time, and answers as fast (AD-135; `child_theme_reference`). |
| **P-29** | A site has menus of 100 entries in both locations, and 50 visitors ask at the same time. | 95 % of the pages are answered within 50 ms, as without menus (AD-139; `menus_reference`). |
| **P-30** | A site with 10,000 posts has one widget of each kind on every page, and 50 visitors ask at the same time. | 95 % of the pages are answered within 50 ms (AD-143; `regions_reference`). A site without widgets costs what it did before (benchmarks). |
| **P-31** | Every one of 10,000 posts has five components, and 50 visitors ask at the same time, through built-in pages and through a theme with a form for each. | 95 % of the pages are answered within 50 ms (AD-147; `components_reference`, benchmark `rendering/components`). A site without components costs what it did before (benchmarks). |
| **P-32** | Every one of 10,000 posts has 20 pictures, of the site and of a service, and 50 visitors ask at the same time. | 95 % of the pages are answered within 50 ms, and nothing asks the service (AD-150, AD-152; `media_reference`, benchmark `rendering/pictures`). A site of 10,000 posts with 50,000 files in `media/` is validated in at most 10 % more time than before (`media_reference`). |
| **P-33** | 50 crawlers read the sitemap of a site with 10,000 posts at the same time. | 95 % of the files are answered within 50 ms, and so are the pages of others meanwhile. With 100,000 items the server keeps nothing of it in memory between requests, and 50 crawlers at once add at most 10 MB (AD-153; `sitemap_reference`, `sitemap_performance`, benchmark `serving/sitemap`). |
| **P-34** | A plugin reads the item of every page and proposes a description and a preview, and 50 visitors ask at the same time; another reads each of 10,000 items to filter the sitemap. | 95 % of the pages are answered within 50 ms, also while the sitemap is written. It is ready within a minute, and the server starts no later (AD-155, AD-157; `plugin_content_reference`, benchmark `plugins/content`). |
| **P-35** | An author publishes a post on a site of 10,000 posts while the server runs. | It is visible within 5 seconds after the server saw the commit on its disk (`live_reference`; AD-160). |
| **P-36** | A commit arrives each second on a site of 10,000 posts, while 50 visitors at a time read it. | 95 % of answers take under 50 ms, none fails, and none is from two commits; after 1,000 commits the server takes at most a tenth more memory than after 10 (`live_reference`, `live_functional`, `live_performance`; AD-161). |
| **P-37** | A server has made 100 swaps. | Its memory and its disk space are within 10 % of those after the first (AD-167, AD-168; `swap_performance`). |

### 10.4.3 User Experience Scenarios
| ID | Scenario | Response / Mechanism |
| --- | -------- | -------------------- |
| **U-01** | Author edits theme configuration. | Admin client validates input; displays diff before commit; commit message autogenerated. |
| **U-02** | Admin works offline for 3 hours. | All edits cached locally; Git push resumes automatically on reconnection. |
| **U-03** | Plugin update introduces config change. | Admin prompted for review; update applied only after confirmation and Git commit. |
| **U-04** | Error occurs during publish. | Transaction rolled back; human-readable error displayed with rollback commit ID. |
| **U-05** | Admin enables an agentic extension. | Requested capabilities, including model access for its agents, presented for review; applied only after confirmation and Git commit. |
| **U-06** | Site runs with no model configured. | Content delivery and administration work unchanged; agent tasks do not complete and the failure is logged. |
| **U-07** | Author edits a post on an iPad while offline. | Same workflow as on desktop; edits stored locally, committed, and pushed on reconnection. |
| **U-08** | An agent in the admin client prepares a content change. | It is shown among the administrator's changes with its reasoning, diff, and trace, and becomes durable only when the administrator commits it. |
| **U-09** | Administrator uses the admin client with a screen reader in a right-to-left locale. | All operations are reachable and announced correctly; layout mirrors; WCAG 2.2 AA met. |
| **U-10** | Somebody makes a site with `whisper init`, writes a post, and starts the server. | The site has a finished look on every page: archives, search, feeds, and what is not found, usable with a keyboard and a screen reader, in light and in dark (AD-132, AD-134; the tests `default_theme_*` and `accessibility`, and checks by hand in `docs/guide/default-theme.md`). |
| **U-11** | The owner names a page as the front page, and that page is hidden again later. | The home address shows the page only while visitors see it, and otherwise the latest posts. Nothing tells of a hidden page (AD-130; `front_page`, `random_hierarchy_functional`). |
| **U-12** | A page in the menu gets another address, is taken back to a draft, and is published again. | The entry follows the address, is gone with everything below it while visitors cannot see the page, and comes back by itself. `whisper menu show` says why it is left out (AD-138; `menu_hidden`, `menu_changes`). |
| **U-13** | The only post of a category that a widget lists is taken back to a draft, and is published again. | The category, its number, and the month of the post are gone from every page while visitors cannot see the post, and come back by themselves. `whisper region show` says why a widget is left out (AD-141; `region_hidden`). |
| **U-14** | A plugin is removed whose components stand in many posts, and is installed again. | Visitors read every word that stands inside them, and no tag. `whisper validate` names the posts. Afterwards the components are back without a change of content (AD-146; `component_gone`). |
| **U-15** | The plugin is taken away that provides the media of 200 posts, and is installed again. | Visitors read every word, and the text of each picture. `whisper validate` says which library cannot be used and how many items use it. Afterwards every medium is back without a change of content (AD-150; `library_pages`). |
| **U-16** | An author publishes a picture without a text. | `whisper validate` names the file, the line, and the column, and the commit is not served (AD-151; `media_mistakes`). |
| **U-17** | An owner serves the environment `staging`. | Every answer asks search engines to stay away, and there is no sitemap, without any setting. The server says so at its start, with the reason (AD-154; `kept_out`). |
| **U-18** | A plugin that filters the sitemap fails. | The sitemap has no decision of it, and is complete otherwise. The log names the plugin, and it is asked again when something changes (AD-155; `sitemap_plugins`). |

### 10.4.4 Developer Experience Scenarios
| ID | Scenario | Response / Mechanism |
| --- | -------- | -------------------- |
| **D-01** | Developer writes new plugin. | `whisper extension validate` reports every problem of the package at once, each with its place and what to do; capabilities declared; event types auto-discovered via macros. |
| **D-02** | Contract test fails for theme rendering. | Tracing output provides span context; error localized within template. |
| **D-03** | Contributor refactors domain logic. | Strong typing and CI tests prevent regressions; Git diff highlights all schema changes. |
| **D-04** | Third-party plugin crashes. | Core logs failure, quarantines plugin, continues serving unaffected requests. |
| **D-05** | Developer adds an agent to an extension. | Agent declared in the manifest; validated and registered at startup; scheduled by the host; each task traced. |
| **D-06** | Developer rewrites an adapter's internals without changing its port. | Contract tests and the port conformance suite pass unchanged; no test edits needed. |
| **D-07** | An author starts a plugin in Rust or AssemblyScript and builds it. | `whisper extension new` writes a starter that, unchanged, builds, passes its test, and, sealed and signed, is loaded by a server, on macOS, Windows, and Linux, with a module of at most 256 KiB. A handler of an event that does not exist, or with the data of another event, is a compile error that names it. The manifest lists exactly the events and capabilities the code uses (AD-087, AD-088; the starter tests, built twice and compared). |
| **D-08** | An author tests a plugin before it reaches a site. | `whisper extension test` runs test files through the server's own check, sandbox, invocation, and budgets, with no site, server, network, or key. For every way a server stops or denies an invocation, it reports the same outcome as the server; a test file gives the same result on every platform; reading and handling a 16 KiB event costs at most 10 % of an invocation's work in either SDK (AD-089; the harness-against-server and parity tests). |
| **D-09** | An author starts a theme in Rust or AssemblyScript, tests it, and shows a site with it. | `whisper extension new --kind theme` writes a theme that, unchanged, builds, passes its test, and, sealed and signed, shows a site. The same sources of a page in both languages give byte-identical HTML. The harness gives what a server gives, for every page kind and every way to fail (AD-089, AD-092; the starter, parity, and harness-against-server tests, and the example of `docs/guide/themes.md`). |
| **D-11** | An author wants one category to look different. | A copy of `archive.html` named `category-<slug>.html` is enough, without code. `whisper theme names` says which names an address has and which one is used; the build warns of a name that no page can have (AD-131; `hierarchy`, `theme_names`). |
| **D-12** | An owner wants another footer, other colours, and a banner on one category, and new versions of the theme all the same. | A child theme with four small files and no code, made without a compiler or a network. Everything else stays the parent's, byte for byte. A new version of the parent that the child does not fit is refused before it is written (AD-135, AD-136, AD-137; `child_theme_*`, and the example of `docs/guide/child-themes.md`). |
| **D-10** | An author wants to know why a proposal does not show on a page. | A refused proposal tells its reason to the plugin and in the log. A test file expects proposals of a plugin, and gives a theme some with the decisions it expects. `whisper serve --development` shows in headers what each plugin did with every page, and `--dry-run` applies nothing (the harness, development, and documentation tests). |

## 10.5 Quality Assurance Strategies
**Summary:** Quality attributes are ensured through continuous verification.

- **Automated Testing:** contract, integration, and property-based tests in CI through public APIs only, with 100 % merged coverage and scheduled mutation testing.  
- **Static Analysis:** Clippy (`all` + `pedantic`), `cargo-audit`, `cargo-deny`, the dependency-graph test, and `dyn`/`unsafe` allowlist checks; Miri for allowlisted `unsafe` crates.
- **Platform Matrix:** every component built and tested on each platform it runs on.  
- **Benchmarking:** a benchmark suite of the hot paths, whose cost in instructions every pull request compares with the commit it starts from (AD-063); reference tests hold the time bounds (AD-190).  
- **Security Auditing:** periodic sandbox penetration tests.  
- **Invariant Testing:** automated checks that request-path handlers cannot reach the model gateway: the dependency graph and the sources of everything a request uses are checked by `cargo xtask check` (AD-067).  
- **User Feedback Loops:** admin client telemetry (opt-in) for UX metrics.  
- **Traceability:** every defect linked to a Git commit and corresponding test.  

## 10.6 Prioritization Matrix

| Priority | Weight | Enforcement Level | Ownership |
| -------- | ------ | ----------------- | --------- |
| Safety | 1.0 | Mandatory blocking | Core Engineering Team |
| Performance | 0.8 | Blocking unless justified | Core + Benchmark Maintainers |
| UX | 0.6 | Required before release | Product & Design Team |
| DX | 0.5 | Continuous improvement | Developer Relations |

## 10.7 Summary
**Summary:**  
WhisperCMS defines measurable quality attributes that reinforce its architectural principles.

- **Safety:** safe Rust, sandboxing, extensions that change only their own operational data, and only as approved, with a policy that fails closed, signed packages and signer-verified commits, what visitors send outside Git, deterministic startup, verifiable state.  
- **Performance:** async, zero-cost abstractions, a model-free request path, and minimal latency.  
- **UX:** predictable, local-first, accessible, and localizable workflows with transparent errors.  
- **DX:** explicit APIs, strong typing, contract tests with complete coverage, and traceable changes.
- **Portability:** server on three operating systems, administration on six.

**Result:**  
A CMS engine that is provably secure, consistently fast, intuitive to use, and pleasant to extend — meeting the project’s goal of being *the safest and fastest CMS*.
