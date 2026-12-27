//! What was found and what lookups give, as the host writes it (specs/025-theme-runtime
//! data-model.md *The data that a theme gets*).

use whispercms::feed::Format;
use whispercms::theme::{
    Answer, Around, FieldValue, Found, Html, Item, Items, Link, Listing, ListingLink, LookupError,
    Media, Medium, MenuEntry, MenuState, Period, PostsPage, Request, Site, Term, Variant, route,
};
use whispercms::{Host, Level, Recorder};

/// A site whose request and whose found data are both `0`, and which writes to a recorder.
struct Given(&'static str, Recorder);

impl Host for Given {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.1.write(level, text)
    }
    fn read(&self, into: &mut [u8]) -> i32 {
        self.1.read(into)
    }
    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        self.1.write_lookup(lookup)
    }
    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        self.1.read_lookup(into)
    }
}

impl Site for Given {
    fn read_request(&self, into: &mut [u8]) -> i32 {
        self.read_found(into)
    }
    fn read_found(&self, into: &mut [u8]) -> i32 {
        let data = self.0.as_bytes();
        if let Some(room) = into.get_mut(..data.len()) {
            room.copy_from_slice(data);
        }
        i32::try_from(data.len()).unwrap_or(-1)
    }
    fn read_asset(&self, name: &str, into: &mut [u8]) -> i32 {
        self.1.read_asset(name, into)
    }
    fn answer(&self, answer: &[u8]) -> i32 {
        self.1.answer(answer)
    }
}

fn found(json: &'static str) -> Found {
    let site = Given(json, Recorder::new());
    let found = site.found();
    assert_eq!(site.1.lines(), []);
    found
}

#[test]
fn a_request_that_cannot_be_read_is_not_answered() {
    fn handler(_: &Request, _: &Given) -> Answer {
        Answer::page("index")
    }
    let site = Given("[1]", Recorder::new());
    assert!(route(&site, 0, 0, &[handler]).is_err());
    assert_eq!(site.1.answers(), Vec::<Vec<u8>>::new());
    let lines = site.1.lines();
    assert!(
        lines[0].1.starts_with("route 0 could not be answered: "),
        "{lines:?}"
    );
}

#[test]
fn an_item_has_every_field_that_the_host_gives() {
    let found = found(
        r#"{"kind":"item","new":1,"item":{"address":"/recipes/soup/","author":"ana",
        "body":{"$value":"found.item.body"},"date":"2026-01-02T00:00:00Z","excerpt":"Short.",
        "fields":{"vegan":true,"servings":4,"rating":4.5,"cuisine":"thai","with":["lime","rice"],
        "best":{"address":"/recipes/curry/","title":"Curry"}},"image":"/media/a.jpg","kind":"item",
        "parent":{"address":"/about/","title":"About"},"slug":"soup","sticky":false,"new":[],
        "terms":{"tags":[{"address":"/tag/new/","name":"New","path":"new","slug":"new"}]},
        "title":"Soup","type":"recipes","updated":"2026-01-05T00:00:00Z"}}"#,
    );
    assert_eq!(found.kind(), "item");
    assert_eq!(found.clone().listing(), None);
    let item = found.item().unwrap();
    let text = |text: &str| Some(text.to_owned());
    let link = |title: &str, address| Link {
        title: title.to_owned(),
        address: text(address),
    };
    assert_eq!(
        (item.type_name.as_str(), item.sticky),
        ("recipes", Some(false))
    );
    assert_eq!(
        (item.date, item.image),
        (text("2026-01-02T00:00:00Z"), text("/media/a.jpg"))
    );
    assert_eq!(item.parent, Some(link("About", "/about/")));
    assert_eq!(item.body, Some(Html::example("found.item.body")));
    let tag = Term {
        name: "New".to_owned(),
        slug: "new".to_owned(),
        path: "new".to_owned(),
        address: "/tag/new/".to_owned(),
        ..Term::default()
    };
    assert_eq!(item.terms["tags"], [tag]);
    let list = ["lime", "rice"].map(|one| FieldValue::Text(one.to_owned()));
    let fields: Vec<_> = item.fields.into_values().collect();
    let expected = [
        FieldValue::Link(link("Curry", "/recipes/curry/")),
        FieldValue::Text("thai".to_owned()),
        FieldValue::Decimal(4.5),
        FieldValue::Integer(4),
        FieldValue::Bool(true),
        FieldValue::List(list.to_vec()),
    ];
    assert_eq!(fields, expected);
}

#[test]
fn a_listing_knows_its_pages_and_what_it_is_of() {
    let archive = found(
        r#"{"items":[{"title":"A"}],"kind":"archive","next":"/category/a/page/3/","page":2,"pages":3,
        "previous":"/category/a/","term":{"address":"/category/a/","description":"First.","name":"A",
        "parents":[],"path":"a","slug":"a","taxonomy":"categories"},"total":25}"#,
    );
    assert_eq!(archive.clone().item(), None);
    let list = archive.listing().unwrap();
    assert_eq!((list.page, list.pages, list.total), (2, 3, 25));
    assert_eq!(list.next.as_deref(), Some("/category/a/page/3/"));
    assert_eq!(list.term.unwrap().taxonomy.as_deref(), Some("categories"));
    let days =
        found(r#"{"items":[],"kind":"date-archive","date":{"year":2026,"month":1},"total":0}"#);
    let period = Period {
        year: 2026,
        month: Some(1),
        day: None,
    };
    assert_eq!(days.listing().unwrap().date, Some(period));
}

#[test]
fn an_answer_can_leave_the_template_to_whispercms() {
    let left = Answer::hierarchy().value("post", "found.item");
    let named = Answer::page("single-post").value("post", "found.item");
    assert_ne!(left, named);
    assert_ne!(format!("{left:?}"), format!("{named:?}"));
}

#[test]
fn the_front_page_and_the_posts_page_are_known() {
    let welcome = found(r#"{"front":true,"item":{"title":"Welcome"},"kind":"page"}"#);
    assert_eq!(welcome, Found::of_item("page", named("Welcome")).at_front());
    let posts = |json| {
        let found = found(json);
        assert!(!found.front(), "{json}");
        found.listing().unwrap().posts_page
    };
    let first = posts(
        r#"{"items":[],"kind":"home","posts_page":{"address":"/news/",
        "body":{"$value":"found.posts_page.body"},"title":"News"}}"#,
    );
    let page = PostsPage {
        title: "News".to_owned(),
        address: "/news/".to_owned(),
        body: Some(Html::example("found.posts_page.body")),
    };
    assert_eq!(first.as_ref(), Some(&page));
    let second = posts(
        r#"{"items":[],"kind":"home","page":2,"posts_page":{"address":"/news/","title":"News"}}"#,
    );
    assert_eq!(second, Some(PostsPage { body: None, ..page }));
    assert_eq!(posts(r#"{"items":[],"kind":"home"}"#), None);
}

#[test]
fn nothing_was_found_at_an_address_of_the_theme_s_own() {
    for json in [r#"{"kind":"address"}"#, r#"{"kind":"not-found"}"#] {
        let found = found(json);
        assert_eq!(
            (found.clone().item(), found.listing()),
            (None, None),
            "{json}"
        );
    }
}

/// A later host may write what this SDK does not know: then there is nothing, and the log says so.
#[test]
fn what_cannot_be_read_is_nothing_and_is_told() {
    for json in ["", "7", r#"{"kind":"home","items":7}"#] {
        let site = Given(json, Recorder::new());
        assert_eq!(site.found(), Found::default());
        let lines = site.1.lines();
        assert_eq!(lines.len(), 1, "{json}");
        assert!(lines[0].1.starts_with("the host's data is malformed: "));
    }
}

fn named(title: &str) -> Item {
    Item {
        title: title.to_owned(),
        ..Item::default()
    }
}

#[test]
fn a_recorder_has_the_content_that_a_test_gives() {
    let listing = Listing {
        items: vec![named("A")],
        page: 1,
        pages: 1,
        total: 1,
        ..Listing::default()
    };
    let found = Found::of_listing("home", listing);
    let posts = ["A", "B", "C"].map(named).to_vec();
    let site = Recorder::new()
        .with_found(&found)
        .with_item("/about/", named("About"))
        .with_items("post", posts)
        .with_asset("site.css", "/assets/site.css?v=1");
    assert_eq!(site.found(), found);
    assert_eq!(site.item("/about/"), Ok(Some(named("About"))));
    assert_eq!(site.item("/none/"), Ok(None));
    assert_eq!(
        site.asset("site.css").as_deref(),
        Some("/assets/site.css?v=1")
    );
    assert_eq!(site.asset("other.css"), None);
    let second = site.items(&Items::of("post").per_page(2).page(2)).unwrap();
    assert_eq!(
        (second.items, second.pages, second.total),
        (vec![named("C")], 2, 3)
    );
    let past = site.items(&Items::of("post").page(9)).unwrap();
    assert_eq!((past.items.len(), past.total), (0, 3));
    assert_eq!(site.items(&Items::of("recipes")), Ok(Listing::default()));
    let denied = Recorder::new().denying_content();
    assert_eq!(denied.items(&Items::of("post")), Err(LookupError::Denied));
    let over = Recorder::new().over_lookups();
    assert_eq!(over.item("/"), Err(LookupError::TooMany));
    // Every kind together, and a site that cannot be searched.
    let all = Items::all().words("a");
    assert_eq!(site.items(&all).map(|list| list.total), Ok(3));
    for (site, error) in [
        (Recorder::new().without_search(), LookupError::NoSearch),
        (Recorder::new().with_busy_search(), LookupError::Busy),
    ] {
        assert_eq!(site.items(&all), Err(error));
        assert_eq!(site.items(&Items::of("post")), Ok(Listing::default()));
    }
}

/// specs/034-navigation-menus contracts/sdk.md.
#[test]
fn a_theme_knows_what_its_locations_have() {
    let asked = r#"{"menus":{"primary":{"assigned":true,"entries":5},"footer":{}}}"#;
    let request: Request = serde_json::from_str(asked).unwrap();
    let primary = MenuState {
        assigned: true,
        entries: 5,
    };
    assert_eq!(request.menus.get("primary"), Some(&primary));
    assert_eq!(request.menus.get("footer"), Some(&MenuState::default()));
    assert_eq!(request.menus.get("side"), None);
    let old = serde_json::to_string(&Request::example("/")).unwrap();
    assert!(!old.contains("menus"), "{old}");

    let below = MenuEntry {
        label: "Team".to_owned(),
        address: Some("/team/".to_owned()),
        current: true,
        ..MenuEntry::default()
    };
    let more = MenuEntry {
        label: "More".to_owned(),
        above_current: true,
        below: vec![below],
        ..MenuEntry::default()
    };
    let site = Recorder::new()
        .with_menu("primary", vec![more.clone()])
        .with_menu("footer", Vec::new());
    assert_eq!(site.menu("primary"), Ok(Some(vec![more])));
    assert_eq!(site.menu("footer"), Ok(Some(Vec::new())));
    assert_eq!(site.menu("side"), Ok(None));
    let denied = Recorder::new().denying_content();
    assert_eq!(denied.menu("primary"), Err(LookupError::Denied));
}

#[test]
fn a_recorder_answers_what_is_around_and_below_an_item_and_the_listings() {
    let around = Around {
        older: Some(named("First")),
        newer: None,
    };
    let news = ListingLink {
        type_name: "post".to_owned(),
        name: "News".to_owned(),
        address: "/news/".to_owned(),
    };
    let site = Recorder::new()
        .with_items("page", vec![named("About"), named("Team"), named("Jobs")])
        .with_around("/second/", around.clone())
        .with_below("/", vec![named("About")])
        .with_below("/about/", vec![named("Jobs"), named("Team")])
        .with_listings(vec![news.clone()]);
    assert_eq!(site.around("/second/"), Ok(Some(around)));
    assert_eq!(site.around("/about/"), Ok(None));
    assert_eq!(site.listings(), Ok(vec![news]));
    let titles = |address: &str| {
        let items = Items::of("page").below(address).per_page(1);
        let listing = site.items(&items).unwrap();
        let first = listing.items.first().map(|item| item.title.clone());
        (first.unwrap_or_default(), listing.total)
    };
    assert_eq!(titles("/"), ("About".to_owned(), 1));
    assert_eq!(titles("/about/"), ("Jobs".to_owned(), 2));
    assert_eq!(titles("/about/team/"), (String::new(), 0));
    let denied = Recorder::new().denying_content();
    assert_eq!(denied.around("/second/"), Err(LookupError::Denied));
    assert_eq!(denied.listings(), Err(LookupError::Denied));
}

#[test]
fn a_search_has_what_was_typed_and_a_listing() {
    let one = found(r#"{"items":[],"kind":"search","search":"<b> boats","page":1,"total":0}"#);
    assert_eq!((one.kind(), one.search()), ("search", Some("<b> boats")));
    assert_eq!(one.listing().map(|list| list.page), Some(1));
    assert_eq!(found(r#"{"items":[],"kind":"search"}"#).search(), None);
    let given = Found::of_search(Some("boats"), Listing::default());
    let site = Recorder::new().with_found(&given);
    assert_eq!(site.found(), given);
}

/// specs/031-feeds FR-019.
#[test]
fn a_listing_names_its_feeds_if_it_has_any() {
    let one = found(
        r#"{"items":[],"kind":"archive","feeds":{"rss":"/tag/a/feed/","atom":"/tag/a/feed/atom/"}}"#,
    );
    let feeds = one.feeds().unwrap();
    assert_eq!(feeds.rss, "/tag/a/feed/");
    assert_eq!(feeds.atom, "/tag/a/feed/atom/");
    let site = Recorder::new().with_found(&one);
    assert_eq!(site.found(), one);
    assert_eq!(found(r#"{"items":[],"kind":"date-archive"}"#).feeds(), None);
}

/// specs/031-feeds contracts/host-interface.md.
#[test]
fn a_feed_has_everything_that_the_host_gives() {
    let one = found(
        r#"{"kind":"feed","format":"atom","of":"term","title":"Wood","new":1,
        "description":{"$value":"found.description"},"address":"https://example.com/tag/wood/",
        "self":"https://example.com/tag/wood/feed/atom/","identity":"urn:uuid:1",
        "feeds":{"rss":"https://example.com/tag/wood/feed/","atom":"https://example.com/tag/wood/feed/atom/"},
        "updated":"2026-01-05T00:00:00Z","term":{"name":"Wood","path":"wood"},"items":[{"title":"Raft",
        "identity":"urn:uuid:2","summary":{"$value":"found.items.0.summary"},
        "body":{"$value":"found.items.0.body"}},{"title":"Boat"}]}"#,
    );
    assert_eq!(one.kind(), "feed");
    assert_eq!((one.clone().item(), one.clone().listing()), (None, None));
    assert!(one.feeds().is_some());
    let feed = one.clone().feed().unwrap();
    assert_eq!((feed.format, feed.of.as_str()), (Format::Atom, "term"));
    assert_eq!(
        (Format::Rss.as_str(), feed.format.as_str()),
        ("rss", "atom")
    );
    assert_eq!(feed.title.as_deref(), Some("Wood"));
    assert_eq!(feed.description, Some(Html::example("found.description")));
    assert_eq!(
        feed.address.as_deref(),
        Some("https://example.com/tag/wood/")
    );
    assert_eq!(feed.own_address, "https://example.com/tag/wood/feed/atom/");
    assert_eq!(feed.identity, "urn:uuid:1");
    assert_eq!(feed.updated.as_deref(), Some("2026-01-05T00:00:00Z"));
    assert_eq!(feed.term.map(|term| term.path).as_deref(), Some("wood"));
    assert_eq!((feed.type_name, feed.author), (None, None));
    let raft = &feed.items[0];
    assert_eq!(raft.identity.as_deref(), Some("urn:uuid:2"));
    assert_eq!(raft.summary, Some(Html::example("found.items.0.summary")));
    assert_eq!(raft.body, Some(Html::example("found.items.0.body")));
    assert_eq!(
        (&feed.items[1].identity, &feed.items[1].body),
        (&None, &None)
    );
    // As a native test gives it.
    let site = Recorder::new().with_found(&one);
    assert_eq!(site.found(), one);
    let made = Found::of_feed(one.clone().feed().unwrap());
    assert_eq!((made.kind(), made.feeds()), ("feed", None));
    let feeds = one.feeds().unwrap().clone();
    assert_eq!(made.with_feeds(feeds), one);
    // Without what every feed has, it is none, and there is a page as if nothing was found.
    let broken = Given(r#"{"kind":"feed","format":"json"}"#, Recorder::new());
    assert_eq!(broken.found().feed(), None);
    // One of the theme's own lists nothing.
    let own = found(
        r#"{"kind":"feed","format":"rss","of":"address","self":"https://example.com/podcast/","identity":"urn:uuid:3"}"#,
    );
    let own = own.feed().unwrap();
    assert_eq!(
        (own.format, own.items.len(), own.title),
        (Format::Rss, 0, None)
    );
}

/// An item goes back to the host as it came, its body by name.
#[test]
fn an_item_can_be_passed_on() {
    let item = Item {
        body: Some(Html::example("lookup.1.body")),
        ..named("A")
    };
    let answer = format!("{:?}", Answer::page("a").with("item", item));
    assert!(
        answer.contains(r#""body":{"$value":"lookup.1.body"}"#),
        "{answer}"
    );
    assert!(!answer.contains("null"), "{answer}");
}

/// specs/037-media-references contracts/host-interface.md: a medium with all of it, and with nearly nothing; and what a
/// handler passes on to its template is what the host gave.
#[test]
fn an_item_has_its_media() {
    /// A boat, as the host writes it.
    macro_rules! boat {
        () => {
            r#"{"address":"/media/boat.jpg","alt":"A boat","decorative":false,"caption":"At dawn","name":"boat.jpg",
            "type":"image/jpeg","size":12000,"width":800,"height":600,
            "variants":[{"address":"https://a.example/320/boat.jpg","width":320}]}"#
        };
    }
    let text = concat!(
        r#"{"kind":"post","item":{"picture":"#,
        boat!(),
        r#","gallery":["#,
        boat!(),
        r#",{"alt":"","decorative":true,"name":"line.svg"}],"attachments":[{"name":"map.pdf","new":1}],"media":{"cover":"#,
        boat!(),
        r#","signs":["#,
        boat!(),
        r#"],"none":[]}}}"#
    );
    let item = found(text).item().unwrap();
    let whole = Medium {
        address: Some("/media/boat.jpg".to_owned()),
        alt: Some("A boat".to_owned()),
        decorative: Some(false),
        caption: Some("At dawn".to_owned()),
        name: "boat.jpg".to_owned(),
        media_type: Some("image/jpeg".to_owned()),
        size: Some(12_000),
        width: Some(800),
        height: Some(600),
        variants: vec![Variant {
            address: "https://a.example/320/boat.jpg".to_owned(),
            width: 320,
        }],
    };
    let line = Medium {
        alt: Some(String::new()),
        decorative: Some(true),
        name: "line.svg".to_owned(),
        ..Medium::default()
    };
    let map = Medium {
        name: "map.pdf".to_owned(),
        ..Medium::default()
    };
    assert_eq!(item.picture, Some(whole.clone()));
    assert_eq!(item.gallery, [whole.clone(), line]);
    assert_eq!(item.attachments, [map]);
    assert_eq!(item.media["cover"], Media::One(Box::new(whole.clone())));
    assert_eq!(item.media["cover"].all(), std::slice::from_ref(&whole));
    assert_eq!(item.media["signs"], Media::List(vec![whole]));
    assert_eq!(item.media["none"].all(), []);
    let given: serde_json::Value = serde_json::from_str(&text.replace(",\"new\":1", "")).unwrap();
    let passed = serde_json::to_value(&item).unwrap();
    for name in ["picture", "gallery", "attachments", "media"] {
        assert_eq!(passed[name], given["item"][name], "{name}");
    }
    let bare = serde_json::to_value(Item::default()).unwrap();
    for name in ["picture", "gallery", "attachments", "media"] {
        assert_eq!(bare.get(name), None, "{name}");
    }
}

#[test]
fn a_theme_gets_the_text_of_an_item_and_what_is_shown() {
    fn all(site: &impl Site) -> [Result<Option<Item>, LookupError>; 3] {
        [site.shown(), site.shown_text(), site.item_text("/soup/")]
    }
    let soup = Item {
        address: Some("/soup/".to_owned()),
        ..Item::default()
    };
    let site = Recorder::new().with_shown(soup.clone());
    let [shown, text, _] = all(&site);
    assert_eq!((shown, text), (Ok(Some(soup.clone())), Ok(Some(soup))));
    assert_eq!(all(&Recorder::new()), [Ok(None), Ok(None), Ok(None)]);
}
