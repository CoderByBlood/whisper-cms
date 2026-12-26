//! {{name}}: one handler for every kind of page.
//!
//! The handler gives the values, and leaves the choice of the template to WhisperCMS: the most specific
//! one that fits the page, by the name of its file. `templates/category-news.html` shows the category
//! `news`, without a change here. The theme never holds the HTML of a body: `value` names what the host
//! puts in its place. So `lookup.1` is what the first question to the site gave.

use whispercms::theme::{Answer, Item, Items, Listing, ListingLink, Period, Request, Site};

/// The language of the theme's own words, which are all in `templates/parts/words.html`.
const LANGUAGE: &str = "en";

/// The most pages that the end of every page links, and those below a page that this one links.
const MOST_AT_THE_TOP: u8 = 20;
const MOST_BELOW: u8 = 100;

/// Any page of the site.
fn show(request: &Request, site: &impl Site) -> Answer {
    let found = site.found();
    let mut answer = Answer::hierarchy().with("marked", marked(request.site.language.as_deref()));
    // For the end of the page. A site that does not grant `read-content` has pages without these links.
    let listings = site.listings();
    let top = Items::of("page").below("/").per_page(MOST_AT_THE_TOP);
    // A menu there takes their place, so that the pages need not be looked up.
    let menu = request.menus.get("footer").is_some_and(|menu| menu.assigned);
    if !menu && listings.is_ok() && site.items(&top).is_ok() {
        answer = answer.value("listings", "lookup.1").value("top", "lookup.2");
    }
    let asked = if menu { 1 } else { 2 };
    let listings = listings.unwrap_or_default();
    let home = found.kind() == "home";
    if let Some(list) = found.clone().listing() {
        let about = list.term.as_ref().and_then(|term| term.description.clone());
        // The latest posts are on the front page, or on the page that the owner chose for them.
        let latest = home && list.posts_page.is_none();
        let about = about.or_else(|| request.site.description.clone().filter(|_| latest));
        let heading = if latest {
            request.site.title.clone()
        } else {
            heading(&list, &listings, found.search(), &request.path)
        };
        return answer
            .with("heading", heading)
            .with("about", about)
            .value("list", "found");
    }
    let front = found.front();
    if let Some(item) = found.item() {
        let address = own_address(&item, front, &request.site.home);
        return beside(answer, site, (&item, &address), asked)
            .with("heading", item.title)
            .value("item", "found.item");
    }
    // Its status is 404, or what a plugin says, such as 410 for what is gone.
    let status = request.status().unwrap_or(404);
    answer
        .with("heading", status.to_string())
        .with("gone", status == 410)
}

/// `answer` with what is around the item, which has a date, or else with what is below it. It is at `address`, and
/// the site was `asked` so many questions before.
fn beside(answer: Answer, site: &impl Site, (item, address): (&Item, &str), asked: u8) -> Answer {
    let lookup = |more: u8| format!("lookup.{}", asked + more);
    match site.around(address) {
        Ok(Some(_)) => answer.value("around", &lookup(1)),
        Ok(None) => {
            let below = Items::of(&item.type_name).below(address);
            match site.items(&below.per_page(MOST_BELOW)) {
                Ok(_) => answer.value("below", &lookup(2)),
                Err(_) => answer,
            }
        }
        Err(_) => answer,
    }
}

/// The address of `item`. That of the front page is the site's own, and `below` it are all pages at the top:
/// for those below the front page, this is the address that it has besides, which leads to the front page.
fn own_address(item: &Item, front: bool, home: &str) -> String {
    if front {
        let above = item.parents.last().and_then(|page| page.address.as_deref());
        return format!("{}{}/", above.unwrap_or(home), item.slug);
    }
    item.address.clone().unwrap_or_default()
}

/// What `list`, one of `listings`, is a list of, or `path` if nothing says it.
fn heading(
    list: &Listing,
    listings: &[ListingLink],
    search: Option<&str>,
    path: &str,
) -> String {
    let term = list.term.as_ref().map(|term| term.name.clone());
    let posts = list.posts_page.as_ref().map(|page| page.title.clone());
    let same = |one: &&ListingLink| Some(&one.type_name) == list.type_name.as_ref();
    let named = listings.iter().find(same).map(|one| one.name.clone());
    term.or(posts)
        .or_else(|| list.author.clone())
        .or_else(|| list.date.map(written))
        .or(named)
        .or_else(|| list.type_name.clone())
        .or_else(|| search.map(str::to_owned))
        .unwrap_or_else(|| path.to_owned())
}

/// `period` as `2026`, `2026-12`, or `2026-12-21`.
fn written(period: Period) -> String {
    let parts = [period.month, period.day].into_iter().flatten();
    parts.fold(period.year.to_string(), |text, part| {
        format!("{text}-{part:02}")
    })
}

/// The language that the theme's own words are marked with, on a site in another one.
fn marked(site: Option<&str>) -> Option<&'static str> {
    let first = site.map(|tag| tag.split('-').next().unwrap_or(tag));
    let same = first.is_none_or(|first| first.eq_ignore_ascii_case(LANGUAGE));
    (!same).then_some(LANGUAGE)
}

whispercms::theme! {
    fallback: show,
}
