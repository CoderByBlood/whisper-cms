# Contract: Library API

| Item | Crate | Behavior |
| ---- | ----- | -------- |
| `discovery::{DiscoveryFile, SitemapFile, Section, Entry, EntryKind, Answered}` | domain | [Data model](../data-model.md). `DiscoveryFile::of(&RequestPath)` and `path()` are each other's inverse. Pure |
| `discovery::robots(rules, declared, sitemap) -> Robots` | domain | The text, which rules of extensions it has, and which were left out and why. Pure; always valid; below 500 KiB |
| `discovery::{SitemapWriter, sitemap_index}` | domain | Write entries as XML, escaped, and say when a file is full. Pure |
| `RenderedContent::plain_text(limit) -> (String, bool)` | domain | The text without markup, with one space or line break where a block ends. Total |
| `Environments::public` | domain | FR-015 |
| `SitemapStore` | application | Port. `made() -> Result<Option<Made>>`; `file(&Fingerprint, Timestamp, &SitemapFile) -> Result<Stored>`, which is `NoSitemap` unless the set was made with that key and for a moment that is not after this one, `NoFile`, or `File` with its tag and length; `text(&SitemapFile, &tag) -> Result<Option<Self::Text>>` reads its text bit by bit, `None` once another sitemap has another text; `write() -> Result<Self::Writing>`. Reads give the last set that was committed, whole. `InUse` while the index is rebuilt or written |
| `SitemapWriting` | application | Port. `put(&SitemapFile, &str)`, then `commit(self, &Made)`, which takes the place of the former set at once and durably. Dropped without it, nothing changes |
| `discovery::write(view, filters, store, key, moment) -> Result<Made, _>` | application | Use case: R3 to R5 |
| `discovery::due(made, key, now) -> Due` | application | R2's table: nothing until, write and serve, write and do not serve. Pure |
| `SitemapFilters` | application | Trait: `asked(event)`, the extensions in their order; `ask(extension, event, items, at) -> Result<Answered, Unanswered>`; `find(address, at)`, what visitors find there. `SiteFilters` implements it with the event bus and a `SitemapContent` |
| `discovery::KeptSitemap` | application | `new(…)`, and `keep(now) -> Duration`: writes when something is due, and says how long to wait |
| `SiteReader::apart` | application | A reader of the index of its own, for filters (`ReadApart`) |
| `CostlyPlaces`, `Surroundings::clock`, `Spent` | application | No more invocations at once than processors; time by the clock beside processor time (AD-158) |
| `content::site_icon`, `SiteIcon`, `ServedDiscovery::with_icon` | application, domain | The icon with the sizes that there are; `None` if it cannot be used |
| `Reading` | application | Trait: makes the `Surroundings` of one call. `Answers::reading(&finding, moment)` |
| `RequestPhases::{propose, answer, endpoint}` | application | Get a `Reading` as well |
| `content::Asking` | application | Was `themes::lookup::Asking`; for themes and plugins |
| `Place::{Text, Unwritten}`, `Answer::{Text, Unwritten}` | application | `Text` has a `TextFile`: `Sitemap`, which `Answers::open_sitemap` opens, or `Robots` with its text; `Answer::Unwritten` says how long to wait |
| `DiscoveryFiles`, `SiteConfiguration::{discovery_files, kept_out}` | domain | Which of the files a site has, in every environment, and why search engines are kept out. Pure |
| `ServedDiscovery` | application | What a running server answers crawlers; robots.txt is made once |
| `Resolution::File(DiscoveryFile)` | domain | For `whisper address resolve` |
| `InsertionMarkup::places` | application | `PagePlaces` gets `canonical`: where each such link of the head is |
| `check_content` | application | Also checks the icon; its markup is a `PictureReader` too |

`SitemapStore` has a fake and a conformance suite in `testkit`: old set until the commit, whole afterwards, nothing after a drop, beside readers of the content, after a rebuild, while locked. The suite of `Surroundings` gets the lookups of plugins, and the fakes and suites of `InsertionMarkup` and `Sandbox` their new parts.
