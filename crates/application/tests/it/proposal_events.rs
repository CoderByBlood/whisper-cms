//! What the event bus does with the proposals of handlers (specs/026-plugin-response-proposals US1,
//! research R2, R11, R12).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::extensions::{
    AnswerFacts, EventBus, Invocation, LoadPorts, LoadedExtensions, NoReading, RequestFacts,
    RequestPhases, load_installed,
};
use application::proposals::{InsertionMarkup, KeptSnippets, Made, Mode, Proposing};
use application::serving::FoundItem;
use application::themes::SitePage;
use domain::content::ContentKind;
use domain::extension::{Capability, Ending, HostCall, Need, PluginOrder};
use domain::feed::FeedFormat;
use domain::policy::Grants;
use domain::proposal::{AcceptanceRules, Detour, ProposalRefusal};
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
            let mut package = Package::plugin(id, "1.0.0");
            let mut host = "\"^0.3.12\"";
            if events.contains(&"content.changed") {
                package = package.requesting(Capability::FollowContent, Need::Required);
                host = "\"^0.3.16\"";
            }
            let package = package
                .subscribing(events)
                .requesting(Capability::Log, Need::Required)
                .requesting(Capability::ObserveRequests, Need::Required)
                .requesting(Capability::ProposeResponses, Need::Optional)
                .manifest_with("\"^0.3\"", host)
                .stating(
                    "[widgets.offers]\ndescription = \"x\"\n[widgets.note]\ndescription = \"x\"\n",
                )
                .with("module.wasm", &module(id));
            signed(package).add_to(files, &Path::new("/x").join(id))
        });
    let mut shop = Shop::new(files);
    let grants = plugins.iter().map(|(id, _)| {
        let mut granted = vec![
            Capability::Log,
            Capability::ObserveRequests,
            Capability::FollowContent,
        ];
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
    let states = FakeExtensionStates::default();
    let extensions = load(plugins);
    assert_eq!(extensions.loaded.len(), plugins.len());
    let metrics = FakeMetrics::default();
    EventBus::new(sandbox, states, metrics, extensions, judging)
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
    let (proposed, before) = bus.propose(bus.observe(None, || facts(path)), &NoReading);
    let (answered, mut page) = bus.answer(proposed, || site_page(PAGE), answer_facts, &NoReading);
    let (_, trace) = bus.apply(answered, Made::Page(&mut page));
    assert_eq!(trace, []);
    (page, before.detour)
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
    let (proposed, before) = other.propose(other.observe(None, || (request, None)), &NoReading);
    assert!(before.detour.is_some());
    let facts = |(): &()| AnswerFacts {
        status: 200,
        headers: Vec::new(),
    };
    let (answered, ()) = other.answer(proposed, || (), facts, &NoReading);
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

/// An entry with `label`, and one below it for each of `below`, for the end of `primary`.
pub fn entry(label: &str, below: usize) -> String {
    let below = vec![r#"{"label":"b","address":"/b/"}"#; below].join(",");
    let entry = format!(r#"{{"label":"{label}","address":"/{label}/","below":[{below}]}}"#);
    format!(r#"{{"menu":"primary","at":"end","entry":{entry}}}"#)
}

/// What `bus` has for the menus of a page before it is made: the labels of the entries.
fn entries(bus: &Bus) -> Vec<String> {
    let (_, before) = bus.propose(bus.observe(None, || facts("/a/")), &NoReading);
    let entries = before.entries.iter();
    entries.map(|one| one.entry().label.clone()).collect()
}

/// specs/034-navigation-menus FR-036: 20 entries, over all handlers of a plugin.
#[test]
fn a_plugin_adds_as_many_entries_as_it_may_with_all_its_handlers() {
    let (many, few, one) = (entry("many", 14), entry("few", 3), entry("one", 0));
    // A handler adds 15, then 4 more, and then one that is the last that fits.
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&many, &few, &one, &one]);
    let sandbox = making(sandbox, "acme/b", &[&one]);
    let plugins = [("acme/a", &ALL[..2]), ("acme/b", &ALL[..2])];
    let bus = bus(&plugins, sandbox);
    assert_eq!(entries(&bus), ["many", "few", "one", "one", "one"]);
    let (ok, no) = (Ok(()), Err(ProposalRefusal::TooMany));
    assert_eq!(
        bus.sandbox().answers(),
        [ok, ok, ok, no, ok, no, no, no, no, ok]
    );
    // The next page has as many again.
    assert_eq!(entries(&bus).len(), 5);
}

#[test]
fn entries_come_in_the_order_of_the_plugins_and_then_of_the_proposals() {
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|label| entry(label, 0));
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&a, &b]);
    let sandbox = making(sandbox, "acme/b", &[&c, &d]);
    let plugins = [("acme/b", &ALL[..1]), ("acme/a", &ALL[..1])];
    assert_eq!(entries(&bus(&plugins, sandbox)), ["a", "b", "c", "d"]);
}

/// specs/034-navigation-menus FR-037.
#[test]
fn a_plugin_that_fails_adds_no_entry_and_takes_none_from_its_next_handler() {
    let ending = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let (whole, one) = (entry("a", 19), entry("b", 0));
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&whole]);
    let sandbox = making(sandbox, "acme/b", &[&one]);
    let runs = [
        Invocation::ended(ending),
        Invocation::ended(Ending::Completed),
    ];
    let sandbox = sandbox.running(&module("acme/a"), runs);
    let plugins = [("acme/a", &ALL[..2]), ("acme/b", &ALL[..1])];
    let bus = bus(&plugins, sandbox);
    assert_eq!(entries(&bus), ["a", "b"]);
    assert_eq!(bus.sandbox().answers(), [Ok(()); 3]);
}

#[test]
fn an_entry_after_the_page_was_made_is_too_late() {
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&entry("a", 0)]);
    let bus = bus(&[("acme/a", &["response.answering"])], sandbox);
    assert_eq!(visit(&bus, "/a/"), (site_page(PAGE), None));
    assert_eq!(bus.sandbox().answers(), [Err(ProposalRefusal::TooLate)]);
}

#[test]
fn no_page_is_made_with_entries_in_a_feed_a_dry_run_or_without_a_theme() {
    let plugins: [(&str, &[&str]); 1] = [("acme/a", &["request.received"])];
    let sandbox = || making(FakeSandbox::default(), "acme/a", &[&entry("a", 0)]);
    let accepting = || Some(AcceptanceRules::default());
    let dry = Mode::Development { dry_run: true };
    for (rules, mode, feed, there) in [
        (accepting(), Mode::Serving, None, 1),
        (accepting(), Mode::Serving, Some(FeedFormat::Rss), 0),
        (accepting(), dry, None, 0),
        (None, Mode::Serving, None, 0),
    ] {
        let bus = bus_with(&plugins, sandbox(), rules, mode);
        let (_, before) = bus.propose(bus.observe(feed, || facts("/a/")), &NoReading);
        assert_eq!(before.entries.len(), there, "{mode:?} {feed:?}");
        assert_eq!(
            bus.sandbox().answers(),
            [Ok(())],
            "it was taken all the same"
        );
    }
}

/// What a plugin gives for its widget `name`.
pub fn widget(name: &str, html: &str) -> String {
    format!(r#"{{"widget":{name:?},"html":{html:?}}}"#)
}

/// What `bus` has for the regions of a page before it is made: the plugin and the HTML of each widget.
fn widgets(bus: &Bus) -> Vec<(String, String)> {
    let (_, before) = bus.propose(bus.observe(None, || facts("/a/")), &NoReading);
    let widgets = before.widgets.iter();
    widgets
        .map(|(plugin, one)| (plugin.to_string(), one.html().as_str().to_owned()))
        .collect()
}

/// specs/035-theme-regions-widgets FR-030 and FR-031.
#[test]
fn a_plugin_gives_the_widgets_that_it_declares() {
    let (a, b) = (widget("offers", "a"), widget("note", "b"));
    let sandbox = making(
        FakeSandbox::default(),
        "acme/a",
        &[&a, &widget("lost", "a"), &a],
    );
    let sandbox = making(sandbox, "acme/b", &[&b]);
    let plugins = ["acme/b", "acme/a"].map(|id| (id, &ALL[..1]));
    let bus = bus(&plugins, sandbox);
    let given = [("acme/a", "a"), ("acme/a", "a"), ("acme/b", "b")];
    assert_eq!(
        widgets(&bus),
        given.map(|(plugin, html)| (plugin.to_owned(), html.to_owned()))
    );
    let (ok, no) = (Ok(()), Err(ProposalRefusal::Value));
    assert_eq!(bus.sandbox().answers(), [ok, no, ok, ok]);
}

/// The insertions and widgets of a handler have one limit, 128 KiB.
#[test]
fn widgets_count_with_what_a_handler_inserts() {
    let large = "a".repeat(16 << 10);
    let insertion = format!(r#"{{"insert":"body-end","html":{large:?}}}"#);
    let (large, small) = (widget("offers", &large), widget("offers", "a"));
    let mut all = vec![insertion.as_str(); 4];
    all.extend([large.as_str(); 4]);
    all.extend([small.as_str(), "{\"status\":410}"]);
    let bus = bus(
        &[("acme/a", &ALL[..1])],
        making(FakeSandbox::default(), "acme/a", &all),
    );
    assert_eq!(widgets(&bus).len(), 4);
    let answers = bus.sandbox().answers();
    assert_eq!(answers[..8], [Ok(()); 8]);
    assert_eq!(answers[8..], [Err(ProposalRefusal::TooLarge), Ok(())]);
}

/// HTML with an `id` can be inserted once, and a widget may be at several places: what is kept of the one
/// says nothing about the other.
#[test]
fn html_with_an_id_is_no_widget_whichever_comes_first() {
    let html = "<p id=\"a\">a</p>";
    let insertion = format!(r#"{{"insert":"body-end","html":{html:?}}}"#);
    let widget = widget("offers", html);
    let (ok, no) = (Ok(()), Err(ProposalRefusal::Markup));
    for (all, expected) in [
        ([&insertion, &widget], [ok, no]),
        ([&widget, &insertion], [no, ok]),
    ] {
        let all = all.map(String::as_str);
        let sandbox = making(FakeSandbox::default(), "acme/a", &all);
        let bus = bus(&[("acme/a", &ALL[..1])], sandbox);
        assert_eq!(widgets(&bus), []);
        assert_eq!(bus.sandbox().answers(), expected);
    }
}

#[test]
fn a_plugin_that_fails_gives_no_widget() {
    let ending = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&widget("offers", "a")]);
    let sandbox = making(sandbox, "acme/b", &[&widget("offers", "b")]);
    let sandbox = sandbox.running(&module("acme/a"), [Invocation::ended(ending)]);
    let plugins = [("acme/a", &ALL[..1]), ("acme/b", &ALL[..1])];
    let bus = bus(&plugins, sandbox);
    assert_eq!(widgets(&bus), [("acme/b".to_owned(), "b".to_owned())]);
}

#[test]
fn a_widget_after_the_page_was_made_is_too_late() {
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&widget("offers", "a")]);
    let bus = bus(&[("acme/a", &["response.answering"])], sandbox);
    assert_eq!(visit(&bus, "/a/"), (site_page(PAGE), None));
    assert_eq!(bus.sandbox().answers(), [Err(ProposalRefusal::TooLate)]);
}

#[test]
fn no_page_is_made_with_widgets_in_a_feed_a_dry_run_or_without_a_theme() {
    let accepting = || Some(AcceptanceRules::default());
    let dry = Mode::Development { dry_run: true };
    for (rules, mode, feed, there) in [
        (accepting(), Mode::Serving, None, 1),
        (accepting(), Mode::Serving, Some(FeedFormat::Rss), 0),
        (accepting(), dry, None, 0),
        (None, Mode::Serving, None, 0),
    ] {
        let sandbox = making(FakeSandbox::default(), "acme/a", &[&widget("offers", "a")]);
        let bus = bus_with(&[("acme/a", &ALL[..1])], sandbox, rules, mode);
        let (_, before) = bus.propose(bus.observe(feed, || facts("/a/")), &NoReading);
        assert_eq!(before.widgets.len(), there, "{mode:?} {feed:?}");
        assert_eq!(bus.sandbox().answers(), [Ok(())]);
    }
}
