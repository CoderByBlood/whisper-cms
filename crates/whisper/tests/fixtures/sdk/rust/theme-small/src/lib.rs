//! Answers the front page, posts, categories, and an address of its own.

use whispercms::theme::{Answer, Request, Site};

fn page(title: &str) -> Answer {
    Answer::page("page").with("title", title)
}

fn home(request: &Request, _: &impl Site) -> Answer {
    page(&request.site.title)
}

fn post(_: &Request, _: &impl Site) -> Answer {
    Answer::page("page")
        .value("title", "found.item.title")
        .value("body", "found.item.body")
}

fn category(_: &Request, site: &impl Site) -> Answer {
    let term = site.found().listing().and_then(|list| list.term);
    page(&term.map(|term| term.name).unwrap_or_default())
}

fn hello(request: &Request, _: &impl Site) -> Answer {
    page(request.segment("name").unwrap_or_default())
}

fn any(request: &Request, _: &impl Site) -> Answer {
    page(&request.path)
}

whispercms::theme! {
    fallback: any,
    home: home,
    post: post,
    archive("categories"): category,
    address("/hello/{name}/"): hello,
}
