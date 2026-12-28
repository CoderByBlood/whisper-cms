# Contract: Library API

| Item | Crate | Behavior |
| ---- | ----- | -------- |
| `NoticeSender`, `NoticeSecret`, `ContentChange`, `ServersOwn::Notice`, `proof::Form::Forgejo` | domain | [Data model](../data-model.md). Pure |
| `ProofKey::begin`, `Pending::{read, end}` | domain | A body can be given in pieces; the result is that of the whole |
| `Event::changed(&[ContentChange]) -> Vec<Event>` | domain | One event for each part, in order; as many changes in each as fit |
| `IndexStore::update(&ContentTypes) -> Result<Self::Update, IndexError>` | application | Port, extended. `Missing` without a committed index of this schema; `InUse` while another writes |
| `IndexUpdate` | application | Port, new: every `put…` of `IndexRebuild`, which gets `put_state`, `put_asked`, and `put_former`, and `remove(&RecordName)`; `commit(self, &IndexBuild)` shows all at once, durably. Dropped without it, nothing changes. Readers that are open keep their state |
| `IndexStore::tidy() -> Result<(), IndexError>` | application | What readers find stays the same; afterwards one segment and no old files |
| `ContentIndex::{states, asked_for, former}` | application | Port, extended: all record states by key; the items that asked for a thing; the former addresses |
| `index::update(content, configurations, formats, (store, served), metrics, rules, policy) -> Result<Updated, RebuildError>` | application | Use case (research R1). An invalid commit is refused with the problems of `check_content` on that commit, before anything is written. Same records and digest as `rebuild` on that commit |
| `content::check_changed(files, formats, metrics, repository, rules, policy, known) -> CheckedContent` | application | Use case (research R1). `known`: the items of a valid former commit whose files need not be read; the caller leaves out those that changed and those that asked for something that is gone. Finds the problems of `check_content`, and reads the other files, those with a problem, and all term and pattern files |
| `repository::{fetch, adopt}` | application | The two halves of `pull`, which stays and calls both |
| `SiteRepository::remote_heads(source, branches, credentials)` | application | Port, extended: the commits of the remote's branches, without getting objects |
| `SiteRepository::fetch` | application | `GitError::TooSlow` after the limits of the adapter: 30 s of silence, and 10 minutes for all but a clone. Only over HTTPS |
| `SiteRepository::{unfinished, finish}` | application | Whether a first clone still waits for its first pull, and that it is done |
| `SiteRepository::objects(&CommitId, &[RepositoryPath])` | application | The ids of files and folders of a commit; for R8 |
| `serving::start` | application | Clones if there is no repository, else verifies what is there. Never pulls. Updates an index of the same configuration instead of building it again |
| `live::Looks::look(…)`, `Waiting`, `Why`, `Report`, `Reports` | application | Use case: one look, with verifying, comparing, checking, and writing; what waits and why; what is due to be told |
| `live::Turns` | application | Whether the follower looks or tidies next, and when. Pure |
| `live::Following::{after(Event, now), next}` | application | When to fetch. Pure |
| `live::changes(before, after, alike) -> Result<Vec<ContentChange>, IndexError>` | application | What visitors could find different between two `Published` states at their moments; `alike`: both have the same configuration |
| `live::Before`, `serving::former_site` | application | What a start compares with; the state of the noted commit, built again |
| `Live<L: Shared<_>>`, `serving::Current` | application | `now() -> Arc<Site>`; `Server::run` takes a `Current` in place of the answers |
| `RenderedItems::without(&self, changed) -> Self` | application | Port, extended: a store of its own with what may stay |
| `KeptSitemap::keep(now, going)` | application | Gives up between two groups when `going` says so |
| `ToldStore` | application | Port, new: `read() -> Result<Option<Told>, ToldError>`, `write(&Told)`: the former or the new note after any end |
| `EventBus::changed(…)`; `started`, `stopping` with a `Reading` | application | |
| `FileTold` | adapter-ops | `ToldStore` in a file; readable by its owner only |
| `Notices`, `Server::taking` | adapter-http | The key of the sender, and who is woken by a right notice |
| `CommitFiles::at(&self, commit)` | adapter-git | The same repository and cache at another commit |

New suites in `testkit`: `told_store`, `index_update`, and parts for `remote_heads`, the limit of time, `tidy`, `without`. Each port keeps its fake.
