//! What components cost visitors (specs/036-content-components SC-006). The bound is the spec's in builds without
//! debug assertions and ten times it otherwise. Unix only, as the site is that of `serve_timing`.
#![cfg(unix)]
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::component_themes::{FORMS, theme, through};
use crate::components::add_shop;
use crate::default_theme::add_to;
use crate::extension_load::commit;
use crate::extensions::acme;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_of};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// The body of the post `index`, with a component of each sort among ten kilobytes of text. Its links lead to other
/// posts.
fn body(index: usize) -> String {
    let text = "A line of the body of a post, long enough to give it some weight.\n".repeat(35);
    let next = (index + 1) % 10_000;
    format!(
        "{text}\n<acme-shop-facts time=\"25\" difficulty=\"easy\" />\n\n{text}\n\
         <acme-shop-notice kind=\"warning\">\n\nPress <acme-shop-key>K</acme-shop-key>, see [it](p{next}.md).\n\n\
         </acme-shop-notice>\n\n{text}\n\
         <acme-shop-picture file=\"../../media/picture.jpg\" alt=\"A boat\" />\n\n{text}\n\
         Go <acme-shop-button to=\"p{next}.md\" label=\"on\" />.\n"
    )
}

#[test]
fn fifty_visitors_are_shown_components_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = site_of(&site_toml(ONE), 10_000, 10, body);
    // This one puts the imported posts into the working copy, whose files the next commit has.
    add_to(&site);
    add_shop(&site);
    let picture = [(
        "picture",
        "<img src=\"{{ values.file }}\" alt=\"{{ values.alt }}\">",
    )];
    let key = [("key", "<kbd class=\"key\">{{ inside }}</kbd>")];
    let forms = [&FORMS[..], &picture, &key].concat();
    // A start does not go over to a theme that fails at the front page, as this one does without the template.
    let front = b"<!DOCTYPE html>\n<title>x</title>\n";
    let package = theme("acme/theme-1", &forms).with("templates/gone.html", front);
    let package = package.signed(&acme()).unwrap();
    commit(&site, "acme/theme-1", &package);
    let started = Instant::now();
    let server = Serving::start(&site, &[]);
    println!("started with a new index in {:?}", started.elapsed());
    let page = server.get("/2026/01/01/p1/").text();
    for part in [
        "<li>Time: 25</li>",
        "<kbd>K</kbd>",
        "/p2/\" title=\"on\"",
        "<figure>",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
    drop(server);

    // The same through a theme that has a form for each.
    let server = through(&site, 1);
    let page = server.get("/2026/01/01/p1/").text();
    for part in [
        "<dd>long</dd>",
        "class=\"key\"",
        "class=\"go\"",
        "<img src=",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert!(!page.contains("<figure>"), "{page}");
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}
