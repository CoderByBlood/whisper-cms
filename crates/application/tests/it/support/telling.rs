//! Plugins that emit events and listen to those of others, on a bus with fakes
//! (specs/081-plugin-events).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;
use std::time::Duration;

use application::extensions::outbound::{NoServices, ServiceCaller};
use application::extensions::{
    AnswerFacts, EventBus, LoadPorts, LoadedExtensions, NoReading, Occurrence, RequestEvents,
    RequestFacts, RequestPhases, Sandbox, SentFacts, load_installed,
};
use application::proposals::Made;
use application::serving::FoundItem;
use domain::content::ContentKind;
use domain::extension::{Capability, ModuleShape, Need, PluginOrder};
use domain::policy::Grants;
use domain::proposal::ScriptSources;
use domain::service::{ServiceGrant, ServiceGrants, ServiceHost};
use testkit::fakes::{
    FakeExtensionStates, FakeInsertionMarkup, FakeKeptSnippets, FakeMetrics, FakePackageFiles,
    FakeProposing, FakeSandbox, proposing,
};
use testkit::packages::{Package, modules};

use super::packages::{Shop, extension, key, module, policy};

/// A plugin of a test.
#[derive(Clone, Copy, Debug)]
pub struct Plugin<'a> {
    pub id: &'a str,
    /// The events of WhisperCMS that it handles.
    pub events: &'a [&'a str],
    /// The tables of its manifest for events of plugins.
    pub tables: &'a str,
    /// What it is granted beside `log`. It requests all as optional.
    pub granted: &'a [Capability],
}

/// All that is requested and may be granted.
pub const ALL: [Capability; 4] = [
    Capability::ServeEndpoints,
    Capability::ObserveRequests,
    Capability::EmitEvents,
    Capability::ProposeResponses,
];

/// A shop that emits `viewed` when it handles `events`.
pub const fn shop<'a>(id: &'a str, events: &'a [&'a str]) -> Plugin<'a> {
    Plugin {
        id,
        events,
        tables: "[emits.viewed]\nvalues = { product = \"text\", price = \"number\", note = \"text?\" }\n",
        granted: &ALL,
    }
}

/// A plugin that listens to `acme/shop:viewed`, and uses its price.
pub const fn counter(id: &str) -> Plugin<'_> {
    Plugin {
        id,
        events: &[],
        tables: "[listens.\"acme/shop:viewed\"]\nvalues = { price = \"number\" }\n",
        granted: &ALL,
    }
}

/// `viewed` as the shop emits it, with this price.
pub fn viewed(price: u32) -> String {
    format!(r#"{{"event":"viewed","data":{{"product":"secret-7","price":{price}}}}}"#)
}

/// Whether `plugin` is granted to wait for its services: if it asks for that.
fn waits(plugin: &Plugin<'_>) -> bool {
    plugin.tables.contains("\nwait = true")
}

/// The services that `plugin` declares. It is granted all of them.
fn services(plugin: &Plugin<'_>) -> ServiceGrants {
    let lines = plugin.tables.lines();
    let hosts = lines.filter_map(|line| line.strip_prefix("[services.\"")?.strip_suffix("\"]"));
    let wait = waits(plugin);
    let grants = hosts.map(|host| {
        let host = ServiceHost::parse(host).unwrap();
        ServiceGrant::new(host, false, true, wait).unwrap()
    });
    ServiceGrants::new(grants.collect()).unwrap()
}

/// What the module of `plugin` exports: a handler of what it has.
fn shape(plugin: &Plugin<'_>) -> ModuleShape {
    let mut shape = handlers(plugin);
    if !services(plugin).is_empty() {
        shape.exports.extend(modules::outcome_shape().exports);
    }
    shape
}

/// The handlers of events and of endpoints among them.
fn handlers(plugin: &Plugin<'_>) -> ModuleShape {
    let events = modules::echoing_shape();
    let hears = !plugin.events.is_empty() || plugin.tables.contains("[listens.");
    if !plugin.tables.contains("[endpoints.") {
        return if hears || services(plugin).is_empty() {
            events
        } else {
            ModuleShape::default()
        };
    }
    let mut shape = modules::replying_shape();
    if hears {
        let handler = |(name, _): &(String, _)| name == "whispercms_event";
        shape
            .exports
            .extend(events.exports.into_iter().filter(handler));
    }
    shape
}

/// `plugins`, loaded.
pub fn load(plugins: &[Plugin<'_>]) -> LoadedExtensions<Vec<u8>> {
    let files = plugins
        .iter()
        .fold(FakePackageFiles::default(), |files, plugin| {
            let mut package = Package::plugin(plugin.id, "1.0.0")
                .subscribing(plugin.events)
                .requesting(Capability::Log, Need::Required)
                .requesting(Capability::ObserveRequests, Need::Optional)
                .requesting(Capability::ProposeResponses, Need::Optional);
            if plugin.tables.contains("[emits.") {
                package = package.requesting(Capability::EmitEvents, Need::Optional);
            }
            if plugin.events.contains(&"content.changed") {
                package = package
                    .manifest_with("\"^0.3\"", "\"^0.3.16\"")
                    .requesting(Capability::FollowContent, Need::Optional);
            }
            if plugin.tables.contains("[endpoints.") {
                package = package.requesting(Capability::ServeEndpoints, Need::Optional);
            }
            if !services(plugin).is_empty() {
                package = package.requesting(Capability::CallServices, Need::Optional);
            }
            if waits(plugin) {
                package = package.requesting(Capability::WaitForServices, Need::Optional);
            }
            let package = package
                .stating(plugin.tables)
                .with("module.wasm", &module(plugin.id));
            // Each publisher has a key of its own.
            let key = key(if plugin.id.starts_with("acme/") { 1 } else { 2 });
            let package = package.signed_for_fakes(&key);
            package.add_to(files, &Path::new("/x").join(plugin.id))
        });
    let mut shop = Shop::new(files);
    for plugin in plugins {
        let shape = shape(plugin);
        shop.modules = shop.modules.shaping(&module(plugin.id), shape);
    }
    let grants = plugins.iter().map(|plugin| {
        let services = services(plugin);
        let calls = (!services.is_empty()).then_some(Capability::CallServices);
        let waits = waits(plugin).then_some(Capability::WaitForServices);
        let granted = [
            &[Capability::Log],
            plugin.granted,
            calls.as_slice(),
            waits.as_slice(),
        ];
        let granted = granted.concat();
        let sources = ScriptSources::default();
        Grants::with_services(extension(plugin.id), granted, sources, services).unwrap()
    });
    let policy = policy(&[("acme", &[1]), ("beta", &[2])])
        .with_grants(grants.collect())
        .unwrap();
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let order = (None, &PluginOrder::default());
    let loaded = load_installed(&ports, Path::new("/x"), &policy, order).without_templates();
    assert!(loaded.refused.is_empty(), "{:?}", loaded.refused);
    loaded
}

pub type Bus<S = FakeSandbox, V = NoServices> =
    EventBus<S, FakeExtensionStates, FakeMetrics, FakeInsertionMarkup, FakeKeptSnippets, (), V>;

/// A bus for `plugins` that run in `sandbox`.
pub fn bus<S: Sandbox<Module = Vec<u8>>>(plugins: &[Plugin<'_>], sandbox: S) -> Bus<S> {
    let judging = proposing("https://example.com/", None).unwrap();
    judging_bus(plugins, sandbox, judging)
}

/// The same, whose proposals are judged by `judging`.
pub fn judging_bus<S: Sandbox<Module = Vec<u8>>>(
    plugins: &[Plugin<'_>],
    sandbox: S,
    judging: FakeProposing,
) -> Bus<S> {
    EventBus::new(
        sandbox,
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        load(plugins),
        judging,
    )
}

/// A sandbox in which the plugins with these names emit these events in every handler.
pub fn emitting(emitters: &[(&str, &[&str])]) -> FakeSandbox {
    emitters
        .iter()
        .fold(FakeSandbox::default(), |sandbox, (id, events)| {
            sandbox.emitting(&module(id), events)
        })
}

/// A visitor asks for a post.
pub fn facts() -> (RequestFacts, Option<FoundItem>) {
    let request = RequestFacts {
        method: "GET".to_owned(),
        path: "/a/".to_owned(),
        query: None,
        headers: vec![],
    };
    let item = FoundItem {
        kind: ContentKind::Post,
        address: "/a/".to_owned(),
    };
    (request, Some(item))
}

/// All phases of one request.
pub fn request<S: Sandbox + 'static, V: ServiceCaller>(bus: &Bus<S, V>) {
    let (proposed, _) = bus.propose(bus.observe(None, facts), &NoReading);
    let answer = |(): &()| AnswerFacts {
        status: 200,
        headers: vec![],
    };
    let (answered, ()) = bus.answer(proposed, || (), answer, &NoReading);
    let applied: application::extensions::Applied<RequestEvents> =
        bus.apply(answered, Made::Other).0;
    let sent = SentFacts {
        status: 200,
        bytes: 5,
        complete: true,
        time: Duration::from_millis(3),
    };
    bus.finalize(applied, sent);
}

/// What `sandbox` ran of `plugins`: whom, and for which event. An event of a plugin has the one
/// during which it was emitted before it, as in `response.sent > acme/shop:viewed`.
pub fn ran(sandbox: &FakeSandbox, plugins: &[Plugin<'_>]) -> Vec<(String, String)> {
    let runs = sandbox.runs();
    let calls = sandbox.calls();
    runs.iter()
        .zip(calls)
        .map(|((ran, _), call)| {
            let plugin = plugins.iter().find(|one| module(one.id) == *ran);
            let event = match call.event.unwrap() {
                Occurrence::Host(event) => event.name().to_string(),
                Occurrence::Plugin { event, during } => {
                    format!("{} > {}", during.as_str(), event.name())
                }
            };
            (plugin.unwrap().id.to_owned(), event)
        })
        .collect()
}

/// The sum of the counter `name` in `metrics` over what has this value of `label`.
pub fn counted(metrics: &FakeMetrics, name: &str, (label, value): (&str, &str)) -> f64 {
    let all = metrics.recorded();
    let those = all.iter().filter(|one| {
        let has = |(key, given): &(&str, &str)| *key == label && *given == value;
        one.name == name && one.labels.iter().any(|pair| has(&(pair.0, pair.1)))
    });
    those.map(|one| one.value).sum()
}
