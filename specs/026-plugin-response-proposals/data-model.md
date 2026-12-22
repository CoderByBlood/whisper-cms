# Data Model: Plugins and Response Proposals

Everything here is of one request, or read once at the start. Nothing is stored.

## `domain::proposal`

| Type | Fields | Rules |
|------|--------|-------|
| `Proposal` | `Status`, `Redirect`, `Header`, `Insertion` | made only by `Proposal::parse(json, &ProposalRules, clean)`, by `Proposal::parse_script(json, &ScriptSources)`, and by `Proposal::of_a_test` for test files; unknown fields are refused. `clean` gives the HTML as it is inserted, or nothing when it is not permitted |
| `ProposalRules` | base address, path asked for, whether the page is made | what a check needs besides the JSON |
| `ErrorStatus` | number | 403, 404, 410, 451, or 503 |
| `Detour` | `Status(ErrorStatus)`, `Redirect { to, permanent }` | `to` is on the site, and not the path asked for |
| `AddedHeader` | name, value, how it joins | R9; 1 to 4,096 visible ASCII characters; one value of `link`, without a comma outside its address and quotes; `referrer-policy` from a known list; joins as `Beside`, `Fallback` (caching), or `Once` |
| `Insertion` | `Place`, `Inserted`, `Condition` | `meta` and `link` only in the head, `html` only in the body, scripts in both |
| `Place` | `HeadStart`, `HeadEnd`, `BodyStart`, `BodyEnd` | |
| `Inserted` | `Meta`, `Link`, `Script`, `Html` | R3, R4, R7; at most 16 KB, before and after it is cleaned. `Link` may have `hreflang`, `title`, and `type` |
| `Condition` | page kinds, beginning of the path | at most 20 kinds; the path begins with `/`, is below the base address, and is compared as text |
| `ScriptSources` | addresses | at most 20; `https`, no credentials, query, or fragment, and no `%2f` or `%5c`; whole, or a beginning that ends in `/` |
| `AcceptanceRules` | the set of refused `AcceptanceRule`s, of 9 | R10; empty by default, so everything is accepted |
| `ProposalLimits` | constants | 16 for each handler, 16 KB each insertion, 128 KB for each handler and for each page, 128 KB the JSON of a proposal; and the work of cleaning HTML |
| `ProposalRefusal` | see [the contract](contracts/host-interface.md#results) | each has a number and a name |
| `Decision` | `Applied`, `Discarded`, `Conflict`, `NoPlace`, `NotHere`, `TooLarge`, `NoTheme` | what became of a proposal that was taken |

## Changed types of `domain`

| Type | Change |
|------|--------|
| `Capability` | `ProposeResponses`, `AddScripts` (needs `ProposeResponses`) |
| `HostCall`, `Phase` | `ResponsePropose`, `ScriptPropose`; allowed in *propose*; handlers of `response.answering` run in this phase of the host interface too |
| `Grants`, `Access` | `scripts: ScriptSources`; needed with `add-scripts`, and refused without it |
| `Manifest` | `accepts: AcceptanceRules`; themes only. `scripts: ScriptSources`, the addresses that `from` of `add-scripts` names; plugins only |
| `SiteConfiguration` | `plugin_order: PluginOrder` (`domain::extension`), at most 1,000 names, each once; part of the fingerprint |
| `Subscriptions::new` | takes the `PluginOrder` |
| `RouteRequest` | `status`, only with a proposed status |

## `application::proposals`

| Type | Purpose |
|------|---------|
| `Proposing` | what the bus judges with: the active theme's rules (none without a theme), base address, permitted HTML, mode; and the two ports, `InsertionMarkup` and `KeptSnippets` |
| `Collected` | a request's proposals, each with its plugin and event |
| `Mode` | `Serving`, `Development { dry_run }` |
| `Made<'_>` | what was made: a page of the theme, or something else, which takes no proposals |
| `Judgement` | the decision on each proposal, by `judge`; its `apply` changes the page |
| `PagePlaces` | the offset of each place, if the page has it |
| `RequestTrace` | handlers with outcome and time, proposals with their decisions; made only in development mode |

## From proposal to decision

1. **Made**: checked at once. Refused: the handler learns why, and it is counted. Taken: collected.
2. **Handler ends**: with a failure, all of its proposals are gone.
3. **After *propose***: the first status or redirect that the theme accepts, in the plugins' order, is the detour. Others are in conflict.
4. **After *answer***: without a page of the theme, all others end as `NoTheme`. Otherwise each header and insertion, in order, is discarded by the rules, not meant for this page, in conflict, without a place, too large, or applied.
5. **Dry run**: the same decisions, and no effect. As a detour is not taken either, the others are judged for the page that is shown.
