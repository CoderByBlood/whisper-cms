# Research: Blue-Green Configuration Swaps

**Date**: 2026-12-28 | **Plan**: [plan.md](plan.md)

## Measured before the design

`whisper` of 2026-12-28, release build, on the developer's Mac; a site with 10,000 posts of about 2 KB, the default theme, and two commits. One run each.

| What | Result |
| ---- | ------ |
| Start with a fitting index, from the command to "serving" | 0.28 s |
| Start that builds the index | 1.45 s |
| Start after only the title in `site.toml` changed | 1.41 s: it rebuilds everything (TD-37) |
| `whisper integrity` | 0.24 s |
| Size of the index with its sitemap; time to copy it | 35 MB; 0.017 s |
| Memory after a start with a fitting index; after one that built it | 33 MB; 155 to 169 MB, on macOS, where nothing gives it back |

So making a second instance is cheap in time, and what it costs is memory. SC-003 (10 and 60 s) has much room.

## R1: The new instance is made in the same process

**Decision**: The server is one process that owns the ports, the certificate, the connections, and what is counted for each visitor. An *instance* is a value in it: site, theme, plugins, index, and rules, none of which changes but the content. A swap makes a second such value and exchanges a pointer.

**Rationale**: FR-015 wants one program that goes on. Requests on open connections can go to the new instance (FR-013), which no handover between processes can do. The behavior is the same on all three platforms. XI.2 holds: an instance never changes its configuration, as a new one takes its place.

**Alternatives**: A second process that takes over the ports: handing over a listening socket needs `unsafe` or a new dependency, differs on Windows, leaves open connections behind, and a service manager sees its program end. A parent process that passes traffic on to its children: each request would go through one more process.

**Limit**: A crash of the whole process, such as when memory runs out, ends both instances. Extensions cannot cause one: they run in a sandbox with limits.

## R2: A request takes its instance once

**Decision**: `Server::run` takes something that gives the present instance: answers, phases, and ingress rules together. `handle` asks for it once, before anything is decided about the request, and uses only that. Within an instance, content is exchanged as before (AD-161).

**Rationale**: Today the answers can be exchanged, but the plugins (`phases`), the endpoints, and the rules (`rate_limit`, `cors`, base address, `kept_out`) are fixed when the server starts. If they were exchanged one by one, a request could see two states. The cost is one more short lock and one counter for each request; the benchmarks of serving keep their limits.

**What stays with the server**: ports, connections, trusted proxies, shares and allowances of visitors, places for pages, searches, feeds, and endpoints, the notice key, and the fetcher. These protect the machine, or come from its own settings.

**Allowances**: The table of visitors stays, and the limit comes from the instance with each question. So a swap frees nobody from a limit.

## R3: Each instance has an index folder of its own

**Decision**: `index/` holds numbered folders, each a whole index with its sitemap, and the file `present`, which names the one to begin with. A new instance gets a new folder. Its number is written into `present` at the moment of the exchange. Whoever uses a folder holds a shared lock on a file in it; one that nobody holds and that is not present is removed, at a start and after a swap.

**Rationale**: The old instance must be untouched when the new one fails (FR-010). In one folder, a commit of the new index would stay behind after a failure, and the next update would build on the wrong state. Two fixed folders are not enough: the old instance may finish requests for minutes, and the next swap must not wait (FR-014). Windows cannot rename or delete what is open, so nothing is renamed. The system frees locks however a process ends.

`whisper rebuild-index` beside a server builds a new folder and makes it present; the server takes it at its next start, as before.

**Alternatives**: One folder and rebuilding it after a failure: another minute of risk for each mistake. Links instead of copies: on Windows, a file cannot be removed while another name of it is mapped, and copying takes 0.02 s.

## R4: An index is used on when the settings that shape it are the same (TD-37)

**Decision**: The new folder begins as a copy of the old one if the settings that shape the index are the same, and is then updated as in feature 39. Otherwise it is built. "The same" is what the index already records: time zone, taxonomies, types, permalinks, redirects, language, permitted HTML, components, and media sources; new is a digest of the names that may be authors, as an item is only valid with them. The digest of the media sources has the host of the site too. The index schema becomes 18.

**Rationale**: Today a start compares the files of the configuration, so a new title or limit rebuilds everything. With a comparison of the settings, a title, menu, widget, theme, or limit costs the time of a start with a fitting index. The tests that compare an updated index with a rebuilt one cover it, extended by changes of configuration.

## R5: The order of a swap

1. The look finds that the newest verified commit has another configuration. Its signer was checked under the policy before it, as today.
2. The index is copied, if R4 allows it.
3. `serving::start` runs as at a start: repository, integrity, configuration, extensions, content. It reads the secrets that extensions need.
4. No extension may be refused that is not refused in the old instance too.
5. The certificate in use must be good for the names of the new site (R10).
6. `system.started` is told to the new plugins, and their calls to services may begin.
7. The sitemap is written. Otherwise crawlers would get 503 after the swap.
8. The sample pages are shown (R6).
9. `present` is written, and the instance is exchanged. This is the only step that visitors notice, and nothing after it can fail.
10. The old instance finishes (R7).

A failure before 9 drops the new instance and its folder.

## R6: Sample pages are made without plugins

**Decision**: For each kind of page, the first address that visitors can see: front page, listing, one item of each type, one archive of each taxonomy, search, and "not found". The new site answers each through the operation that requests use, with nothing proposed by plugins. Only if one is not made by the theme is the old site asked for its page of that kind.

**Rationale**: A page is shown without what a failing plugin adds, so plugins cannot make one fail. Running them would count visits, and could call services. That each plugin can start is known from step 3.

This differs from FR-026, which has faults of plugins at sample pages as warnings: see Spec Changes in the plan.

## R7: How the old instance ends

**Decision**: It ends when its last request is finalized, or after 10 minutes, or when there would be a third old one. Then plugins get `system.stopping`, its threads end, and its folder is removed. Calls to services that are under way may finish in this time; none are begun by requests any more.

A download holds its open file and nothing else of the instance. If it takes longer than 10 minutes, it goes on; only `response.sent` is not told for it any more.

**Rationale**: Today, a server cuts no slow download, so a swap should not either. The memory for old instances is bounded, whatever visitors do.

## R8: One thing at a time

**Decision**: The thread that looks also swaps. While it makes an instance, it takes up nothing else. What comes meanwhile is found at the next look, which follows at once.

**Rationale**: If a newer commit ended a swap under way, a site with a commit each minute and a long build would never change. The state that is made is the newest at the moment when it begins, and verified.

**Time limit**: 30 minutes, measured by the clock. The instance is made on a thread of its own, which says at which step it is. After the limit, the swap has failed; what that thread still brings is thrown away, and no other is begun before it ends. Rust cannot end a thread from outside.

## R9: Which failures are tried again

| Failure | Tried again |
| ------- | ----------- |
| Configuration, policy, or content is invalid; environment missing; an extension is refused; a sample page; no way to serve at the new base address | No: with the next commit |
| Git, index, disk, media folder, or secrets cannot be read or written; certificate does not have the name; the time limit; a panic | After 1, 2, 4, 8, 16, and 32 minutes, then with the next commit. A missing branch of the environment counts here too in a running server; a start falls back for it (R13) |

The pauses are those of fetching (`Following`), so there is one such rule in the code. A failed swap makes everything new wait: `Why::Configuration` becomes `Why::Swap`, with the step and the reason.

## R10: Another host name with HTTPS

**Decision**: If the server encrypts by itself, a new host in `base_address` is applied only if the certificate in use has that name. Otherwise the swap fails with this reason, and the old site stays. Behind a proxy, or on the same machine only, nothing is in the way.

**Rationale**: Without this, an owner who changes the name before DNS leads there would take the site away under both names: the new one has no certificate, and visitors of the old one are turned away. Moving a site to another name needs the operator anyway, for DNS and `additional_hosts`. A restart then gets the certificate, as today.

**As built**: Only one's own certificate can be for another host while the server runs, as an automatic one is obtained for the hosts of the start, and `additional_hosts` may not name the site's own host. After a swap, the files of one's own are read for the hosts of the present site. A start holds a commit back too if the operator's files are not for its host; with an automatic certificate it obtains another.

**Alternatives**: Getting the certificate before the exchange. It needs two certificates kept, two that renew them, and proofs for a name that is not served yet. That is much code for something rare.

## R11: What plugins are told of changed content

**Decision**: One thread tells for the server, not for an instance. After a swap, it compares the old site, which it still has in memory, with the new one, and tells the new plugins. The note in `ops/told.toml` has one writer, as before (FR-016, IV.8).

**Rationale**: Nothing is told twice or left out, and the former state need not be built again as after a restart (TD-70).

## R12: Reports

A start prints its steps and warnings. A swap says the same in the log, as nobody reads the terminal of a running server. The texts have one source, so that they cannot differ. For that, `serve.rs` (1,484 lines) is divided: the command, making an instance, and the texts.

## R13: A start when the newest commit cannot be served

**Decision** (the user's, 2026-12-28): The server serves the commit that it served last. That commit and its environment are noted in `ops/served.toml` as soon as the server is ready, and after each swap and each taken up commit.

| The newest commit | What a start does |
| ----------------- | ----------------- |
| Is the one noted | Starts on it as today, without sample pages |
| Can be served, all sample pages are shown, no extension is refused | Starts on it |
| Can be served, but a sample page or an extension fails, and not because the commit withdraws it (R15) | Makes the noted one too, and compares, as a swap does. Serves the noted one if it does better, otherwise the newest with warnings |
| Cannot be served, for a reason in the commit | Serves the noted one |
| Cannot be served, for a passing reason | Refuses, as today: whoever started it tries again |

The noted commit counts only if it is of the same environment, and lies between the trusted commit and the verified head of the branch. If it cannot be served either, the start is refused with the reason of the newest.

The newest commit is then a failed swap, of which `Swaps` knows from the beginning. So the first look does not try it again, and everything else is as after a failure in a running server.

**Rationale**: Without this, a mistake that does no harm to a running server is an outage at the next reboot. It opens no way back to a state that nobody verified, nor to one that was not just served.

**Where it is noted**: The last served commit cannot be found in Git, so IV.3 forbids to keep it in the index. The operational store has a second small file for it. It is not `told.toml`: that says what plugins know, which lags behind, or stays when telling fails.

**What to say in the guide**: A script that starts the server and takes that as proof that the new commit works is wrong now. It asks `whisper validate`, the log, or `whisper.live.waiting`. A commit that withdraws an extension and has a mistake somewhere else, for which it cannot be served, leaves the extension in force, also after a restart. (Withdrawing alone always takes effect: R15.)

## R14: Found on the way

- **A commit could be served without a check of its signer.** `Looks::look` read the branch again after it had verified it. Whoever moved it in between had the new commit served. Now what was verified is used. The test moves the branch at that moment. Found by a test that failed on CI for `41b5d17d`.
- **A newer commit made a swap fail.** The integrity check looked at the branches again, found the commit that had come meanwhile, which nobody had verified yet, and called the repository damaged. Now a swap leaves that to the next look. Found by the random sequences of SC-001.
- **Sample pages put themes into quarantine.** Each failure at a sample counted against the theme, in the new instance and in the present one. A theme without one kind of page lost the others too, and from the sixth sample on the swap failed for a "passing" reason. Now a failure at a sample is not counted (`Answers::sample`). Found by the tests of `component_themes`.
- **Making an instance emptied the folder of the delivered files**, so a visitor could get status 500 for a picture. Now both instances share it. Found by the timing test of SC-004.
- **A slow download kept its whole instance**, however long it took. Now the request holds the phases of its instance weakly while its answer is sent (R7).
- **The integrity check took half of a swap.** On a site with 10,000 posts a slow runner of CI made only three instances in twelve seconds, where the test of SC-004 wants five. A swap read every file of the working copy again, from which nothing is served. Now it reads those that may have changed since an update last read them, by their size and times, as the look before it does (feature 39, R19); a start and `whisper integrity` still read each. And every object of the histories is checked as before, but by up to four threads if there are many. On Linux with two processors, 13 instances are made in that time instead of 10; on macOS a swap takes 0.8 s instead of 1.25 s.
- **The build caches of CI** took 10.75 GB together after feature 39, of which 8.6 GB are those of the three guardrails jobs; GitHub keeps 10 GB. A cache begins with the one before it and keeps what nobody builds any more (`.github/actions/check/action.yml` says so). So they still have the optimized libraries for the mobile targets, which feature 39 stopped building. No change of the code makes them smaller: they have to begin anew once, by deleting the three after the merge, for which the user is asked. How large they are then is not known yet.

## Not in this feature

- Handing over the operational store: feature 57. Step 9 is its moment.
- Several servers: feature 65.

- **Removing an index folder that somebody has open** (T003): it is not tried while the folder is in use, which a lock says on every system, and `tidy` does it later (`folders::what_is_neither_present_nor_used_is_removed`, which CI also runs on Windows). The memory of a dropped instance comes back: after 100 swaps 36.2 MB on Linux and 61.8 MB on macOS, against 34.4 and 68.7 MB after the first.

## R15: Withdrawn, or faulty

**Decision** (FR-028 as the user changed it on 2026-12-28): An extension that the old instance has and the new one refuses is *withdrawn* if the new policy would refuse the package that the old instance runs: it does not trust the key that signed it, or does not grant a right that it needs. The swap goes ahead without it. In every other case it is a fault of the commit, and the swap fails.

- The question is asked of the **old** package. So a new version that wants more than was granted is a fault, as nobody took anything away. A package that the same commit also damages is withdrawn: the old one may not go on.
- What cannot be loaded without a withdrawn extension goes with it: the child of a theme, and a plugin that requires its events. If such a plugin has a fault of its own, that is a fault.
- A theme that is only installed uses no right, so only the trust in its publisher counts.
- If the theme that shows the site is withdrawn, sample pages are not compared: they would show that the theme is gone, which is what was asked for.
- A start judges the same way against the commit that was served last.

**Rationale**: Whoever withdraws a right does it for safety, often in a hurry. Keeping it in force because the extension cannot live without it would turn that around.

**What it costs**: Withdrawing a right of the theme by mistake changes how the site looks at once. The warning in the log names the extension, and a commit that grants the right again brings it back.
