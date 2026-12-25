//! What the event bus does with the proposals of handlers (specs/026-plugin-response-proposals US1,
//! research R2, R11, R12).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::extensions::{
    AnswerFacts, EventBus, Invocation, LoadPorts, LoadedExtensions, RequestFacts, RequestPhases,
    load_installed,
};
use application::proposals::{InsertionMarkup, KeptSnippets, Made, Mode, Proposing};
use application::serving::FoundItem;
use application::themes::SitePage;
use domain::content::ContentKind;
use domain::extension::{Capability, Ending, HostCall, Need, PluginOrder};
use domain::policy::Grants;
use domain::proposal::{AcceptanceRules, Detour, ProposalRefusal};
use domain::repository::CommitId;
use testkit::fakes::{
    FakeExtensionStates, FakeInsertionMarkup, FakeKeptSnippets, FakeMetrics, FakePackageFiles,
    FakeSandbox, proposing, site_page,
};
use testkit::packages::{Package, modules};

use crate::support::packages::{Shop, extension, module, policy, signed};

pub type Bus =
    EventBus<FakeSandbox, FakeExtensionStates, FakeMetrics, FakeInsertionMarkup, FakeKeptSnippets>;

const ALL: [&str; 3] = ["request.received", "content.resolved", "response.answering"];

/// The plugins with these names and events. All but `acme/mute` are granted that they may propose.
fn load(plugins: &[(&str, &[&str])]) -> LoadedExtensions<Vec<u8>> {
    let files = plugins
        .iter()
        .fold(FakePackageFiles::default(), |files, (id, events)| {
            let package = Package::plugin(id, "1.0.0")
                .subscribing(events)
                .requesting(Capability::Log, Need::Required)
                .requesting(Capability::ObserveRequests, Need::Required)
                .requesting(Capability::ProposeResponses, Need::Optional)
                .with("module.wasm", &module(id));
            signed(package).add_to(files, &Path::new("/x").join(id))
        });
    let mut shop = Shop::new(files);
    let grants = plugins.iter().map(|(id, _)| {
        let mut granted = vec![Capability::Log, Capability::ObserveRequests];
        if *id != "acme/mute" {
            granted.push(Capability::ProposeResponses);
        }
        Grants::new(extension(id), granted).unwrap()
    });
    let policy = policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap();
    for (id, _) in plugins {
        shop.modules = shop.modules.shaping(&module(id), modules::echoing_shape());
    }
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    load_installed(
        &ports,
        Path::new("/x"),
        &policy,
        (None, &PluginOrder::default()),
    )
    .without_templates()
}

/// A bus for `plugins`, whose modules run in `sandbox`, for a theme with `rules`.
pub fn bus_with(
    plugins: &[(&str, &[&str])],
    sandbox: FakeSandbox,
    rules: Option<AcceptanceRules>,
    mode: Mode,
) -> Bus {
    let judging = Proposing {
        mode,
        ..proposing("https://example.com/", rules).unwrap()
    };
    bus_of(plugins, sandbox, judging)
}

/// The same, which judges as `judging` says.
pub fn bus_of<X: InsertionMarkup, K: KeptSnippets>(
    plugins: &[(&str, &[&str])],
    sandbox: FakeSandbox,
    judging: Proposing<X, K>,
) -> EventBus<FakeSandbox, FakeExtensionStates, FakeMetrics, X, K> {
    let commit = CommitId::parse(&"ab".repeat(20)).unwrap();
    let states = FakeExtensionStates::default();
    let extensions = load(plugins);
    assert_eq!(extensions.loaded.len(), plugins.len());
    let metrics = FakeMetrics::default();
    EventBus::new(sandbox, states, metrics, extensions, commit, judging)
}

fn bus(plugins: &[(&str, &[&str])], sandbox: FakeSandbox) -> Bus {
    let accepting = Some(AcceptanceRules::default());
    bus_with(plugins, sandbox, accepting, Mode::Serving)
}

pub const PAGE: &str = "<head></head><body></body>";

/// What the request of a visitor of `path`, where a post is, tells.
pub fn facts(path: &str) -> (RequestFacts, Option<FoundItem>) {
    let request = RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: Some("q=SECRET".to_owned()),
        headers: Vec::new(),
    };
    let item = FoundItem {
        kind: ContentKind::Post,
        address: "/a/".to_owned(),
    };
    (request, Some(item))
}

/// What `page` tells before it is sent.
pub fn answer_facts(page: &SitePage) -> AnswerFacts {
    AnswerFacts {
        status: page.status,
        headers: Vec::new(),
    }
}

/// The page that a visitor of `path` gets of `bus`, and what plugins proposed instead of it.
pub fn visit(bus: &Bus, path: &str) -> (SitePage, Option<Detour>) {
    let (proposed, detour) = bus.propose(bus.observe(None, || facts(path)));
    let (answered, mut page) = bus.answer(proposed, || site_page(PAGE), answer_facts);
    let (_, trace) = bus.apply(answered, Made::Page(&mut page));
    assert_eq!(trace, []);
    (page, detour)
}

pub fn text(place: &str, text: &str) -> String {
    format!(r#"{{"insert":"{place}","html":"{text}"}}"#)
}

pub fn making(sandbox: FakeSandbox, id: &str, proposals: &[&str]) -> FakeSandbox {
    let proposals: Vec<_> = proposals
        .iter()
        .map(|json| (HostCall::ResponsePropose, *json))
        .collect();
    sandbox.proposing(&module(id), &proposals)
}

/// How often `decision` was counted.
fn counted(bus: &Bus, name: &str, label: (&'static str, &'static str)) -> f64 {
    let all = bus.metrics().recorded();
    let of = all.iter().filter(|one| one.name == name);
    of.filter(|one| one.labels.contains(&label))
        .map(|one| one.value)
        .sum()
}

#[test]
fn proposals_of_every_event_are_applied_in_the_order_of_the_plugins() {
    let (a, b) = (text("body-end", "a"), text("body-end", "b"));
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&a]);
    let sandbox = making(sandbox, "acme/b", &[&b]);
    let plugins = [("acme/a", &ALL[..]), ("acme/b", &ALL[..])];
    let bus = bus(&plugins, sandbox);
    let (page, detour) = visit(&bus, "/a/");
    // Those of `acme/a` come first, also those that it made after `acme/b` made its own.
    assert_eq!(page.html, "<head></head><body>aaabbb</body>");
    assert_eq!(detour, None);
    assert_eq!(bus.sandbox().answers(), [Ok(()); 6]);
    assert_eq!(
        counted(&bus, "whisper.proposals", ("decision", "applied")),
        6.0
    );
}

#[test]
fn the_html_of_an_insertion_is_cleaned() {
    let open = text("body-end", "<i>a");
    let bad = text("body-end", "<blink>a</blink>");
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&open, &bad]);
    let bus = bus(&[("acme/a", &["request.received"])], sandbox);
    let (page, _) = visit(&bus, "/a/");
    assert_eq!(page.html, "<head></head><body><i>a</i></body>");
    assert_eq!(
        bus.sandbox().answers(),
        [Ok(()), Err(ProposalRefusal::Markup)]
    );
}

#[test]
fn a_handler_that_fails_proposed_nothing() {
    let ending = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let (a, b) = (text("body-end", "a"), text("body-end", "b"));
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&a]);
    let sandbox = making(sandbox, "acme/b", &[&b]);
    // The first of its two runs fails.
    let completed = Invocation::ended(Ending::Completed);
    let runs = [Invocation::ended(ending), completed];
    let sandbox = sandbox.running(&module("acme/a"), runs);
    let plugins = [("acme/a", &ALL[..2]), ("acme/b", &ALL[..1])];
    let bus = bus(&plugins, sandbox);
    let (page, _) = visit(&bus, "/a/");
    assert_eq!(page.html, "<head></head><body>ab</body>");
    assert_eq!(bus.sandbox().answers(), [Ok(()); 3]);
}

#[test]
fn each_handler_has_limits_of_its_own() {
    let small = text("body-end", "a");
    let many = vec![small.as_str(); 17];
    let sandbox = making(FakeSandbox::default(), "acme/a", &many);
    let large = text("body-end", &"b".repeat(16 << 10));
    let much = [vec![large.as_str(); 9], vec![small.as_str()]].concat();
    let sandbox = making(sandbox, "acme/b", &much);
    let events = &ALL[..2];
    let bus = bus(&[("acme/a", events), ("acme/b", events)], sandbox);
    visit(&bus, "/a/");
    let ok = Ok(());
    let of_a = [vec![ok; 16], vec![Err(ProposalRefusal::TooMany)]].concat();
    let too_large = Err(ProposalRefusal::TooLarge);
    let of_b = [vec![ok; 8], vec![too_large; 2]].concat();
    let once = [of_a, of_b].concat();
    assert_eq!(bus.sandbox().answers(), [once.clone(), once].concat());
}

#[test]
fn a_script_comes_from_an_address_that_is_granted() {
    let script = r#"{"insert":"body-end","script":"https://a.example/s.js"}"#;
    let calls = [(HostCall::ScriptPropose, script)];
    let sandbox = FakeSandbox::default().proposing(&module("acme/a"), &calls);
    let bus = bus(&[("acme/a", &["request.received"])], sandbox);
    assert_eq!(visit(&bus, "/a/").0.html, PAGE);
    assert_eq!(bus.sandbox().answers(), [Err(ProposalRefusal::Source)]);
}

#[test]
fn a_condition_sees_the_path_also_of_who_only_hears_of_the_answer() {
    let here = r#"{"insert":"body-end","html":"!","when":{"path":"/a/"}}"#;
    let sandbox = making(FakeSandbox::default(), "acme/a", &[here]);
    let bus = bus(&[("acme/a", &["response.answering"])], sandbox);
    assert!(visit(&bus, "/a/").0.html.contains('!'));
    // Nothing of one request reaches another.
    assert_eq!(visit(&bus, "/b/").0.html, PAGE);
}

#[test]
fn a_status_after_the_page_was_made_is_too_late() {
    let sandbox = making(FakeSandbox::default(), "acme/a", &[r#"{"status":410}"#]);
    let bus = bus(&[("acme/a", &["response.answering"])], sandbox);
    assert_eq!(visit(&bus, "/a/"), (site_page(PAGE), None));
    assert_eq!(bus.sandbox().answers(), [Err(ProposalRefusal::TooLate)]);
}

#[test]
fn without_an_active_theme_or_a_page_nothing_is_applied() {
    let all = [text("body-end", "a"), r#"{"status":410}"#.to_owned()];
    let all: Vec<_> = all.iter().map(String::as_str).collect();
    let sandbox = || making(FakeSandbox::default(), "acme/a", &all);
    let plugins: [(&str, &[&str]); 1] = [("acme/a", &["request.received"])];
    let without = bus_with(&plugins, sandbox(), None, Mode::Serving);
    assert_eq!(visit(&without, "/a/"), (site_page(PAGE), None));

    let other = bus(&plugins, sandbox());
    let request = RequestFacts {
        method: "GET".to_owned(),
        path: "/media/a.png".to_owned(),
        query: None,
        headers: Vec::new(),
    };
    let (proposed, detour) = other.propose(other.observe(None, || (request, None)));
    assert!(detour.is_some());
    let facts = |(): &()| AnswerFacts {
        status: 200,
        headers: Vec::new(),
    };
    let (answered, ()) = other.answer(proposed, || (), facts);
    let (_, trace) = other.apply(answered, Made::Other);
    assert_eq!(trace, []);
    for bus in [without, other] {
        let label = ("decision", "no-theme");
        assert_eq!(counted(&bus, "whisper.proposals", label), 2.0);
        assert_eq!(counted(&bus, "whisper.proposals", ("kind", "status")), 1.0);
    }
}

#[test]
fn who_may_not_propose_changes_nothing() {
    let bus = bus(&[("acme/mute", &ALL)], FakeSandbox::default());
    assert_eq!(visit(&bus, "/a/"), (site_page(PAGE), None));
    let names: Vec<_> = bus.metrics().recorded();
    assert!(names.iter().all(|one| !one.name.contains("proposals")));
}
