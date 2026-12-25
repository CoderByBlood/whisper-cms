//! Makes the feeds of the site, one of its own at `/podcast/`, and, as the query `do` says, every
//! mistake.

use whispercms::theme::{Answer, Items, Request, Site};

fn any(request: &Request, _: &impl Site) -> Answer {
    Answer::page("page").with("title", &request.path)
}

fn atom(request: &Request, _: &impl Site) -> Answer {
    Answer::feed("atom.xml")
        .value("feed", "found")
        .value("items", "found.items")
        .with("title", &request.site.title)
        .with("now", &request.moment)
}

fn rss(request: &Request, _: &impl Site) -> Answer {
    let good = Answer::feed("mine.xml")
        .value("feed", "found")
        .value("items", "found.items")
        .with("title", &request.site.title);
    match request.query("do") {
        Some("trap") => panic!("told to"),
        Some("slow") => loop {
            std::hint::black_box(());
        },
        Some("nothing") => Answer::feed("none.xml"),
        Some("page") => Answer::redirect("nonsense"),
        Some("lie") => good.with("lie", "urn:uuid:1"),
        _ => good,
    }
}

fn podcast(request: &Request, site: &impl Site) -> Answer {
    let found = site.items(&Items::of("post").per_page(10).with_bodies());
    if found.is_err() || request.query("do").is_some() {
        return Answer::feed("none.xml");
    }
    Answer::feed("mine.xml")
        .value("feed", "found")
        .value("items", "lookup.1.items")
        .with("title", "podcast")
}

whispercms::theme! {
    fallback: any,
    feed: atom,
    feed("rss"): rss,
    feed("rss", "/podcast/"): podcast,
}
