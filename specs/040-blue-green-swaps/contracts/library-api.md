# Contract: Library API

As built.

## `application`

| Item | Behavior |
| ---- | -------- |
| `live::Swaps` | Pure. Gives when the next swap may be tried, from failures and moments: at once for another commit; after 1, 2, 4, 8, 16, 32 minutes for a passing failure of the same one; never for another failure of the same one |
| `live::Failure` | Step, reason, the problems of files if they are the reason, and whether it is passing |
| `live::Step` | The steps in their order, each with a stable name for the log and the metrics |
| `live::Looks::look` | Gives `News`: `Content`, which the index is brought to, or `Configuration`, the verified commit and the changed parts, so that the caller swaps |
| `live::Looks::{failed, swapped}` | The commit waits because of a failure; or an instance of it is present, and nothing waits |
| `live::Live::{exchange, end, has_ended}` | Exchanges what is present, unless it has ended: then the caller keeps the new one, as the server stops |
| `serving::samples(site, moment)` | The samples of a site. Only visible things. Order and choice depend on the content and the moment only |
| `serving::try_pages(new, old, moment)` | `Ok` with warnings for pages that neither shows, or for kinds that the old site does not have; `Err` with the first kind that only the old one shows, its address, and the reason. Tells no plugin |
| `serving::Answers::sample` | As `answer` without what plugins propose, and a failure of the theme does not count against it |
| `serving::dropped(old, (new, policy))` | `Dropped`: the extensions that are refused in the new instance and not in the old one, as `withdrawn` by the new policy, or `failed`. `Dropped::withdraws(id)` says whether one is withdrawn (research R15) |
| `StartError::is_passing` | Research R9 |
| `StartError::leaves_the_earlier` | Whether a start may go back to the noted commit: as research R13 has it. A missing branch counts too, although a running server tries that again |
| `StartError::BranchesDisagree` | The configuration of a commit gives the environment another branch, whose configuration gives it yet another |
| `serving::next_to_serve` | What an environment serves after a commit: that one, or the verified head of the other branch that its configuration names |
| `index::IndexBuild::authors` | Digest of the names that may be authors |
| `serving::Served`, port `ServedStore` | `read` gives the note, none, or why not; `write` replaces it whole or not at all, as `ToldStore` does |
| `serving::may_return(repository, noted, head, trusted, environment)` | Whether the noted commit may be served instead of `head` (research R13) |
| `serving::start_at` | The steps of `start` for a given verified commit, for a swap and for going back. With `Branches::Followed`, a branch that has moved on to a commit that nobody verified yet is no damage: the next look verifies it. With `Branches::Settled` it is |
| `discovery::KeptSitemap::has_failed` | Whether the sitemap could not be written when it was due |
| `certificates::CertificateUse::lacks(hosts)` | The first of these hosts that the certificate in use is not for |
| `certificates::KeepOwn::serve(hosts)` | Goes on with one's own certificate for these hosts |
| `serving::start` | Uses an index with the same shaping settings also when other configuration differs (TD-37) |

## `adapter-index`

`IndexStore` keeps its contract. New on the adapter:

| Item | Behavior |
| ---- | -------- |
| `SiteIndexes::new(folder)` | Does no I/O |
| `SiteIndexes::present()` | The index that `present` names, held in use, or none. Writes nothing |
| `SiteIndexes::beside(from)` | A new folder, empty or with a copy of `from`, held in use. A failure leaves nothing that a start does not remove |
| `SiteIndexes::take(index)` | Makes it present, whole or not at all, also if the power fails |
| `SiteIndexes::tidy()` | Removes what is neither present nor in use by anybody; what cannot be removed now stays for the next time |

## `adapter-ops`

`FileServed` implements `ServedStore` with `ops/served.toml`, sharing its code with `FileTold`, the note of what was told. Both fail with `NoteError`.

## `adapter-http`

| Item | Behavior |
| ---- | -------- |
| `Instance { answers, phases, rules }` | What one request is answered from |
| `Instances` | Trait: gives the present instance |
| `Server::run(limits, instances, clock, metrics)` | Each request takes the present instance once, before it is judged. Exchanging it refuses, cuts, and fails nothing |
| `Instance::finishing()` | Gives a `Finishing`, which can wait until each request that took the instance is finalized. `wait(at_most)` says whether that was so in time; `hurry()` ends all waiting. Whoever waits keeps the phases: once they are gone, no request is finalized by them any more, and a slow download holds only its file |
| `Instances::last` | The instance that is present when the server stops. None follows it |
| `Server::trusting(proxies)` | The machines whose word about the visitor is taken: they stay when the instance is exchanged |
| `IngressRules` | Now also has the additional host names; no longer has the trusted proxies, which belong to the server |

## `testkit`

A fake and a suite for `ServedStore`, a store of indexes in memory, and the suite for `IndexStore` run on each folder of `SiteIndexes`.
