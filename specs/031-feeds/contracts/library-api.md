# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Crate | Contract |
| ---- | ----- | -------- |
| `feed::{FeedFormat, FeedOf, Feed}` | domain, new | A feed: what it lists and its format. `FeedOf` cannot be a page, an item, a date, or a search |
| `RequestPath::split_feed(&self, base)` | domain, new | The path before the ending, the format, and whether the ending is the canonical one; `None` for no feed. Pure |
| `feed::Identity::{of_item, of_feed, of_address}` | domain, new | Equal for equal site, kind, and file, on every platform. `as_str` is the `urn:uuid:` |
| `feed::Element::check`, `feed::ELEMENTS` | domain, new | The table; which place, format, sort of value, and number each has |
| `html::whole(html, origin, own)` | domain, new | Cleaned HTML whose addresses are whole. Text outside those attributes is unchanged, byte for byte |
| `Target::Feed`, `Addresses::feed`, `Reserved::Feed` | domain | As for other targets |
| `PageKind::Feed`, `RouteTarget` | domain | `feed`, `feed:<format>`, each with an address or without |
| `Permalinks.feeds` | domain | `None` when feeds are off |
| `Visitors::resolve` | application, changed | Feeds, by the rules of research R1 |
| `Visitors::entries(&FeedOf, limit)` | application, new | The newest visible items with a date, as index items, in the order of research R2 |
| `feeds::make(…)` | application, new | The use case: from `Wanted`, a feed and a moment, to a finished feed, the theme's or the built-in one. `FeedError`: `Busy`, when there was no place in time; `Unread`, when the index cannot be read. A theme that fails at an address of its own, where there is no built-in feed, gives `Answer::ThemeFailed`, or `ThemeUnavailable` if it may work again soon. `Answer::NoFeed` is for a status that a plugin proposes in place of a feed |
| `FeedMarkup::check(&self, feed, rules) -> Result<CheckedFeed, FeedFault>` | application, **new port** | The rules of [the host interface](host-interface.md#themes). `FeedFault` has the rule, line, and column. Never fails otherwise, whatever the text. A `CheckedFeed` also has its places |
| `FeedMarkup::feed_places` | application, new port | The places in a checked feed, and what is there already |
| `FeedMarkup::insert(&self, &CheckedFeed, &[Placed]) -> Inserted` | application, provided by the port | The feed with what goes in, a decision on each, and `rest`, the part of the feed that is to be checked again. Places that are known already are given in `Adding`. The same input gives the same bytes |
| `TemplateEngine::compile` | application, port, extended | Files of either sort, XML or HTML. Conformance suite `templates` extended |
| `Shown` | application, changed | Also a feed, with its format |
| `Event::{request, answering, sent}` | domain, changed | Also the format of a feed |

`InsertionMarkup` needs `FeedMarkup`, and the adapter's `Markdown` implements both. `FeedMarkup` has a fake and a conformance suite `feed_markup` in `testkit`. The suite runs against both: a correct feed of each format, one broken feed for each rule, each element of the table, conflicts, prefixes that the feed uses for something else, sizes, and random texts. The fake has a small reader of its own, so tests that make feeds have a second opinion.
