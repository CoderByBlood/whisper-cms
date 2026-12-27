//! Answers every kind of route, asks every lookup, and shows each value it receives as `name=value`: an
//! absent value is `null`. The AssemblyScript fixture of the same name shows the same lines
//! (specs/025-theme-runtime SC-009).

use serde::Serialize;
use whispercms::theme::{
    Answer, Around, Feed, Feeds, FieldValue, Item, Items, Link, Listing, ListingLink, LookupError,
    Medium, MenuEntry, PostsPage, Request, Site, SiteFacts, Term, Test,
};

/// Values of each kind that a template can get.
#[derive(Serialize)]
struct Shown<'a> {
    text: &'a str,
    nothing: Option<&'a str>,
    yes: bool,
    whole: i64,
    part: f64,
    site: &'a SiteFacts,
    list: Vec<&'a str>,
}

/// The values, as lines.
#[derive(Default)]
struct Said(Vec<String>);

impl Said {
    fn say(&mut self, name: &str, value: impl ToString) {
        self.0.push(format!("{name}={}", value.to_string()));
    }

    fn optional(&mut self, name: &str, value: Option<impl ToString>) {
        let value = value.map(|value| value.to_string());
        self.say(name, value.unwrap_or_else(|| "null".to_owned()));
    }

    fn link(&mut self, name: &str, link: Option<&Link>) {
        self.optional(
            &format!("{name}.title"),
            link.map(|link| link.title.as_str()),
        );
        let address = link.and_then(|link| link.address.as_deref());
        self.optional(&format!("{name}.address"), address);
    }

    fn term(&mut self, name: &str, term: &Term) {
        self.optional(&format!("{name}.taxonomy"), term.taxonomy.as_deref());
        self.say(&format!("{name}.name"), &term.name);
        self.say(&format!("{name}.slug"), &term.slug);
        self.say(&format!("{name}.path"), &term.path);
        self.optional(&format!("{name}.description"), term.description.as_deref());
        self.say(&format!("{name}.address"), &term.address);
        for parent in &term.parents {
            self.term(&format!("{name}.parent"), parent);
        }
    }

    fn field(&mut self, name: &str, value: &FieldValue) {
        match value {
            FieldValue::Bool(value) => self.say(name, value),
            FieldValue::Integer(value) => self.say(name, value),
            FieldValue::Decimal(value) => self.say(name, value),
            FieldValue::Text(value) => self.say(name, value),
            FieldValue::List(values) => {
                for value in values {
                    self.field(name, value);
                }
            }
            FieldValue::Link(link) => self.link(name, Some(link)),
        }
    }

    fn medium(&mut self, name: &str, medium: &Medium) {
        self.optional(&format!("{name}.address"), medium.address.as_deref());
        self.optional(&format!("{name}.alt"), medium.alt.as_deref());
        self.say(
            &format!("{name}.decorative"),
            medium.decorative == Some(true),
        );
        self.optional(&format!("{name}.caption"), medium.caption.as_deref());
        self.say(&format!("{name}.name"), &medium.name);
        self.optional(&format!("{name}.type"), medium.media_type.as_deref());
        self.optional(&format!("{name}.size"), medium.size);
        self.say(&format!("{name}.width"), medium.width.unwrap_or(0));
        self.say(&format!("{name}.height"), medium.height.unwrap_or(0));
        for variant in &medium.variants {
            self.say(
                &format!("{name}.variants.{}", variant.width),
                &variant.address,
            );
        }
    }

    fn item(&mut self, name: &str, item: &Item) {
        self.say(&format!("{name}.kind"), &item.kind);
        self.say(&format!("{name}.type"), &item.type_name);
        self.say(&format!("{name}.title"), &item.title);
        self.optional(&format!("{name}.address"), item.address.as_deref());
        self.say(&format!("{name}.slug"), &item.slug);
        self.optional(&format!("{name}.date"), item.date.as_deref());
        self.optional(&format!("{name}.updated"), item.updated.as_deref());
        self.say(&format!("{name}.author"), &item.author);
        if let Some(address) = &item.author_address {
            self.say(&format!("{name}.author_address"), address);
        }
        self.optional(&format!("{name}.excerpt"), item.excerpt.as_deref());
        self.say(&format!("{name}.sticky"), item.sticky == Some(true));
        self.optional(&format!("{name}.image"), item.image.as_deref());
        for medium in &item.picture {
            self.medium(&format!("{name}.picture"), medium);
        }
        for medium in &item.gallery {
            self.medium(&format!("{name}.gallery"), medium);
        }
        for medium in &item.attachments {
            self.medium(&format!("{name}.attachments"), medium);
        }
        for (field, media) in &item.media {
            for medium in media.all() {
                self.medium(&format!("{name}.media.{field}"), medium);
            }
        }
        self.link(&format!("{name}.parent"), item.parent.as_ref());
        for parent in &item.parents {
            self.link(&format!("{name}.parents"), Some(parent));
        }
        for (taxonomy, terms) in &item.terms {
            for term in terms {
                self.term(&format!("{name}.terms.{taxonomy}"), term);
            }
        }
        for (field, value) in &item.fields {
            self.field(&format!("{name}.fields.{field}"), value);
        }
        self.say(&format!("{name}.body"), item.body.is_some());
        if let Some(identity) = &item.identity {
            self.say(&format!("{name}.identity"), identity);
            self.say(&format!("{name}.summary"), item.summary.is_some());
        }
    }

    fn listing(&mut self, name: &str, listing: &Listing) {
        for item in &listing.items {
            self.item(&format!("{name}.items"), item);
        }
        self.say(&format!("{name}.page"), listing.page);
        self.say(&format!("{name}.pages"), listing.pages);
        self.say(&format!("{name}.total"), listing.total);
        self.optional(&format!("{name}.first"), listing.first.as_deref());
        self.optional(&format!("{name}.previous"), listing.previous.as_deref());
        self.optional(&format!("{name}.next"), listing.next.as_deref());
        self.optional(&format!("{name}.last"), listing.last.as_deref());
        self.optional(&format!("{name}.type"), listing.type_name.as_deref());
        if let Some(term) = &listing.term {
            self.term(&format!("{name}.term"), term);
        }
        self.optional(&format!("{name}.author"), listing.author.as_deref());
        if let Some(date) = listing.date {
            self.say(&format!("{name}.date.year"), date.year);
            self.say(&format!("{name}.date.month"), date.month.unwrap_or(0));
            self.say(&format!("{name}.date.day"), date.day.unwrap_or(0));
        }
        if let Some(posts) = &listing.posts_page {
            self.posts_page(&format!("{name}.posts_page"), posts);
        }
    }

    fn posts_page(&mut self, name: &str, page: &PostsPage) {
        self.say(&format!("{name}.title"), &page.title);
        self.say(&format!("{name}.address"), &page.address);
        self.say(&format!("{name}.body"), page.body.is_some());
    }

    fn around(&mut self, name: &str, around: &Around) {
        for (side, item) in [("older", &around.older), ("newer", &around.newer)] {
            match item {
                Some(item) => self.item(&format!("{name}.{side}"), item),
                None => self.say(&format!("{name}.{side}"), "null"),
            }
        }
    }

    fn listings(&mut self, listings: &[ListingLink]) {
        for one in listings {
            self.say("listings.type", &one.type_name);
            self.say("listings.name", &one.name);
            self.say("listings.address", &one.address);
        }
    }

    fn menu(&mut self, name: &str, entries: &[MenuEntry]) {
        for entry in entries {
            self.say(&format!("{name}.label"), &entry.label);
            self.optional(&format!("{name}.address"), entry.address.as_deref());
            self.say(&format!("{name}.current"), entry.current);
            self.say(&format!("{name}.above_current"), entry.above_current);
            self.menu(&format!("{name}.below"), &entry.below);
        }
    }

    fn feeds(&mut self, name: &str, feeds: Option<&Feeds>) {
        self.optional(&format!("{name}.rss"), feeds.map(|feeds| &feeds.rss));
        self.optional(&format!("{name}.atom"), feeds.map(|feeds| &feeds.atom));
    }

    fn feed(&mut self, feed: &Feed) {
        self.say("feed.format", feed.format.as_str());
        self.say("feed.of", &feed.of);
        self.optional("feed.title", feed.title.as_deref());
        self.say("feed.description", feed.description.is_some());
        self.optional("feed.address", feed.address.as_deref());
        self.say("feed.self", &feed.own_address);
        self.say("feed.identity", &feed.identity);
        self.optional("feed.updated", feed.updated.as_deref());
        self.optional("feed.type", feed.type_name.as_deref());
        if let Some(term) = &feed.term {
            self.term("feed.term", term);
        }
        self.optional("feed.author", feed.author.as_deref());
        for item in &feed.items {
            self.item("feed.items", item);
        }
    }

    fn request(&mut self, request: &Request) {
        self.say("route", &request.route);
        self.say("method", &request.method);
        self.say("path", &request.path);
        self.say("status", &request.status().unwrap_or(0).to_string());
        self.say("moment", &request.moment);
        self.say("found", &request.found);
        self.say("cut", request.cut.join(","));
        for (name, values) in &request.query {
            self.say(&format!("query.{name}"), values.join(","));
        }
        self.optional("query q", request.query("q"));
        for (name, value) in &request.segments {
            self.say(&format!("segments.{name}"), value);
        }
        self.optional("segment what", request.segment("what"));
        let headers = &request.headers;
        self.optional("headers.accept", headers.accept.as_deref());
        self.optional(
            "headers.accept-language",
            headers.accept_language.as_deref(),
        );
        self.optional("headers.content-length", headers.content_length.as_deref());
        self.optional("headers.content-type", headers.content_type.as_deref());
        self.optional(
            "headers.if-modified-since",
            headers.if_modified_since.as_deref(),
        );
        self.optional("headers.if-none-match", headers.if_none_match.as_deref());
        self.optional("headers.origin", headers.origin.as_deref());
        self.optional("headers.referer", headers.referer.as_deref());
        self.optional("headers.user-agent", headers.user_agent.as_deref());
        self.say("site.title", &request.site.title);
        self.optional("site.description", request.site.description.as_deref());
        self.say("site.address", &request.site.address);
        self.say("site.home", &request.site.home);
        self.say("site.time_zone", &request.site.time_zone);
        self.optional("site.language", request.site.language.as_deref());
        self.optional("site.search", request.site.search.as_deref());
        self.feeds("site.feeds", request.site.feeds.as_ref());
    }

    /// What `items` gives, and whether it may be looked up.
    fn items(&mut self, site: &impl Site, name: &str, items: &Items) -> bool {
        let listing = site.items(items);
        match &listing {
            Ok(listing) => self.listing(name, listing),
            Err(LookupError::NoSearch) => self.say(name, "no search"),
            Err(_) => self.say(name, "refused"),
        }
        listing.is_ok()
    }
}

fn start(host: &impl whispercms::Host) {
    let _ = host.info("the parity theme is ready");
}

/// Shows the request and what was found.
fn show(request: &Request, site: &impl Site) -> Answer {
    let mut said = Said::default();
    said.request(request);
    let found = site.found();
    said.say("found.kind", found.kind());
    said.say("found.front", found.front());
    said.optional("found.search", found.search());
    said.feeds("found.feeds", found.feeds());
    let mut answer = Answer::hierarchy().value("found", "found");
    if let Some(item) = found.clone().item() {
        said.item("item", &item);
        answer = answer.with("item", &item);
    }
    if let Some(listing) = found.listing() {
        said.listing("listing", &listing);
        answer = answer.with("list", &listing);
    }
    answer.with("said", said.0)
}

/// Shows the request and the feed that was found, in a feed.
fn atom(request: &Request, site: &impl Site) -> Answer {
    let mut said = Said::default();
    said.request(request);
    let found = site.found();
    said.say("found.kind", found.kind());
    said.feeds("found.feeds", found.feeds());
    let feed = found.feed();
    if let Some(feed) = &feed {
        said.feed(feed);
    }
    Answer::feed("atom.xml")
        .with("feed", &feed)
        .with("said", said.0)
}

/// Characters that an SDK writes in another way, and those next to them, each after none to three others:
/// that of AssemblyScript handles four units of UTF-16 at a time.
fn everywhere() -> String {
    let special = "\"\\\u{1f} !#[]~\u{80}é\u{1f600}";
    let mut text = String::new();
    for one in special.chars() {
        for before in 0..4 {
            while text.encode_utf16().count() % 4 != before {
                text.push('a');
            }
            text.push(one);
        }
    }
    text
}

/// Does what the address says.
fn ask(request: &Request, site: &impl Site) -> Answer {
    let mut said = Said::default();
    let mut answer = Answer::page("page");
    match request.segment("what").unwrap_or_default() {
        "item" => {
            let item = site.item("/2026/12/second/").ok().flatten();
            if let Some(item) = &item {
                said.item("item", item);
            }
            answer = answer.with("item", &item);
            said.say("missing", site.item("/nothing/") == Ok(None));
            said.optional("asset", site.asset("site.css"));
            said.optional("no asset", site.asset("nothing.css"));
        }
        "items" => {
            let fields = Items::of("recipes")
                .field("servings", Test::AtLeast, 2)
                .field("price", Test::AtMost, 9.75)
                .field("vegetarian", Test::Is, true)
                .field("servings", Test::Is, 4);
            said.items(site, "fields", &fields);
            let tagged = Items::of("recipes").field("labels", Test::Contains, "hot");
            said.items(site, "contains", &tagged);
            said.items(site, "least", &Items::of("recipes").ascending("servings"));
            let most = Items::of("recipes")
                .descending("servings")
                .per_page(1)
                .page(2);
            said.items(site, "most", &most);
            said.items(site, "author", &Items::of("post").author("ana"));
            said.items(site, "date", &Items::of("post").date("2026-12"));
            let bodies = Items::of("post").term("categories", "guides").with_bodies();
            if said.items(site, "bodies", &bodies) {
                answer = answer.value("bodies", "lookup.7.items");
            }
            said.items(site, "unknown", &Items::of("nothing"));
        }
        "words" => {
            let posts = || Items::of("post").words("one");
            said.items(site, "best", &posts());
            said.items(site, "newest", &posts().newest());
            let few = Items::all().words("one \"the\" -third").per_page(1).page(2);
            said.items(site, "all", &few);
            said.items(site, "in term", &posts().term("categories", "guides"));
            said.items(site, "by author", &posts().author("ana"));
            said.items(site, "in time", &Items::all().words("one").date("2026-12"));
            let fields = Items::of("recipes")
                .words("soup")
                .field("servings", Test::AtLeast, 2);
            if said.items(site, "with fields", &fields.with_bodies()) {
                answer = answer.value("bodies", "lookup.7.items");
            }
            said.items(site, "nothing", &Items::all().words("nowhere"));
        }
        "links" => {
            let around = site.around("/2026/12/second/").ok().flatten();
            if let Some(around) = &around {
                said.around("around", around);
            }
            answer = answer.with("item", &around.and_then(|around| around.older));
            said.say("no item", site.around("/nothing/") == Ok(None));
            said.say("no date", site.around("/about/") == Ok(None));
            let listings = site.listings().unwrap_or_default();
            said.listings(&listings);
            answer = answer.with("listings", &listings);
            said.items(site, "top", &Items::of("page").below("/"));
            let below = Items::of("page").below("/about/").per_page(1);
            said.items(site, "below", &below);
            said.items(site, "below nothing", &Items::of("page").below("/nothing/"));
        }
        "menus" => {
            for (name, state) in &request.menus {
                said.say(&format!("menus.{name}.assigned"), state.assigned);
                said.say(&format!("menus.{name}.entries"), state.entries);
            }
            let primary = site.menu("primary").ok().flatten();
            said.menu("primary", primary.as_deref().unwrap_or_default());
            answer = answer.with("primary", &primary);
            let footer = site.menu("footer").ok().flatten();
            said.optional("footer", footer.map(|entries| entries.len()));
            said.say("no location", site.menu("nowhere") == Ok(None));
        }
        "many" => {
            for _ in 0..20 {
                let _ = site.items(&Items::of("page"));
            }
            let refused = site.items(&Items::of("page")).err();
            said.optional("refused", refused.map(|error| error.to_string()));
        }
        "values" => {
            let everywhere = everywhere();
            let list = vec![
                "a \"quoted\" \\ text",
                "two\nlines\u{1}",
                "\u{1f600} é",
                &everywhere,
            ];
            answer = answer.with(
                "values",
                Shown {
                    text: "<b>",
                    nothing: None,
                    yes: true,
                    whole: -9_007_199_254_740_991,
                    part: 0.25,
                    site: &request.site,
                    list,
                },
            );
        }
        "status" => {
            answer = answer
                .status(410)
                .header("content-language", "pt")
                .header("x-robots-tag", "none");
        }
        "redirect" => return Answer::redirect("/about/"),
        "permanent" => return Answer::redirect("/about/").permanent(),
        _ => said.say("what", "unknown"),
    }
    answer.with("said", said.0)
}

whispercms::theme! {
    start: start,
    fallback: show,
    home: show,
    post: show,
    page: show,
    author_archive: show,
    date_archive: show,
    search: show,
    not_found: show,
    item("recipes"): show,
    listing("recipes"): show,
    archive("categories"): show,
    feed("atom"): atom,
    address("/ask/{what}/"): ask,
}
