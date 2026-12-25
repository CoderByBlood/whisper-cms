# Contract: SDKs, Starter, Example

| Rust | AssemblyScript | What it does |
| ---- | -------------- | ------------ |
| `feed: f`, `feed("rss"): f` in `theme!` | exported `feed`; `routes` for one format | A handler for feeds |
| `feed("rss", "/podcast/"): f` | `routes` | A feed at an address of the theme's own |
| `found.feed()`: `Option<Feed>` with format, what it lists, title, addresses, identity, date | `found.feed` | What the feed is |
| `Item::{identity, summary, body}` | the same | An entry |
| `site.feeds`, `found.feeds()`: `Option<Feeds { rss, atom }>` | the same, `null` without | Addresses to link |
| `Answer::feed("feed.xml")` | `Answer.feed("feed.xml")` | An answer with an XML template |
| `event.feed: Option<Format>` | `event.feed` | Which format, on the events of requests |
| `host.propose(Insert::feed(Element::…))`, `Insert::entry(…)` | `propose.feed(…)`, `propose.entry(…)` | An element |
| `Insert::entry_text_start(Html::new(…))`, `entry_text_end` | `propose.entryText(…)` | HTML before or after a text |
| `.on_kind()`, `.below()`, `.only(Format::Rss)` | `When` | Conditions |

- `Element` has a function for each element of the table, such as `Element::enclosure(url, length, type)`, so that a missing attribute does not compile. Optional ones are added with `.attribute(…)`; a link to a hub is a function of its own, `hub`. An element of an entry in a feed's place, and a script in any of them, do not compile in Rust; `compile_fail` doctests show it. In AssemblyScript the host refuses them.
- `Answer::page` with a name that ends in `.xml` is refused by the host, and by native tests.
- Imports and routes decide the `host_interface` that a build writes: 0.3.8 only with something of this feature that a build can see. It cannot see that a plugin adds to feeds, so that plugin keeps `^0.3.2`, and an older host refuses those proposals.

**Starter theme**, both languages: the links in its layout, and a test for them. No route for feeds, so it has the built-in ones.

**Example of the guide**: a podcast theme with a declared type `episodes`, whose fields have the sound file, its length, and its duration; a route `feed:rss` for it; and `feed.xml`. Tests run it as it is written in the guide.
