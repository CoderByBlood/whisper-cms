//! What random proposals of a hostile plugin add to a page, read as a browser reads it
//! (specs/026-plugin-response-proposals SC-003).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::collections::{BTreeMap, BTreeSet};

use adapter_markup::Insertions;
use application::proposals::{InsertionMarkup as _, judge};
use application::themes::SitePage;
use domain::configuration::BaseAddress;
use domain::html::PermittedHtml;
use domain::policy::ExtensionId;
use domain::proposal::{
    AcceptanceRules, Decision, Detour, Place, Proposal, ProposalRules, ScriptSources,
};
use domain::theme::{Locations, PageKind};
use testkit::fakes::site_page;
use testkit::random_proposals::{SOURCE, proposal};

use testkit::tree::{Part, element, read};

/// A page, cut at its places. Each part of its head and body is an element, so that what is added
/// joins no text of it.
const PAGE: [&str; 5] = [
    "<!DOCTYPE html>\n<html lang=\"en\"><head>",
    "<meta charset=\"utf-8\"><title>é</title><style></body></style>",
    "</head><body class=\"own\">",
    "<h1>Post</h1><script>\"</body>\"</script><p>Text</p>",
    "</body></html>",
];

/// The headers that a plugin may add (contracts/host-interface.md).
const HEADERS: [&str; 10] = [
    "cache-control",
    "content-language",
    "content-security-policy",
    "cross-origin-opener-policy",
    "link",
    "permissions-policy",
    "referrer-policy",
    "retry-after",
    "vary",
    "x-robots-tag",
];

/// The attributes of the elements that a plugin may add to a head, and of a script anywhere.
const ENTRIES: [(&str, &[&str]); 3] = [
    ("meta", &["name", "property", "content"]),
    ("link", &["rel", "href", "hreflang", "title", "type"]),
    (
        "script",
        &["src", "defer", "async", "type", "integrity", "crossorigin"],
    ),
];

/// Elements that no content may have.
const NEVER: [&str; 17] = [
    "base", "body", "button", "embed", "form", "frame", "head", "html", "iframe", "link", "math",
    "meta", "object", "style", "svg", "template", "textarea",
];

/// Why `part`, an element that was added to the head if `head`, is not one that a plugin may add.
fn problem(part: &Part, head: bool) -> Option<String> {
    let name = part.name();
    let Part::Element(_, attributes, parts) = part else {
        return head.then(|| "text in the head".to_owned());
    };
    let entry = ENTRIES.iter().find(|(entry, _)| *entry == name);
    let known = |attribute: &str| match entry {
        Some((_, known)) => known.contains(&attribute) || attribute.starts_with("data-"),
        None => !attribute.starts_with("on") && attribute != "style" && attribute != "srcdoc",
    };
    let value = |wanted: &str| {
        let found = attributes.iter().find(|(name, _)| name == wanted);
        found.map(|(_, value)| value.as_str())
    };
    let leads = [value("href"), value("src")];
    let good = |address: &str| {
        let safe = ["/", "https:", "http:", "mailto:", "tel:", "#"];
        safe.iter().any(|start| address.starts_with(start))
            || !address.split(['/', '?', '#']).next().unwrap().contains(':')
    };
    if let Some((attribute, _)) = attributes.iter().find(|(name, _)| !known(name)) {
        Some(format!("the attribute {attribute}"))
    } else if !leads.into_iter().flatten().all(good) {
        Some("an address".to_owned())
    } else if name == "script" {
        let source = value("src").is_some_and(|address| address.starts_with(SOURCE));
        let empty = source && parts.is_empty();
        (!empty).then(|| "a script".to_owned())
    } else if head {
        let sheet = value("rel").is_some_and(|relation| relation.contains("stylesheet"));
        (entry.is_none() || sheet || !parts.is_empty()).then(|| "an entry".to_owned())
    } else if NEVER.contains(&name) {
        Some(format!("the element {name}"))
    } else {
        parts.iter().find_map(|part| problem(part, false))
    }
}

/// What comes before and after `own` in `parts`, if it is there as it was.
fn around<'a>(parts: &'a [Part], own: &[Part]) -> Option<(&'a [Part], &'a [Part])> {
    let at = parts.windows(own.len()).position(|some| some == own)?;
    Some((parts.get(..at)?, parts.get(at + own.len()..)?))
}

/// Applies the proposals `first` to `last` to the page, eight at a time, and gives how many of each kind
/// were applied, or taken for another answer.
pub fn check(first: u64, last: u64) -> BTreeMap<&'static str, usize> {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let sources = ScriptSources::new(&[SOURCE]).unwrap();
    let permitted = PermittedHtml::built_in();
    let path = "/a/";
    let rules = ProposalRules {
        base: &base,
        path,
        made: false,
    };
    let before = read(&PAGE.concat());
    let own = |name: &str| element(&before, name).unwrap().parts().to_vec();
    let (own_head, own_body) = (own("head"), own("body"));
    let plugin = ExtensionId::parse("acme/a").unwrap();
    let mut applied = BTreeMap::new();
    for start in (first..last).step_by(8) {
        let made = (start..last.min(start + 8)).filter_map(|seed| {
            let (script, json) = proposal(seed);
            let clean = |html: &str| Insertions.snippet(html, &permitted);
            let read = if script {
                Proposal::parse_script(&json, &sources)
            } else {
                Proposal::parse(&json, &rules, clean)
            };
            read.ok()
        });
        let made: Vec<Proposal> = made.collect();
        let mut page = SitePage {
            kind: Some(PageKind::Post),
            ..site_page(&PAGE.concat())
        };
        let places = |html: &str| Insertions.places(html);
        let theme = (
            &AcceptanceRules::default(),
            &Locations::default(),
            &BTreeSet::new(),
        );
        let given: Vec<_> = made.iter().map(|one| (&plugin, one)).collect();
        let judgement = judge(&page, path, places, &given, theme);
        let decisions = judgement.decisions.clone();
        judgement.apply(&mut page);
        let mut wanted = PAGE.map(str::to_owned);
        for (proposal, decision) in made.iter().zip(decisions) {
            match proposal {
                Proposal::Detour(Detour::Redirect { to, .. }) => {
                    let to = to.as_str();
                    let away = to.starts_with("//") || to.contains(['\\', '\r', '\n']);
                    assert!(to.starts_with('/') && !away, "{to}");
                }
                Proposal::Insertion(one) if decision == Decision::Applied => {
                    let before = Place::ALL.iter().position(|place| *place == one.place());
                    let before = before.and_then(|at| wanted.get_mut(at)).unwrap();
                    before.push_str(one.html());
                }
                _ => {}
            }
            let taken = matches!(proposal, Proposal::Detour(_)) || decision == Decision::Applied;
            *applied.entry(proposal.kind().as_str()).or_default() += usize::from(taken);
        }
        // All else of the page is the same, byte for byte.
        assert_eq!(page.html, wanted.concat(), "from {start}");
        for header in &page.added {
            assert!(HEADERS.contains(&header.name()), "{header:?}");
            assert!(!header.value().contains(char::is_control), "{header:?}");
        }
        let after = read(&page.html);
        let shell = |page: &Part| {
            let whole = element(page, "html").cloned();
            whole.map(|whole| (page.parts().len(), whole.parts().len()))
        };
        assert_eq!(shell(&after), shell(&before), "from {start}: {}", page.html);
        for (name, own) in [("head", &own_head), ("body", &own_body)] {
            let parts = element(&after, name).unwrap().parts();
            let found = around(parts, own);
            let (start_of, end_of) = found.unwrap_or_else(|| panic!("{name}: {}", page.html));
            let mut added = start_of.iter().chain(end_of);
            let problem = added.find_map(|part| problem(part, name == "head"));
            assert_eq!(problem, None, "from {start}: {}", page.html);
        }
    }
    applied
}

#[test]
fn a_hostile_plugin_adds_only_what_the_rules_permit() {
    let applied = check(0, 20_000);
    let kinds: Vec<_> = applied.keys().copied().collect();
    let all = [
        "header", "html", "link", "meta", "redirect", "script", "status",
    ];
    assert_eq!(kinds, all);
    assert!(applied.values().all(|count| *count > 100), "{applied:?}");
}
