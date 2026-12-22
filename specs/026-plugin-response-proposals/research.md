# Research: Plugins and Response Proposals

Measurements are of a prototype outside the repository, on the developer's Mac (release build, 2026-12-22). The implementation measures them again on the reference machine.

## R1. How a plugin proposes

**Decision**: Two host functions that take JSON: `whispercms:response.propose` for everything but scripts, and `whispercms:script.propose` for scripts. Each returns a number: taken, or why not.

**Rationale**: The build requests a capability for each module that is imported (feature 24, R10), so a plugin that never proposes a script never asks for that right. JSON is how the interface passes all other data. An answer at once is what FR-003 needs.

**Alternatives**: One function for each kind: six imports for the same check. The return value of the handler: it cannot tell why something was refused, and changes `whispercms_event`.

## R2. Who checks a proposal

**Decision**: `domain::proposal` reads and checks the JSON, with no I/O. `Surroundings`, which already answers what a module asks during its call, gets `propose`, with a default that refuses. The event bus gives surroundings that check, clean HTML through a port, and collect. After the call, the bus keeps
what was collected only if the handler came to its end (FR-005).

**Rationale**: The sandbox cannot know the site's address or its HTML rules, and adapters must not depend on each other. Collecting outside the module makes "all or nothing" free.

**Alternatives**: Cleaning after the handler ended: it could not be told of a refusal.

## R3. HTML of insertions in the body

**Decision**: What the site permits in content (feature 16) is permitted here. A snippet with anything else is refused. One that is permitted is made whole: what is open is closed, and what closes nothing is left out. The same sanitizer does it, without Markdown.

**Rationale**: One list to know. No setting of a site can add scripts to it. The result has no comments and no elements that are read as raw text, so it means the same wherever text of the document may be.

**Alternatives**: Leaving out silently what is not permitted: the author would not learn why (FR-003).

## R4. Entries of the head

**Decision**: Typed, not HTML: `meta` with a `name` or `property` and a `content`, and `link` with a `rel` of a fixed list and an address. WhisperCMS writes the markup and escapes the values. The names `referrer`, `viewport`, `color-scheme`, and `theme-color` are refused; other names are open, as search engines and social networks
define their own. `http-equiv` cannot be written.

**Rationale**: FR-011 without a second sanitizer. `referrer` would weaken what the browser does by default, and the others are presentation (IX.6). The relations are those that load nothing: `alternate`, `author`, `canonical`, `help`, `license`, `me`, `next`, `prev`, `search`, `webmention`.

**Alternatives**: HTML for the head, cleaned: `meta` and `link` are where most of the dangerous attributes are.

## R5. Finding the places

**Decision**: The tokenizer of `html5ever`, which the project has, reads the finished page as a browser does. It gives no offsets, so the page is fed to it in parts that begin where the text looks like a tag of the head or body; the first such part since the last token is where the tag begins. The places are after `<head …>`, before the first
`</head>`, after `<body …>`, and before the last `</body>`. A tag that the page leaves out gives no place.

**Measured**: right for `</head>` and `</body>` in titles, scripts, comments, attributes, and text areas, and for tags in capitals. 16 KB: 0.2 ms; 64 KB: 0.5 ms; 512 KB: 4 ms. Nothing is read when nothing is to be inserted.

**Alternatives**: Searching the text: wrong in all those cases (US1, scenario 2). Parsing and writing the page again: changes other bytes. Markers in templates: themes made before this feature have none (FR-018).

## R6. Cleaned snippets are kept

**Decision**: What cleaning gave is kept in memory, up to 1 MiB, by the snippet, behind the port `KeptSnippets` in `adapter-cache`. The work that a plugin is charged does not depend on it: 10,000 units and 100 for each byte.

**Rationale**: Cleaning took 0.2 ms for 1 KB and 2.6 ms for 16 KB. For the 20 plugins of SC-002 that is 4 of 5 ms, and most snippets are the same each time. A fixed charge keeps results the same everywhere (SC-004). 16 KB then fits into the share of one of 20 handlers. The limit of time holds as well.

**Alternatives**: No keeping: SC-002 would be at risk. Charging by the measured time: not deterministic.

## R7. Scripts

**Decision**: A script has an `https` address, how it is loaded (`defer`, `async`, or `module`), an optional `integrity`, and at most 10 `data-` attributes. The grant has a list `scripts` beside `capabilities`: whole addresses, or beginnings that end in `/`. Addresses are compared after parsing, so `..`, capitals of the host, and the default port
make no difference; a beginning has a whole host. The manifest may say with `from` which addresses the plugin wants, for the lines that a report shows; only the grant counts. `add-scripts` needs `propose-responses` too.

**Rationale**: `data-` attributes are how analytics scripts are given their site. `integrity` lets a plugin's author rule out that a script changes later. A self-hosted service has an address that only the administrator knows.

**Alternatives**: Allowing hosts instead of addresses: a content network serves everybody's scripts from one host.

## R8. Status and redirect

**Decision**: They are decided between *propose* and *answer*. With a status, the theme is asked for the page of *not found*, and its request has the new field `status`, so that it can say *gone* instead. The page has the proposed status, whatever the handler says. A redirect is answered without running the theme. Both apply only where a page would be: at
content, at nothing, and at addresses of the theme's own.

**Rationale**: The theme never has the content (FR-007), and no work is done for a page that is not shown. `request.received` comes for every address, so a plugin can also redirect addresses that no longer exist.

**Alternatives**: After the page was made: twice the work, and the content was given to the theme.

## R9. Headers

**Decision**: The ten headers of a theme, with its checks and these rules:

| Header | Rule for a plugin | When it is there already |
|--------|-------------------|--------------------------|
| `cache-control` | as for a theme | takes the place of the fallback `no-cache`; the theme's stays |
| `content-security-policy` | no comma; only directives of a fixed list, without `report-uri` and `report-to` | sent beside it |
| `link` | one `<address>` and parameters; one relation: those of R4, `preload`, `prefetch`, `preconnect`, or `dns-prefetch`; the address as for images in content | sent beside it |
| `vary` | as for a theme | sent beside it |
| `referrer-policy` | not `unsafe-url` or `no-referrer-when-downgrade` | the first stays |
| `content-language`, `cross-origin-opener-policy`, `permissions-policy`, `retry-after`, `x-robots-tag` | as for a theme | the first stays |

The directives of a policy: `default-src`, `script-src`, `script-src-elem`, `script-src-attr`, `style-src`, `style-src-elem`, `style-src-attr`, `img-src`, `font-src`, `connect-src`, `media-src`, `object-src`, `frame-src`, `child-src`, `worker-src`, `manifest-src`, `base-uri`, `form-action`, `frame-ancestors`, `sandbox`, `upgrade-insecure-requests`,
`require-trusted-types-for`, and `trusted-types`.

**Rationale**: Asked for by the user in the review of this plan, which first left out three. How long a page is kept is behavior, and `no-cache` only stands for *nobody said*. Browsers enforce every policy that they are sent, so one more cannot weaken a page; it can still break one, so a theme can refuse policies apart from other headers.
Reports would send what visitors read to another site. Contact with other sites is nothing new, as content may have images of any `https` address; running a script stays with R7, as preloading only fetches it. A comma would begin a second policy or link that was not checked. A fixed list of directives also keeps out ways to report that browsers add later.

**Alternatives**: Refusing the three (the first version of this plan): it keeps caching and security plugins from doing their work, for risks that these rules remove.

## R10. The theme's rules

**Decision**: An optional table `[accepts]` in the theme's manifest with `status`, `redirect`, `headers`, `content_policy`, `scripts`, `head_start`, `head_end`, `body_start`, and `body_end`, each `true` unless it says `false`. In a project it is in the settings, and the build copies it.

**Rationale**: FR-013 and FR-033. Themes without it accept everything, so none has to be built again.

## R11. Order

**Decision**: `site.plugin_order`, a list of full names. `Subscriptions` puts the handlers of each event in this order. Conflicts and insertions follow the plugins' order, then the order of events, then that in which one handler made them.

**Rationale**: If an earlier event won over an earlier plugin, naming a plugin first would not always make it win (US5). `start` functions keep the order of names: they cannot affect each other.

## R12. Where proposals are applied

**Decision**: `RequestPhases` gets two results. `propose` gives what to answer instead, if anything, and `apply` takes the theme's page and changes it. `adapter-http` turns the page into bytes, with its tag, only after that. The event `response.answering` tells the same as before: the answer without proposals.

**Rationale**: The tag must be that of what is sent (FR-017). Plugins that only watch see no change.

**Cost**: The tag is made twice only if someone handles `response.answering` and something was applied.

## R13. Development mode

**Decision**: `whisper serve --development`, with `--dry-run` beside it. No setting and no variable, so that neither can be left on. It is refused unless the server serves its own machine only; behind a proxy it is refused too, as the proxy may be public. The headers are `X-Whisper-Route`, `X-Whisper-Handlers`, and `X-Whisper-Proposals`, each at most
4 KB, then `+N more`.

**Rationale**: Arc42 named `X-Theme-Trace` and `X-Proposals-Applied`. Handlers and what was *not* applied need their own place, and one prefix is easier to find. Arc42 is changed.

## R14. The host interface's version

**Decision**: 0.3.2. Everything is an addition; `^0.3` keeps accepting what was made before. A module that imports the new functions asks for `^0.3.2`.
