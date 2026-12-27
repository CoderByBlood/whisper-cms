//! A theme that adds its own pages to the sitemap, and leaves authors out.

use whispercms::Host;
use whispercms::sitemap::{Addition, Entry, Kind};
use whispercms::theme::{Answer, Request, Site};

fn page(request: &Request, _: &impl Site) -> Answer {
    Answer::page("page").with("title", &request.path)
}

fn keep(entry: &Entry, _: &impl Host) -> bool {
    entry.kind != Kind::Author && entry.address != "/guides/old/"
}

fn more(_: &impl Host) -> Vec<Addition> {
    let shop = Addition::at("/shop/").changed("2026-12-01T00:00:00Z");
    vec![shop, Addition::at("/guides/new/"), Addition::at("/guides/old/")]
}

whispercms::theme! {
    fallback: page,
    address("/shop/"): page,
    address("/guides/{name}/"): page,
    sitemap: keep,
    sitemap_additions: more,
}
