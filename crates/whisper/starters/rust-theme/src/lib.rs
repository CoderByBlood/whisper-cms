//! {{name}}: a handler for every kind of page.
//!
//! A handler says which template shows the page, and which values it gets. The theme never holds the
//! HTML of a body: `value` names what the host puts in its place.

use whispercms::theme::{Answer, Period, Request, Site};

/// The latest posts.
fn home(request: &Request, _: &impl Site) -> Answer {
    Answer::page("home")
        .with("heading", &request.site.title)
        .with("about", &request.site.description)
        .value("list", "found")
}

/// A post, or an item of a type of content.
fn post(_: &Request, _: &impl Site) -> Answer {
    Answer::page("post").value("item", "found.item")
}

/// A page.
fn page(_: &Request, _: &impl Site) -> Answer {
    Answer::page("page").value("item", "found.item")
}

/// The posts of a category or a tag.
fn term(_: &Request, site: &impl Site) -> Answer {
    let term = site.found().listing().and_then(|list| list.term);
    let (name, about) = term.map(|term| (term.name, term.description)).unzip();
    archive(&name.unwrap_or_default()).with("about", about.flatten())
}

/// The posts of an author.
fn author(_: &Request, site: &impl Site) -> Answer {
    let author = site.found().listing().and_then(|list| list.author);
    archive(&format!("By {}", author.unwrap_or_default()))
}

/// The posts of a year, a month, or a day.
fn date(_: &Request, site: &impl Site) -> Answer {
    let date = site.found().listing().and_then(|list| list.date);
    archive(&date.map(written).unwrap_or_default())
}

/// `period` as `2026`, `2026-12`, or `2026-12-21`.
fn written(period: Period) -> String {
    let parts = [period.month, period.day].into_iter().flatten();
    parts.fold(period.year.to_string(), |text, part| {
        format!("{text}-{part:02}")
    })
}

/// The page of a search. The host found the results, and `list.search` is what was typed.
fn search(_: &Request, _: &impl Site) -> Answer {
    Answer::page("search")
        .with("heading", "Search")
        .value("list", "found")
}

/// What is not found. Its status is 404 unless the answer sets another.
fn not_found(_: &Request, _: &impl Site) -> Answer {
    Answer::page("not-found").with("heading", "Not found")
}

/// Everything else: the items and the listings of the site's types of content, and its own
/// taxonomies.
fn fallback(request: &Request, site: &impl Site) -> Answer {
    match site.found().listing() {
        Some(list) if list.term.is_some() => term(request, site),
        Some(list) => archive(&list.type_name.unwrap_or_default()),
        None => post(request, site),
    }
}

/// The page of what was found, a list, under `heading`.
fn archive(heading: &str) -> Answer {
    Answer::page("archive")
        .with("heading", heading)
        .value("list", "found")
}

whispercms::theme! {
    fallback: fallback,
    home: home,
    post: post,
    page: page,
    archive("categories"): term,
    archive("tags"): term,
    author_archive: author,
    date_archive: date,
    search: search,
    not_found: not_found,
}
