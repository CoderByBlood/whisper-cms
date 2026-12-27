//! What proposals cost a request: specs/026-plugin-response-proposals SC-001 and SC-002. The bounds of
//! time are the spec's in builds without debug assertions and ten times them otherwise. Unix only, as
//! the measures of `whisper serve` are.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use domain::extension::{Capability, Need};
use testkit::packages::{Package, modules};

use crate::events_timing::{best, costs_nothing};
use crate::extensions::acme;
use crate::proposals::{RequestReceived, insert, page_theme, plugin, site_of};
use crate::serve_timing::{MEASURING, SLACK};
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

/// The plugin `id`, which only watches requests, and may propose if `may`.
fn watching(id: &str, may: bool) -> Package {
    let mut package = Package::plugin(id, "1.0.0")
        .subscribing(&["request.received", "content.resolved", "response.answering"])
        .with("module.wasm", &modules::proposing(&[], ""))
        .requesting(Capability::ObserveRequests, Need::Required);
    if may {
        package = package.requesting(Capability::ProposeResponses, Need::Required);
    }
    package.signed(&acme()).unwrap()
}

/// SC-001, as far as one version can tell: plugins that may propose and do not cost what those cost that
/// may not. Three starts of each kind are compared, as in `events_timing`.
#[test]
fn plugins_that_propose_nothing_cost_what_those_cost_that_only_watch() {
    let _measuring = MEASURING.lock();
    costs_nothing("leave to propose", |may| served(3, |id| watching(id, may)));
}

/// SC-002.
#[test]
fn twenty_plugins_that_propose_cost_at_most_five_milliseconds() {
    let _measuring = MEASURING.lock();
    let html = format!("<p>{}</p>", "a".repeat(1_017));
    let insertion = insert("body-end", &format!(r#""html":"{html}""#));
    let header = r#"{"header":["vary","accept-language"]}"#;
    let proposals = [(RequestReceived, header), (RequestReceived, &insertion)];
    let (_a, without) = served(0, |id| plugin(id, &[]));
    let (_b, with) = served(20, |id| plugin(id, &proposals));
    let page = with.get("/about/");
    assert_eq!(page.text().matches(&html).count(), 20);
    let [without, with] = best([&without, &with], 3);
    println!("95th percentile: without plugins {without:?}, with 20 that propose {with:?}");
    let more = with.saturating_sub(without);
    assert!(more <= Duration::from_millis(5) * SLACK, "{more:?} more");
}
