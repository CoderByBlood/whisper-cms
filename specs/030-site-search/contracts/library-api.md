# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Crate | Contract |
| ---- | ----- | -------- |
| `search::Language::{new, has_rules, as_str}` | domain, new | Refuses what is no code. Pure |
| `search::ItemWords::of(texts, language)` | domain, new | The words of an item. Equal texts give equal words on every platform |
| `search::SearchTerms::read(typed, language)` | domain, new | Never fails and never takes more than the limits; says what it ignored |
| `search::rank` | domain, new | Matches and scores visible items. Whole numbers only |
| `RenderedContent::text` | application, new | What the final HTML says, descriptions of images included. `ContentMarkup` does not change (research R6) |
| `IndexRebuild::put` | application, port changed | Gets the words of the item as a second parameter, and keeps them. Conformance suite `index_store` extended |
| `ContentIndex::search(&self, moment, &Search, offset, limit)` | application, port, new method | One page of the items that match, best or newest first, and the number of all. Counts only what is visible at `moment`. The index finds matches; `domain::search::rank` scores them, in every implementation |
| `IndexRebuild::put_content(&mut self, &ContentId, &StoredContent)` | application, port, new method | Keeps the final HTML of an item |
| `ContentIndex::content(&self, &ContentId)` | application, port, new method | The stored HTML and the moment from which it is right; `None` for an unknown item |
| `SiteView::rendered` | application, behaviour as before | Memory, else the stored HTML if it is right at the moment, else rendering. The same bytes in each case |
| `IndexStore::open(&self)` | application, port, contract changed | Works while another process has the index open or rebuilds it, and gives the last whole state. No longer fails with `InUse` |
| `IndexStore::rebuild(&self, types: &ContentTypes)` | application, port, changed | `InUse` only while another rebuild runs, in this process or another. Readers never prevent it. The types, those of the build that is committed, are given at the start: the engine cannot read back what it has not committed, so each item is written with its lists at once (approved 2026-12-24) |
| `adapter_index::SiteIndex` | adapter-index, replaces `RedbIndex` | The index in a folder. `INDEX_FILE` and `file()` go; tests damage or delete the folder |
| `search::search(&Visitors, &SearchQuestion, &SearchPlaces, &impl Metrics)` | application, new | The use case for the page, lookups, and the command. Errors: `SearchError` |
| `search::search_site`, `search::review_language` | application, new | The report of `whisper search`; the notice `search-without-rules` |
| `Answers::find(path, query, moment)` | application, changed | Knows the query. All other addresses ignore it, but for `/?s=` |

No new port. The suite runs against the fakes in `testkit` and the adapters.

**Suite `index_store`, new checks**: opening during a rebuild gives the state before it; a reader held through several rebuilds answers as at first; an index of several segments answers as one of one segment; the longest keys are found; searches, against a plain comparison of every item; stored HTML is given back byte for byte, and a damaged one is `Damaged`. The fake loses its switch for an index that another process holds open, and keeps the one for a rebuild that runs.

**Only `adapter-index`**: a second process reads during rebuilds; a killed rebuild; damage to each file of the index is reported, never a panic and never a wrong answer; old files are gone after a rebuild without readers, on Windows too.
