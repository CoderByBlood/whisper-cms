//! What becomes of proposals for a page, and the page with them
//! (specs/026-plugin-response-proposals contracts/http.md, data-model.md, research R11).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use application::proposals::{InsertionMarkup, PagePlaces, decide_entries, decide_widgets, judge};
use application::themes::SitePage;
use domain::configuration::BaseAddress;
use domain::extension::ShownText;
use domain::feed::FeedPlace;
use domain::menu::LocationName;
use domain::policy::ExtensionId;
use domain::proposal::{
    AcceptanceRule, AcceptanceRules, Decision, Place, Proposal, ProposalLimits, ProposalRules,
    ScriptSources,
};
use domain::theme::{Locations, PageHeader, PageKind};
use domain::widget::PluginWidget;
use proptest::collection::vec;
use proptest::prelude::*;
use testkit::fakes::{FakeInsertionMarkup, site_page};

const PAGE: &str = "<html><head><title>é</title></head><body><p>Hi</p></body></html>";

/// The proposal that a plugin makes with `json`, whose HTML is taken as it is.
fn proposal(json: &str) -> Proposal {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/blog/a/",
        made: false,
    };
    Proposal::parse(json.as_bytes(), &rules, |html| Some(html.to_owned())).unwrap()
}

fn html(place: Place, html: &str) -> Proposal {
    let place = place.as_str();
    proposal(&format!(r#"{{"insert":"{place}","html":"{html}"}}"#))
}

fn meta(place: Place, name: &str) -> Proposal {
    let place = place.as_str();
    let json = format!(r#"{{"insert":"{place}","meta":{{"name":"{name}","content":"x"}}}}"#);
    proposal(&json)
}

fn header(name: &str, value: &str) -> Proposal {
    proposal(&format!(r#"{{"header":["{name}","{value}"]}}"#))
}

/// The page of a post at `/blog/a/`, with the `headers` of its theme.
fn post(headers: &[(&str, &str)]) -> SitePage {
    let headers = headers
        .iter()
        .map(|(name, value)| PageHeader::new(name, value).unwrap());
    SitePage {
        kind: Some(PageKind::Post),
        headers: headers.collect(),
        ..site_page(PAGE)
    }
}

fn places(page: &str) -> PagePlaces {
    FakeInsertionMarkup.places(page)
}

/// Those of a theme that shows menus at `primary` and `footer`.
fn locations() -> Locations {
    let text = ShownText::new("a", 10).unwrap();
    let names = ["primary", "footer"].map(|name| (LocationName::new(name).unwrap(), text.clone()));
    Locations::new(names.into()).unwrap()
}

/// The plugin of every proposal, unless a test says otherwise.
static PLUGIN: LazyLock<ExtensionId> = LazyLock::new(|| ExtensionId::parse("acme/shop").unwrap());

fn of_one(proposals: &[Proposal]) -> Vec<(&ExtensionId, &Proposal)> {
    proposals.iter().map(|one| (&*PLUGIN, one)).collect()
}

/// `page` with `proposals`, and the decisions on them.
fn applied(
    mut page: SitePage,
    proposals: &[Proposal],
    rules: &AcceptanceRules,
) -> (SitePage, Vec<Decision>) {
    let judgement = judge(
        &page,
        "/blog/a/",
        places,
        &of_one(proposals),
        (rules, &locations(), &BTreeSet::new()),
    );
    let decisions = judgement.decisions.clone();
    judgement.apply(&mut page);
    (page, decisions)
}

fn accepted(page: SitePage, proposals: &[Proposal]) -> (SitePage, Vec<Decision>) {
    applied(page, proposals, &AcceptanceRules::default())
}

#[test]
fn each_place_gets_what_is_for_it_in_order() {
    let (page, decisions) = accepted(
        post(&[]),
        &[
            html(Place::BodyEnd, "<i>1</i>"),
            html(Place::BodyStart, "<i>2</i>"),
            meta(Place::HeadEnd, "a"),
            html(Place::BodyEnd, "<i>3</i>"),
            meta(Place::HeadStart, "b"),
            meta(Place::HeadEnd, "c"),
        ],
    );
    assert_eq!(decisions, [Decision::Applied; 6]);
    let meta = |name: &str| format!("<meta name=\"{name}\" content=\"x\">");
    let expected = format!(
        "<html><head>{}<title>é</title>{}{}</head><body><i>2</i><p>Hi</p><i>1</i><i>3</i></body></html>",
        meta("b"),
        meta("a"),
        meta("c")
    );
    assert_eq!(page.html, expected);
}

#[test]
fn places_that_are_together_keep_their_order() {
    let page = SitePage {
        html: "<body></body>".to_owned(),
        ..post(&[])
    };
    let proposals = [html(Place::BodyEnd, "e"), html(Place::BodyStart, "s")];
    let (page, _) = accepted(page, &proposals);
    assert_eq!(page.html, "<body>se</body>");
}

#[test]
fn a_condition_says_which_pages_an_insertion_is_for() {
    let when = |when: &str| {
        proposal(&format!(
            r#"{{"insert":"body-end","html":"x","when":{{{when}}}}}"#
        ))
    };
    let proposals = [
        when(r#""kinds":["page","post"]"#),
        when(r#""kinds":["home"]"#),
        when(r#""path":"/blog/""#),
        when(r#""path":"/shop/""#),
        when(r#""kinds":["post"],"path":"/shop/""#),
    ];
    let (yes, no) = (Decision::Applied, Decision::NotHere);
    let (page, decisions) = accepted(post(&[]), &proposals);
    assert_eq!(decisions, [yes, no, yes, no, no]);
    assert!(page.html.contains("<p>Hi</p>xx</body>"));
    // An address of the theme's own is of no kind.
    let own = SitePage {
        kind: None,
        ..post(&[])
    };
    assert_eq!(accepted(own, &proposals).1, [no, no, yes, no, no]);
}

fn sent(page: &SitePage) -> Vec<(&str, &str)> {
    page.sent_headers()
        .filter(|(name, _)| *name != "content-type")
        .collect()
}

const POLICY: (&str, &str) = (
    "content-security-policy",
    "base-uri 'none'; object-src 'none'; frame-ancestors 'self'",
);

#[test]
fn each_header_joins_those_that_are_there_as_it_may() {
    let (page, decisions) = accepted(
        post(&[]),
        &[
            header("cache-control", "max-age=60"),
            header("cache-control", "max-age=90"),
            header("content-security-policy", "img-src 'self'"),
            header("x-robots-tag", "noindex"),
            header("x-robots-tag", "none"),
            header("link", "</a/>; rel=canonical"),
            header("link", "</b/>; rel=next"),
            header("vary", "accept-language"),
        ],
    );
    let (yes, no) = (Decision::Applied, Decision::Conflict);
    assert_eq!(decisions, [yes, no, yes, yes, no, yes, yes, yes]);
    assert_eq!(
        sent(&page),
        [
            POLICY,
            ("cache-control", "max-age=60"),
            ("content-security-policy", "img-src 'self'"),
            ("x-robots-tag", "noindex"),
            ("link", "</a/>; rel=canonical"),
            ("link", "</b/>; rel=next"),
            ("vary", "accept-language"),
        ]
    );
}

#[test]
fn the_headers_of_the_theme_stay() {
    let theme = [
        ("cache-control", "no-store"),
        ("x-robots-tag", "all"),
        ("vary", "accept"),
    ];
    let proposals = [
        header("cache-control", "max-age=60"),
        header("x-robots-tag", "none"),
        header("vary", "accept-language"),
    ];
    let (page, decisions) = accepted(post(&theme), &proposals);
    assert_eq!(
        decisions,
        [Decision::Conflict, Decision::Conflict, Decision::Applied]
    );
    let expected: Vec<_> = std::iter::once(POLICY)
        .chain(theme)
        .chain([("vary", "accept-language")])
        .collect();
    assert_eq!(sent(&page), expected);
}

#[test]
fn a_page_without_a_place_gets_nothing_there() {
    let page = SitePage {
        html: "<title>x</title><body>Hi".to_owned(),
        ..post(&[])
    };
    let proposals = Place::ALL.iter().map(|place| {
        if place.is_in_head() {
            meta(*place, "a")
        } else {
            html(*place, "!")
        }
    });
    let (page, decisions) = accepted(page, &proposals.collect::<Vec<_>>());
    let none = Decision::NoPlace;
    assert_eq!(decisions, [none, none, Decision::Applied, none]);
    assert_eq!(page.html, "<title>x</title><body>!Hi");
}

#[test]
fn a_page_gets_nothing_that_is_for_feeds() {
    let ttl = proposal(r#"{"insert":"feed","element":"ttl","text":"5"}"#);
    let gone = proposal(r#"{"status":410}"#);
    let (page, decisions) = accepted(post(&[]), &[ttl, gone]);
    assert_eq!(decisions, [Decision::NotHere, Decision::Conflict]);
    assert_eq!(page.html, PAGE);
    let feed = Place::Feed(FeedPlace::Feed);
    assert_eq!(places(PAGE).at(feed), None);
}

#[test]
fn what_does_not_fit_is_left_out_and_what_fits_after_it_is_not() {
    let large = html(Place::BodyEnd, &"x".repeat(16 << 10));
    let nearly = html(Place::BodyEnd, &"y".repeat((16 << 10) - 1));
    let small = html(Place::BodyEnd, "z");
    let mut proposals = vec![large.clone(); 7];
    proposals.extend([nearly, large, small.clone(), small]);
    let (page, decisions) = accepted(post(&[]), &proposals);
    let (yes, no) = (Decision::Applied, Decision::TooLarge);
    assert_eq!(decisions, [[yes; 8].as_slice(), &[no, yes, no]].concat());
    assert_eq!(page.html.len(), PAGE.len() + (128 << 10));
}

#[test]
fn what_the_theme_does_not_accept_is_discarded_and_takes_no_room() {
    let script = br#"{"insert":"head-end","script":"https://a.example/s.js"}"#;
    let sources = ScriptSources::new(&["https://a.example/"]).unwrap();
    let proposals = [
        proposal(r#"{"status":410}"#),
        header("x-robots-tag", "none"),
        header("content-security-policy", "img-src 'self'"),
        Proposal::parse_script(script, &sources).unwrap(),
        meta(Place::HeadStart, "a"),
        html(Place::BodyEnd, "!"),
    ];
    let refusing = AcceptanceRules::refusing([
        AcceptanceRule::Headers,
        AcceptanceRule::Scripts,
        AcceptanceRule::Place(Place::BodyEnd),
    ]);
    let (page, decisions) = applied(post(&[]), &proposals, &refusing);
    let (yes, no) = (Decision::Applied, Decision::Discarded);
    // Another answer than the page is too late.
    assert_eq!(decisions, [Decision::Conflict, no, yes, no, yes, no]);
    assert_eq!((page.added.len(), page.html.contains('!')), (1, false));
}

#[test]
fn a_page_is_only_read_when_something_is_to_be_inserted() {
    let read = Cell::new(0);
    let counting = |page: &str| {
        read.set(read.get() + 1);
        places(page)
    };
    let rules = AcceptanceRules::refusing([AcceptanceRule::Place(Place::BodyEnd)]);
    let elsewhere = r#"{"insert":"body-start","html":"x","when":{"path":"/shop/"}}"#;
    let mut proposals = vec![
        header("x-robots-tag", "none"),
        html(Place::BodyEnd, "x"),
        proposal(elsewhere),
    ];
    let page = post(&[]);
    let judgement = judge(
        &page,
        "/blog/a/",
        counting,
        &of_one(&proposals),
        (&rules, &locations(), &BTreeSet::new()),
    );
    assert_eq!((judgement.applied(), read.get()), (1, 0));
    proposals.extend([html(Place::BodyStart, "x"), html(Place::BodyStart, "y")]);
    let judgement = judge(
        &page,
        "/blog/a/",
        counting,
        &of_one(&proposals),
        (&rules, &locations(), &BTreeSet::new()),
    );
    assert_eq!((judgement.applied(), read.get()), (3, 1));
}

/// Any proposal for a page that this file knows.
fn any() -> impl Strategy<Value = Proposal> {
    prop_oneof![
        "[a-z]{1,8}".prop_map(|name| meta(Place::HeadStart, &name)),
        "[a-z]{1,8}".prop_map(|name| meta(Place::HeadEnd, &name)),
        "[a-zé ]{1,9}".prop_map(|text| html(Place::BodyStart, &format!("«{text}»"))),
        "[a-zé ]{1,9}".prop_map(|text| html(Place::BodyEnd, &format!("«{text}»"))),
        Just(header("x-robots-tag", "none")),
        Just(header("vary", "accept-language")),
        Just(proposal(r#"{"status":410}"#)),
    ]
}

proptest! {
    #[test]
    fn without_its_insertions_the_page_is_what_it_was(proposals in vec(any(), 0..12)) {
        let (page, decisions) = accepted(post(&[]), &proposals);
        let mut left = page.html.clone();
        for (proposal, decision) in proposals.iter().zip(&decisions) {
            if let (Proposal::Insertion(one), Decision::Applied) = (proposal, decision) {
                left = left.replacen(one.html(), "", 1);
            }
        }
        prop_assert_eq!(left, PAGE);
        prop_assert_eq!(decisions.len(), proposals.len());
        prop_assert_eq!(accepted(post(&[]), &proposals), (page, decisions));
    }
}

/// The proposal of an entry for `location`, on the pages that `when` says.
fn entry(location: &str, when: &str) -> Proposal {
    let entry = r#"{"label":"Shop","address":"/shop/"}"#;
    proposal(&format!(
        r#"{{"menu":"{location}","at":"end","entry":{entry},"when":{{{when}}}}}"#
    ))
}

/// Every row of *Decision* but those without a page of the theme (contracts/host-interface.md).
#[test]
fn an_entry_of_a_menu_is_decided_by_the_rules_the_condition_and_the_locations() {
    let proposals = [
        entry("primary", ""),
        entry("footer", r#""kinds":["post"],"path":"/blog/""#),
        entry("primary", r#""kinds":["home"]"#),
        entry("primary", r#""path":"/shop/""#),
        entry("side", ""),
        entry("side", r#""path":"/shop/""#),
    ];
    let (page, decisions) = accepted(post(&[]), &proposals);
    assert_eq!(
        decisions,
        [
            Decision::Applied,
            Decision::Applied,
            Decision::NotHere,
            Decision::NotHere,
            Decision::NoPlace,
            Decision::NotHere,
        ]
    );
    // The page was made with them.
    assert_eq!(page, post(&[]));
    let menus: Vec<_> = proposals
        .iter()
        .filter_map(|one| match one {
            Proposal::Menu(one) => Some(one),
            _ => None,
        })
        .collect();
    let locations = locations();
    for refusing in [false, true] {
        let refused = refusing.then_some(AcceptanceRule::Menus);
        let rules = AcceptanceRules::refusing(refused);
        let kind = Some(&PageKind::Post);
        let theme = (&rules, &locations);
        let alone = decide_entries(menus.iter().copied(), theme, kind, "/blog/a/");
        let (_, together) = applied(post(&[]), &proposals, &rules);
        assert_eq!(alone, together, "one decision for the page and the report");
        assert_eq!(alone == [Decision::Discarded; 6], refusing);
    }
}

/// The proposal of `html` for the widget `name`, on the pages that `when` says.
fn widget(name: &str, html: &str, when: &str) -> Proposal {
    proposal(&format!(
        r#"{{"widget":"{name}","html":"{html}","when":{{{when}}}}}"#
    ))
}

/// The widgets `names` of plugins, as an owner has placed them.
fn placed(names: &[&str]) -> BTreeSet<PluginWidget> {
    names
        .iter()
        .map(|name| PluginWidget::parse(name).unwrap())
        .collect()
}

/// Every row of *Decision* of widgets but those without a page of the theme (specs/035-theme-regions-widgets
/// contracts/host-interface.md); the page and the report have one decision.
#[test]
fn a_widget_is_decided_by_the_rules_the_condition_and_what_the_owner_placed() {
    let other = ExtensionId::parse("acme/other").unwrap();
    let post_only = r#""kinds":["post"],"path":"/blog/""#;
    let proposals = [
        (&*PLUGIN, widget("offers", "a", r#""kinds":["home"]"#)),
        (&*PLUGIN, widget("offers", "a", post_only)),
        (&*PLUGIN, widget("offers", "b", "")),
        (&*PLUGIN, widget("new", "a", "")),
        (&other, widget("offers", "a", "")),
        (&*PLUGIN, widget("empty", "", "")),
    ];
    let given: Vec<_> = proposals
        .iter()
        .map(|(plugin, one)| (*plugin, one))
        .collect();
    let widgets = given.iter().filter_map(|(plugin, one)| match one {
        Proposal::Widget(one) => Some((*plugin, one)),
        _ => None,
    });
    let placed = placed(&["acme/shop:offers", "acme/shop:empty"]);
    for refusing in [false, true] {
        let refused = refusing.then_some(AcceptanceRule::Widgets);
        let rules = AcceptanceRules::refusing(refused);
        let kind = Some(&PageKind::Post);
        let alone = decide_widgets(widgets.clone(), (&rules, &placed), kind, "/blog/a/");
        let theme = (&rules, &locations(), &placed);
        let mut page = post(&[]);
        let together = judge(&page, "/blog/a/", places, &given, theme);
        assert_eq!(alone, together.decisions);
        together.apply(&mut page);
        assert_eq!(page, post(&[]), "the page was made with them");
        let expected = [
            Decision::NotHere,
            Decision::Applied,
            Decision::Conflict,
            Decision::NoPlace,
            Decision::NoPlace,
            Decision::Applied,
        ];
        let expected = if refusing {
            [Decision::Discarded; 6]
        } else {
            expected
        };
        assert_eq!(alone, expected);
    }
}

/// Widgets come first, as the page is made with them, and share the limit of a page with what is inserted.
#[test]
fn widgets_and_insertions_have_one_limit() {
    let large = "a".repeat(ProposalLimits::INSERTION);
    let names: Vec<_> = (0..9).map(|at| format!("w{at}")).collect();
    let all: Vec<_> = names
        .iter()
        .map(|name| format!("acme/shop:{name}"))
        .collect();
    let all: Vec<_> = all.iter().map(String::as_str).collect();
    let decided = |widgets: usize| {
        let insertion = std::iter::once(html(Place::BodyEnd, "b"));
        let widgets = { names.iter().take(widgets) }.map(|name| widget(name, &large, ""));
        let proposals: Vec<_> = insertion.chain(widgets).collect();
        let rules = AcceptanceRules::default();
        let theme = (&rules, &locations(), &placed(&all));
        judge(&post(&[]), "/blog/a/", places, &of_one(&proposals), theme).decisions
    };
    assert_eq!(decided(7), [Decision::Applied; 8]);
    let full = decided(9);
    assert_eq!((full[0], full[9]), (Decision::TooLarge, Decision::TooLarge));
    assert_eq!(full[1..9], [Decision::Applied; 8]);
}

fn canonical(place: Place, address: &str) -> Proposal {
    let place = place.as_str();
    let link = format!(r#"{{"rel":"canonical","href":"{address}"}}"#);
    proposal(&format!(r#"{{"insert":"{place}","link":{link}}}"#))
}

/// specs/038-sitemaps-discovery FR-022.
#[test]
fn a_page_names_one_address_whatever_plugins_propose() {
    let own = "<link rel=\"canonical\" href=\"https://example.com/blog/a/\">";
    let page = |head: &str| SitePage {
        html: format!("<html><head>{head}</head><body></body></html>"),
        ..post(&[])
    };
    let link = |address: &str| format!("<link rel=\"canonical\" href=\"{address}\">");
    let html = |head: &str| page(head).html;
    let all = [
        canonical(Place::HeadEnd, "https://a.example/1"),
        meta(Place::HeadStart, "m"),
        canonical(Place::HeadStart, "https://a.example/2"),
        header("Link", "<https://a.example/3>; rel=canonical"),
        header("Link", "<https://a.example/4>; rel=preconnect"),
    ];
    let decided = [
        Decision::Applied,
        Decision::Applied,
        Decision::Conflict,
        Decision::Conflict,
        Decision::Applied,
    ];
    let added = "<meta name=\"m\" content=\"x\">";
    let first = link("https://a.example/1");
    for head in [
        String::new(),
        own.to_owned(),
        format!("<title>é</title>{own}<meta>{own}{own}"),
    ] {
        let (made, decisions) = accepted(page(&head), &all);
        assert_eq!(decisions, decided);
        let rest = head.replace(own, "");
        assert_eq!(made.html, html(&format!("{added}{rest}{first}")));
        assert_eq!(made.added.len(), 1);
    }

    // One that is a header takes the place of the page's own as well.
    let (made, decisions) = accepted(page(own), &all[2..]);
    let expected = [Decision::Applied, Decision::Conflict, Decision::Applied];
    assert_eq!(decisions, expected);
    assert_eq!(made.html, html(&link("https://a.example/2")));
    let (made, decisions) = accepted(page(own), &all[3..]);
    assert_eq!(decisions, [Decision::Applied; 2]);
    assert_eq!((made.html, made.added.len()), (html(""), 2));

    // One that is not accepted, or not for this page, changes nothing.
    let discarding = AcceptanceRules::refusing([AcceptanceRule::Place(Place::HeadEnd)]);
    let (made, _) = applied(page(own), &all[..1], &discarding);
    assert_eq!(made.html, html(own));
    let elsewhere = proposal(
        r#"{"insert":"head-end","link":{"rel":"canonical","href":"/x/"},"when":{"path":"/b/"}}"#,
    );
    let (made, decisions) = accepted(page(own), &[elsewhere]);
    assert_eq!((made.html, decisions), (html(own), vec![Decision::NotHere]));
}
