//! What proposals cost a request: specs/026-plugin-response-proposals SC-001 and SC-002. Unix only, as `measuring`
//! is.
#![cfg(unix)]

use std::time::Duration;

use testkit::packages::Package;

use crate::events_reference::usual;
use crate::proposals::{RequestReceived, insert, page_theme, plugin, site_of};
use crate::serving::Serving;
use crate::site_repository::Site;

/// The site that shows everything, with the plugins that `make` gives, and its server.
fn served(count: usize, make: impl Fn(&str) -> Package) -> (Site, Serving) {
    let plugins: Vec<_> = (0..count)
        .map(|number| format!("acme/p{number:02}"))
        .map(|id| (id.clone(), make(&id)))
        .collect();
    let plugins: Vec<(&str, &Package)> = plugins
        .iter()
        .map(|(id, package)| (id.as_str(), package))
        .collect();
    let site = site_of(&page_theme(""), &plugins);
    let server = Serving::start(&site, &[]);
    (site, server)
}

/// SC-002.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn twenty_plugins_that_propose_cost_at_most_five_milliseconds() {
    let html = format!("<p>{}</p>", "a".repeat(1_017));
    let insertion = insert("body-end", &format!(r#""html":"{html}""#));
    let header = r#"{"header":["vary","accept-language"]}"#;
    let proposals = [(RequestReceived, header), (RequestReceived, &insertion)];
    let without = usual(&served(0, |id| plugin(id, &[])).1);
    let (_site, with) = served(20, |id| plugin(id, &proposals));
    let page = with.get("/about/");
    assert_eq!(page.text().matches(&html).count(), 20);
    let with = usual(&with);
    println!("95th percentile: without plugins {without:?}, with 20 that propose {with:?}");
    let more = with.saturating_sub(without);
    assert!(more <= Duration::from_millis(5), "{more:?} more");
}
