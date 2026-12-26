//! What plugins' proposals cost beside their modules: a page that gets none, one that gets those of 20
//! plugins, and the cleaning of HTML (specs/026-plugin-response-proposals plan, principle VIII).

use std::collections::BTreeSet;
use std::time::Duration;

use adapter_markup::Insertions;
use application::proposals::{InsertionMarkup as _, judge};
use application::themes::SitePage;
use domain::configuration::BaseAddress;
use domain::html::PermittedHtml;
use domain::policy::ExtensionId;
use domain::proposal::{AcceptanceRules, Decision, Proposal, ProposalRules};
use domain::theme::Locations;
use testkit::fakes::site_page;

use crate::{Benchmark, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "proposals/none",
        rounds: 20_000,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| applied(rounds, 0),
    },
    Benchmark {
        name: "proposals/apply",
        rounds: 20,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| applied(rounds, 20),
    },
    Benchmark {
        name: "proposals/snippet",
        rounds: 20,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| snippet(rounds),
    },
];

/// The path that visitors ask for.
const PATH: &str = "/a/";

/// A page of about 10 KB, with what a page has.
fn page() -> SitePage {
    let line = "<p class=\"line\">Some text with <a href=\"/b/\">a link</a> &amp; more.</p>\n";
    let body = line.repeat(130);
    site_page(&format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><title>A</title>\
         <style>p {{ margin: 0 }}</style></head>\n<body>{body}<script>\"</body>\"</script></body></html>\n"
    ))
}

/// Applies to a page a header and 1 KB of HTML of each of `plugins` plugins.
fn applied(rounds: u32, plugins: usize) -> Result<Duration, String> {
    let base = BaseAddress::parse("https://example.com/").map_err(text)?;
    let rules = ProposalRules {
        base: &base,
        path: PATH,
        made: false,
    };
    let html = "a".repeat(1_024);
    let both = [
        r#"{"header":["vary","accept-language"]}"#.to_owned(),
        format!(r#"{{"insert":"body-end","html":"{html}"}}"#),
    ];
    let both = both
        .iter()
        .map(|json| Proposal::parse(json.as_bytes(), &rules, |html| Some(html.to_owned())))
        .collect::<Result<Vec<_>, _>>()
        .map_err(text)?;
    let proposals: Vec<_> = std::iter::repeat_n(both, plugins).flatten().collect();
    let (accepting, locations) = (AcceptanceRules::default(), Locations::default());
    let wanted = BTreeSet::new();
    let plugin = ExtensionId::parse("acme/a").map_err(text)?;
    let proposals: Vec<_> = proposals.iter().map(|one| (&plugin, one)).collect();
    let page = page();
    let whole = page.html.len() + plugins * html.len();
    timed(rounds, |_| {
        let mut page = page.clone();
        let places = |html: &str| Insertions.places(html);
        let judgement = judge(
            &page,
            PATH,
            places,
            &proposals,
            (&accepting, &locations, &wanted),
        );
        let all = judgement.decisions.iter();
        let right = all.filter(|one| **one == Decision::Applied).count() == plugins * 2;
        judgement.apply(&mut page);
        expect(right && page.html.len() == whole, page.html.len())
    })
}

/// Cleans 1 KB of HTML of a plugin.
fn snippet(rounds: u32) -> Result<Duration, String> {
    let html = "<p>Some <b>text</b> with <a href=\"/b/\">a link</a>.</p>".repeat(20);
    let permitted = PermittedHtml::built_in();
    timed(rounds, |_| {
        let cleaned = Insertions.snippet(&html, &permitted);
        expect(cleaned.as_deref() == Some(html.as_str()), &cleaned)
    })
}
