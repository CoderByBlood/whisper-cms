//! Checking an extension's package, as installing it and every start do: its list, its signature,
//! its manifest, and its module (specs/020-extension-packages). And invoking a loaded extension
//! (specs/021-extension-sandbox-host).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use adapter_config::TomlFiles;
use adapter_sandbox::{MemoryStates, WasmSandbox};
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::outbound::{NoPlace, Outbound, ServiceKeys, service_table};
use application::extensions::{
    AnswerFacts, Call, CheckPorts, CheckedPackage, EndpointAsked, EndpointOutcome, EventBus,
    InvokePorts, Invoked, Keys, LoadedExtension, LoadedExtensions, NoReading, Operation,
    OutcomeCall, Registered, RequestFacts, RequestPhases, Sandbox, SentFacts, check_package,
    endpoint_table, invoke,
};
use application::proposals::Made;
use application::serving::FoundItem;
use application::telemetry::catalogue::{EXTENSION_HANDLED, SERVICE_CALLS};
use application::telemetry::{Counter, Gauge, Histogram, Label, Metrics};
use domain::certificate::CertificateFacts;
use domain::configuration::BaseAddress;
use domain::content::ContentKind;
use domain::endpoint::Lookup;
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, EventName, InvocationLimits, Manifest, Need,
};
use domain::proof::Proven;
use domain::service::{ServiceCall, ServiceGrant, ServiceGrants};
use domain::setting::{FileValues, Settings};
use jiff::Timestamp;
use testkit::conformance::calling::OUTCOME;
use testkit::conformance::sandbox::log_access;
use testkit::fakes::{
    FakeInsertionMarkup, FakeKeptSnippets, FakePackageFiles, FakeServiceCaller, FakeSurroundings,
    proposing,
};
use testkit::git::Signer;
use testkit::packages::services::{self, Calling};
use testkit::packages::settings::{hundred, texts, using};
use testkit::packages::{Package, modules};

use crate::{Benchmark, Discarded, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "extensions/check",
        rounds: 8,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| check(rounds),
    },
    Benchmark {
        name: "extensions/invoke",
        rounds: 700,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| invocations(rounds),
    },
    Benchmark {
        name: "extensions/dispatch",
        rounds: 120,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| dispatch(rounds),
    },
    Benchmark {
        name: "extensions/emit",
        rounds: 250,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| emit(rounds),
    },
    Benchmark {
        name: "extensions/endpoint",
        rounds: 800,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| endpoint(rounds),
    },
    Benchmark {
        name: "extensions/service-call",
        // A plugin may make 120 calls in a minute.
        rounds: 100,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| service_call(rounds),
    },
    Benchmark {
        name: "extensions/setting",
        rounds: 400,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| settings(rounds),
    },
];

/// Handles every event, and does nothing with it.
const IDLE: &str = r#"(module
  (memory (export "memory") 1)
  (func (export "whispercms_event") (param i32 i32)))"#;

/// Five plugins.
const FIVE: [&str; 5] = ["acme/a", "acme/b", "acme/c", "acme/d", "acme/e"];

/// The events of a request.
const OF_REQUESTS: [&str; 4] = [
    "request.received",
    "content.resolved",
    "response.answering",
    "response.sent",
];

/// Counts the handlers of events that completed, and the calls to services that were answered.
#[derive(Clone, Default)]
struct Completed(Arc<AtomicU64>);

impl Metrics for Completed {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        let is = |wanted: &Counter, outcome: &str| {
            counter.name() == wanted.name() && labels.iter().any(|label| label.value() == outcome)
        };
        if is(&EXTENSION_HANDLED, "completed") || is(&SERVICE_CALLS, "answered") {
            self.0.fetch_add(value, Ordering::Relaxed);
        }
    }
    fn record(&self, _: &Histogram, _: f64, _: &[Label]) {}
    fn set(&self, _: &Gauge, _: f64, _: &[Label]) {}
    fn set_certificate(&self, _: &Gauge, _: f64, _: &CertificateFacts) {}
}

/// Requests with five idle handlers of each of their events, four each
/// (specs/022-event-bus-phases research R13).
fn dispatch(rounds: u32) -> Result<Duration, String> {
    let idle = modules::text(IDLE);
    let plugins = FIVE.map(|id| {
        // After the events, which come with a module of their own.
        let package = Package::plugin(id, "1.0.0").subscribing(&OF_REQUESTS);
        (package.with("module.wasm", &idle), idle.clone())
    });
    requests(rounds, plugins.into(), 5 * 4)
}

/// Requests during which a plugin emits an event with a text of 1 KB, of which five idle handlers are
/// told (specs/081-plugin-events SC-002).
fn emit(rounds: u32) -> Result<Duration, String> {
    let event = format!(
        r#"{{"event":"viewed","data":{{"text":"{}"}}}}"#,
        "a".repeat(1_000)
    );
    let emitting = modules::text(&format!(
        r#"(module
          (import "whispercms:plugin-events" "emit" (func $emit (param i32 i32) (result i32)))
          (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (func (export "whispercms_event") (param i32 i32)
            (if (call $emit (i32.const 0) (i32.const {})) (then unreachable))))"#,
        event.replace('"', "\\22"),
        event.len()
    ));
    let emitter = Package::plugin("acme/shop", "1.0.0")
        .subscribing(&["content.resolved"])
        .with("module.wasm", &emitting)
        .requesting(Capability::EmitEvents, Need::Required)
        .stating("[emits.viewed]\nvalues = { text = \"text\" }\n");
    let idle = modules::text(IDLE);
    let subscribers = FIVE.map(|id| {
        let package = Package::plugin(id, "1.0.0").with("module.wasm", &idle);
        let listens = "[listens.\"acme/shop:viewed\"]\nvalues = { text = \"text\" }\n";
        (package.stating(listens), idle.clone())
    });
    let plugins = subscribers.into_iter().chain([(emitter, emitting)]);
    requests(rounds, plugins.collect(), 1 + 5)
}

/// The path of the endpoint of [`webhook`].
pub const WEBHOOK: &str = "/_whisper/plugins/acme/shop/orders/17/paid";

/// A message of 1 KB, as services send them.
pub const MESSAGE: &[u8] = &[b'm'; 1_000];

/// A plugin with an endpoint that reads the message and answers with it.
pub fn webhook() -> (Package, Vec<u8>) {
    let echo = modules::Handling::saying(
        r#"{"status":200,"type":"text/plain"}"#,
        modules::Said::Message,
    );
    let module = modules::handling(&[echo]);
    let package = Package::plugin("acme/shop", "1.0.0")
        .with("module.wasm", &module)
        .requesting(Capability::ServeEndpoints, Need::Required)
        .stating(
            "[endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{number}/paid\"\n\
             headers = [\"webhook-id\"]\n",
        );
    (package, module)
}

/// The bus of a site with the plugin of [`webhook`].
pub fn webhook_phases() -> Result<impl RequestPhases, String> {
    phases(vec![webhook()])
}

/// The bus of a site with `plugins`, each with its module.
pub fn phases(plugins: Vec<(Package, Vec<u8>)>) -> Result<impl RequestPhases, String> {
    loaded(plugins).map(|(bus, _)| bus)
}

/// Requests to an endpoint, from its path to its checked answer (specs/027-plugin-endpoints SC-002).
fn endpoint(rounds: u32) -> Result<Duration, String> {
    let (bus, _) = loaded(vec![webhook()])?;
    let request = RequestFacts {
        method: "POST".to_owned(),
        path: WEBHOOK.to_owned(),
        query: None,
        headers: vec![("webhook-id".to_owned(), b"msg_1".to_vec())],
    };
    let ask = || {
        let Lookup::Found(found) = bus.endpoints().table().find(WEBHOOK, "POST") else {
            return Err("the endpoint is not found".to_owned());
        };
        let message = Proven::needless(found.endpoint, MESSAGE.to_vec());
        let message = message.ok_or("the endpoint needs a proof")?;
        let asked = EndpointAsked::new(&found, &request, Timestamp::UNIX_EPOCH, message);
        let (proposed, _) = bus.propose(bus.observe(None, || (request.clone(), None)), &NoReading);
        let answer = |_: &EndpointOutcome| AnswerFacts {
            status: 200,
            headers: Vec::new(),
        };
        let (answered, outcome) = bus.endpoint(
            proposed,
            asked,
            &mut NoPlace,
            (|outcome| outcome, answer),
            &NoReading,
        );
        bus.finalize(bus.apply(answered, Made::Endpoint).0, SENT);
        let right = matches!(&outcome, EndpointOutcome::Answered(answer) if answer.status() == 200);
        expect(right, outcome)
    };
    ask()?;
    timed(rounds, |_| ask())
}

/// What is sent of an answer.
const SENT: SentFacts = SentFacts {
    status: 200,
    bytes: 1_000,
    complete: true,
    time: Duration::from_millis(1),
};

/// The bus of the benchmarks.
type Bus = EventBus<
    WasmSandbox,
    MemoryStates,
    Completed,
    FakeInsertionMarkup,
    FakeKeptSnippets,
    (),
    FakeServiceCaller,
>;

/// A bus with `plugins` in the order of their names, each with its module, and what counts the handlers
/// that complete.
fn loaded(plugins: Vec<(Package, Vec<u8>)>) -> Result<(Bus, Completed), String> {
    let sandbox = WasmSandbox::default();
    let loaded = plugins.into_iter().map(|(package, module)| {
        let folder = Path::new("/package");
        let package = package
            .requesting(Capability::ObserveRequests, Need::Required)
            .signed(&Signer::new(1)?)
            .map_err(text)?;
        let files = package.add_to(FakePackageFiles::default(), folder);
        let ports = CheckPorts {
            files: &files,
            documents: &TomlFiles,
            verifier: &SshSignatures,
            modules: &WasmModules::default(),
            metrics: &Discarded,
            templates: &adapter_templates::Templates,
            settings: None,
        };
        let package =
            check_package(&ports, folder, None, None, Operation::Validate).map_err(text)?;
        let requested = &package.manifest().capabilities;
        let granted: BTreeSet<_> = requested.keys().copied().collect();
        let access = Access::decide(requested, &granted).map_err(text)?;
        Ok(LoadedExtension {
            access: access
                .with_services(granted_services(&package)?)
                .with_settings(Arc::new(unset(package.manifest())?)),
            package,
            module: sandbox.prepare(&module).map_err(text)?,
            templates: None::<()>,
            settings: None,
            sources: application::extensions::CheckedSettings::default(),
        })
    });
    let extensions = LoadedExtensions {
        loaded: loaded.collect::<Result<_, String>>()?,
        ..LoadedExtensions::default()
    };
    let completed = Completed::default();
    let table = endpoint_table(&extensions);
    let bus = EventBus::new(
        sandbox,
        MemoryStates::default(),
        completed.clone(),
        extensions,
        proposing("https://example.com/", None).map_err(text)?,
    );
    let registered = Registered::new(table, Keys::default());
    let bus = bus.with_endpoints(WasmSandbox::default(), registered);
    let services = service_table(bus.extensions());
    let services = (!services.is_empty()).then(|| {
        let outbound = Outbound::new(&services, &ServiceKeys::default());
        (
            WasmSandbox::default(),
            FakeServiceCaller::default(),
            outbound,
        )
    });
    Ok((bus.with_services(services), completed))
}

/// The settings that `manifest` declares, of which the site has set none.
fn unset(manifest: &Manifest) -> Result<Settings, String> {
    let base = BaseAddress::parse("https://example.com/").map_err(text)?;
    let library = domain::media::Library::NONE;
    let values = FileValues::default();
    Settings::new(&manifest.settings, &values, &base, library).map_err(text)
}

/// All services that `package` declares.
fn granted_services(package: &CheckedPackage) -> Result<ServiceGrants, String> {
    let hosts = package.manifest().services.all().keys();
    let grants = hosts.map(|host| ServiceGrant::new(host.clone(), false, true, false));
    let grants = grants.collect::<Result<_, _>>().map_err(text)?;
    ServiceGrants::new(grants).map_err(|(_, error)| text(error))
}

/// Runs both handlers of the `module` of [`service_call`] once with a minute for each. The tool that counts
/// instructions translates all that it sees for the first time, for which a handler of the bus has no time.
fn warm(module: &[u8], head: &str) -> Result<(), String> {
    let patient = InvocationLimits {
        time: Duration::from_mins(1),
        ..InvocationLimits::STANDARD
    };
    let sandbox = WasmSandbox::new(patient);
    let module = sandbox.prepare(module).map_err(text)?;
    let all = [Capability::Log, Capability::CallServices];
    let requests = all.map(|one| (one, Need::Required)).into();
    let access = Access::decide(&requests, &all.into()).map_err(text)?;
    let outcome = OutcomeCall {
        number: 0,
        length: OUTCOME.len(),
    };
    let sent = Event::sent(200, None, 1_000, true, 1);
    let mut around = FakeSurroundings::default()
        .taking()
        .with_outcome(OUTCOME, MESSAGE);
    ServiceCall::parse(head.as_bytes(), MESSAGE.to_vec()).map_err(text)?;
    for call in [
        Call::event(sent, patient.work, patient.time),
        Call::outcome(outcome, &patient),
    ] {
        let ending = sandbox.run(&module, &call, &access, &mut around).ending;
        expect(ending == Ending::Completed, ending)?;
    }
    Ok(())
}

/// Calls of two plugins, one each, with a message of 1 KB, from the handler that hands one over to the one that is told of
/// the answer. The service is a fake that answers at once (specs/028-outbound-network SC-001).
fn service_call(rounds: u32) -> Result<Duration, String> {
    let head = r#"{"service":"api.mail.example","method":"POST","path":"/v1/send","note":"17"}"#;
    let module = services::calling(&Calling {
        at_events: &[(EventName::ResponseSent.number(), &[(head, MESSAGE)])],
        ..Calling::default()
    });
    warm(&module, head)?;
    let plugins = ["acme/news", "acme/shop"].map(|id| {
        let package = Package::plugin(id, "1.0.0")
            .subscribing(&["response.sent"])
            .with("module.wasm", &module)
            .requesting(Capability::Log, Need::Required)
            .requesting(Capability::CallServices, Need::Required)
            .stating("[services.\"api.mail.example\"]\n");
        (package, module.clone())
    });
    let (bus, completed) = loaded(plugins.into())?;
    let call = || {
        let before = completed.0.load(Ordering::Relaxed);
        let facts = || {
            let request = RequestFacts {
                method: "GET".to_owned(),
                path: "/about/".to_owned(),
                query: None,
                headers: Vec::new(),
            };
            (request, None)
        };
        let answer = |(): &()| AnswerFacts {
            status: 200,
            headers: Vec::new(),
        };
        let (proposed, _) = bus.propose(bus.observe(None, facts), &NoReading);
        let (answered, ()) = bus.answer(proposed, || (), answer, &NoReading);
        bus.finalize(bus.apply(answered, Made::Other).0, SENT);
        bus.work(Instant::now());
        let count = completed.0.load(Ordering::Relaxed) - before;
        expect(count == 4, count)
    };
    // As in `requests`, what the bus does for the first time can take the time of its handlers under a
    // profiler: first of those that call, and then of those that are told.
    for _ in 0..3 {
        let _ = call();
    }
    timed(rounds, |_| call())
}

/// Requests through every phase with `plugins` in the order of their names, each with its module, whose
/// handlers must all complete: `heard` in each request.
fn requests(rounds: u32, plugins: Vec<(Package, Vec<u8>)>, heard: u64) -> Result<Duration, String> {
    let (bus, completed) = loaded(plugins)?;
    let item = FoundItem {
        kind: ContentKind::Page,
        address: "/about/".to_owned(),
    };
    let facts = || {
        let request = RequestFacts {
            method: "GET".to_owned(),
            path: "/about/".to_owned(),
            query: None,
            headers: vec![("user-agent".to_owned(), b"bench".to_vec())],
        };
        (request, Some(item.clone()))
    };
    let answer = |(): &()| AnswerFacts {
        status: 200,
        headers: vec![("content-type".to_owned(), b"text/html".to_vec())],
    };
    let request = || {
        let before = completed.0.load(Ordering::Relaxed);
        let (proposed, _) = bus.propose(bus.observe(None, facts), &NoReading);
        let (answered, ()) = bus.answer(proposed, || (), answer, &NoReading);
        bus.finalize(bus.apply(answered, Made::Other).0, SENT);
        completed.0.load(Ordering::Relaxed) - before
    };
    // The first makes the places that handlers run in. Under a profiler that takes so long that an emitter
    // has no time left for those who listen.
    request();
    timed(rounds, |_| {
        let count = request();
        expect(count == heard, count)
    })
}

/// Adds numbers a thousand times, and writes a line.
const WORKING: &str = r#"(module
  (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "hello")
  (func (export "whispercms_start") (local $n i32) (local $sum i32)
    (loop $next
      (local.set $sum (i32.add (local.get $sum) (local.get $n)))
      (i32.store (i32.const 64) (local.get $sum))
      (local.set $n (i32.add (local.get $n) (i32.const 1)))
      (br_if $next (i32.lt_u (local.get $n) (i32.const 1000))))
    (drop (call $write (i32.const 1) (i32.const 0) (i32.const 5)))))"#;

/// Invokes a loaded extension, which must come to its end.
fn invocations(rounds: u32) -> Result<Duration, String> {
    let module = modules::text(WORKING);
    let package = Package::plugin("acme/a", "1.0.0").requesting(Capability::Log, Need::Required);
    invoked(rounds, package, &module, |_| Ok(log_access(true)))
}

/// Invokes a loaded extension that reads a hundred settings of 300 characters, one after the other, as a
/// handler does that needs them all (specs/029-extension-configuration SC-006).
fn settings(rounds: u32) -> Result<Duration, String> {
    let names = hundred();
    let module = using(&names, &[EntryPoint::Start], "");
    let package = Package::plugin("acme/a", "1.0.0")
        .requesting(Capability::ReadSettings, Need::Required)
        .stating(&texts(&names));
    invoked(rounds, package, &module, |manifest| {
        let settings = unset(manifest)?;
        let granted = BTreeSet::from([Capability::ReadSettings]);
        let access = Access::decide(&manifest.capabilities, &granted).map_err(text)?;
        Ok(access.with_settings(Arc::new(settings)))
    })
}

/// Invokes the start of `package` with `module`, which must come to its end, with what `access` gives it.
fn invoked(
    rounds: u32,
    package: Package,
    module: &[u8],
    access: impl Fn(&Manifest) -> Result<Access, String>,
) -> Result<Duration, String> {
    let folder = Path::new("/package");
    let package = package
        .with("module.wasm", module)
        .signed(&Signer::new(1)?)
        .map_err(text)?;
    let files = package.add_to(FakePackageFiles::default(), folder);
    let ports = CheckPorts {
        files: &files,
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules: &WasmModules::default(),
        metrics: &Discarded,
        templates: &adapter_templates::Templates,
        settings: None,
    };
    let sandbox = WasmSandbox::default();
    let package = check_package(&ports, folder, None, None, Operation::Validate).map_err(text)?;
    let extension = LoadedExtension {
        access: access(package.manifest())?,
        package,
        module: sandbox.prepare(module).map_err(text)?,
        templates: None::<()>,
        settings: None,
        sources: application::extensions::CheckedSettings::default(),
    };
    let ports = InvokePorts {
        sandbox: &sandbox,
        states: &MemoryStates::default(),
        metrics: &Discarded,
    };
    timed(rounds, |_| {
        let result = invoke(
            &ports,
            &extension,
            &Call::start(&InvocationLimits::STANDARD),
            Duration::ZERO,
        );
        expect(result == Invoked::Completed, result)
    })
}

/// Checks a theme with a module of 100 KB, which must be accepted.
fn check(rounds: u32) -> Result<Duration, String> {
    let folder = Path::new("/package");
    let package = Package::theme("acme/gallery", "1.0.0")
        .with("module.wasm", &modules::ordinary_theme(100_000))
        .signed(&Signer::new(1)?)
        .map_err(text)?;
    let files = package.add_to(FakePackageFiles::default(), folder);
    let ports = CheckPorts {
        files: &files,
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules: &WasmModules::default(),
        metrics: &Discarded,
        templates: &adapter_templates::Templates,
        settings: None,
    };
    timed(rounds, |_| {
        let checked = check_package(&ports, folder, None, None, Operation::Validate);
        expect(checked.is_ok(), checked.err())
    })
}
