//! Process tests of the events of `whisper serve` (specs/022-event-bus-phases US1, research R5
//! and R10).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use adapter_config::TomlFiles;
use adapter_http::{IngressRules, Limits, Listening, Server};
use adapter_sandbox::{MemoryStates, PreparedModule, WasmSandbox};
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{
    Call, CheckPorts, EventBus, Invocation, LoadedExtension, LoadedExtensions, LogLine, Operation,
    Sandbox, SandboxError, Surroundings, check_package,
};
use application::serving::{Answer, FoundItem};
use domain::configuration::BaseAddress;
use domain::content::ContentKind;
use domain::extension::Access;
use domain::ingress::{CorsRules, RateLimit, TrustedProxies};
use domain::media::MediaType;
use domain::repository::CommitId;
use domain::serving_way::LoopbackAddress;
use jiff::Timestamp;
use serde_json::json;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakePackageFiles, page, proposing};

use domain::extension::PackagePath;
use domain::extension::{Capability, Need};
use testkit::http::{ask, get};
use testkit::packages::{Package, modules};

use crate::extension_load::{codes, served, site, told};
use crate::extensions::{Shop, acme};
use crate::site_repository::{KEY, ONE, Site, site_toml};
use crate::terminal::Terminal;

/// Ctrl+C as a terminal sends it.
pub const CTRL_C: &str = "\u{3}";

/// Every event there is.
pub const EVENTS: [&str; 6] = [
    "request.received",
    "content.resolved",
    "response.answering",
    "response.sent",
    "system.started",
    "system.stopping",
];

/// The plugin `id`, which subscribes to `events` and writes each to the log, signed.
pub fn listener(id: &str, events: &[&str]) -> Package {
    Package::plugin(id, "1.0.0")
        .subscribing(events)
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Required)
        .signed(&acme())
        .unwrap()
}

/// A site with a page, a redirect, and a media file, and the extensions `packages`, each granted
/// what it asks.
pub fn listened(packages: &[(&str, &Package)]) -> Site {
    let site = site(packages);
    let toml = format!(
        "{}\n[[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n",
        site_toml(ONE)
    );
    let grants: Vec<_> = packages
        .iter()
        .map(|(id, _)| {
            format!("\n[grants.\"{id}\"]\ncapabilities = [\"log\", \"observe-requests\"]\n")
        })
        .collect();
    let grants = format!("schema = 1\nkind = \"grants\"\n{}", grants.concat());
    let mut files: Vec<(&str, &[u8])> = vec![
        ("site.toml", toml.as_bytes()),
        (
            "content/pages/about.md",
            b"---\ntitle: About\nauthor: ana\nstatus: published\n---\nUs\n",
        ),
        ("media/a.txt", b"some text"),
    ];
    // A policy without any grants is not valid.
    if !packages.is_empty() {
        files.push(("policy/grants.toml", grants.as_bytes()));
    }
    site.commit("main", &files);
    site
}

/// `whisper serve` of `site` in a terminal, which writes what is logged, and its address.
pub fn serving(site: &Site) -> (Terminal, SocketAddr) {
    let home = site.work.join("home").display().to_string();
    let args = [
        "serve",
        "--settings",
        "settings.toml",
        "--listen",
        "127.0.0.1:0",
    ];
    let env = [
        ("HOME", home.as_str()),
        ("WHISPER_SECRETS_KEY", KEY),
        ("WHISPER_LOG", "info"),
    ];
    let mut terminal = Terminal::run(&site.work, &args, &env);
    let shown = terminal.wait_for("fingerprint sha256:");
    let (_, after) = shown.split_once("http://").unwrap();
    let (address, _) = after.split_once('/').unwrap();
    (terminal, address.parse().unwrap())
}

/// What the extensions said, in order: the texts of the log, which a terminal may have written
/// other things between.
fn said(shown: &str) -> Vec<String> {
    by_whom(shown).into_iter().map(|(_, text)| text).collect()
}

/// The same, each with the extension that said it.
pub fn by_whom(shown: &str) -> Vec<(String, String)> {
    shown
        .split("an extension says extension=")
        .skip(1)
        .filter_map(|rest| rest.split_once(" text=\""))
        .map(|(id, rest)| {
            let mut text = String::new();
            let mut characters = rest.chars();
            while let Some(character) = characters.next() {
                match character {
                    '"' => break,
                    '\\' => text.extend(characters.next()),
                    other => text.push(other),
                }
            }
            (id.to_owned(), text)
        })
        .collect()
}

/// `text` without the time it took.
fn timeless(text: &str) -> String {
    match text.split_once("\"milliseconds\":") {
        Some((before, after)) => {
            let rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
            format!("{before}\"milliseconds\":0{rest}")
        }
        None => text.to_owned(),
    }
}

#[test]
fn a_plugin_hears_every_event_of_requests_and_of_the_server() {
    let site = listened(&[("acme/all", &listener("acme/all", &EVENTS))]);
    let (mut terminal, address) = serving(&site);
    assert_eq!(get(address, "/_whisper/health").unwrap().status, 200);
    let headers = ["User-Agent: tester", "Cookie: secret=1"];
    for (target, status, times) in [
        ("/about/?a=1", 200, 1),
        ("/old/", 301, 1),
        ("/media/a.txt", 200, 2),
    ] {
        assert_eq!(
            ask(address, "GET", target, &headers).unwrap().status,
            status
        );
        // What was sent is heard after the answer, so the next request waits for it.
        terminal.wait_for_times(
            &format!(r#"\"status\":{status},\"feed\":null,\"bytes\""#),
            times,
        );
    }
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
    let commit = format!("{{\"commit\":\"{}\"}}", site.head("main"));
    let received = |path: &str, query: &str| {
        format!(
            "{{\"method\":\"GET\",\"path\":\"{path}\",\"query\":{query},\"feed\":null,\
             \"headers\":{{\"user-agent\":\"tester\"}},\"cut\":[]}}"
        )
    };
    let sent = |status: u16, bytes: usize| {
        format!(
            "{{\"status\":{status},\"feed\":null,\"bytes\":{bytes},\"complete\":true,\"milliseconds\":0,\"cut\":[]}}"
        )
    };
    // The handler calls every host function for each event; none of them dispatches another
    // (specs/022-event-bus-phases research R7), so these are all that ran.
    let said: Vec<String> = said(&shown).iter().map(|text| timeless(text)).collect();
    let answering = |at: usize| said.get(at).map_or("", String::as_str);
    assert!(
        answering(3).starts_with("{\"status\":200,\"feed\":null,\"headers\":{"),
        "{said:?}"
    );
    assert!(
        answering(9).starts_with("{\"status\":200,\"feed\":null,\"headers\":{"),
        "{said:?}"
    );
    let page = answering(3)
        .split("\"content-length\":\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap()
        .parse()
        .unwrap();
    let expected = [
        commit.clone(),
        received("/about/", "\"a=1\""),
        "{\"kind\":\"page\",\"address\":\"/about/\",\"cut\":[]}".to_owned(),
        answering(3).to_owned(),
        sent(200, page),
        received("/old/", "null"),
        "{\"status\":301,\"feed\":null,\"headers\":{\"cache-control\":\"max-age=3600\",\"content-length\":\"0\",\
         \"location\":\"/about/\"},\"cut\":[]}"
            .to_owned(),
        sent(301, 0),
        received("/media/a.txt", "null"),
        answering(9).to_owned(),
        sent(200, 9),
        commit,
    ];
    assert_eq!(said, expected);
}

#[test]
fn stopping_ends_in_time_with_twenty_handlers_that_use_all_they_may() {
    let spinning = modules::text(
        "(module (memory (export \"memory\") 1)
            (func (export \"whispercms_event\") (param i32 i32) (loop br 0)))",
    );
    let ids: Vec<String> = (0..20)
        .map(|number| format!("acme/spin{number:02}"))
        .collect();
    let packages: Vec<(&str, Package)> = ids
        .iter()
        .map(|id| {
            let package = Package::plugin(id, "1.0.0")
                .subscribing(&["system.stopping"])
                .with(PackagePath::MODULE, &spinning)
                .signed(&acme())
                .unwrap();
            (id.as_str(), package)
        })
        .collect();
    let packages: Vec<(&str, &Package)> = packages.iter().map(|(id, p)| (*id, p)).collect();
    let site = listened(&packages);
    let (terminal, address) = serving(&site);
    assert_eq!(get(address, "/about/").unwrap().status, 200);
    let asked = Instant::now();
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    // `finish` waits half a second for the rest of what is shown.
    assert!(asked.elapsed() < Limits::default().finishing, "{shown}");
    assert!(succeeded && shown.contains("stopped"), "{shown}");
    assert!(!shown.contains("before they were finished"), "{shown}");
    let failed = shown
        .matches("an invocation of an extension failed")
        .count();
    assert_eq!(failed, 20, "{shown}");
}

/// Request `number` of those that [`the_same_requests_are_heard_the_same_way`] sends: its target and
/// headers, of a few kinds, with numbers that a simple generator gives.
pub fn generated(number: u64) -> (String, Vec<String>) {
    let random = number
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407)
        >> 33;
    let target = match random % 6 {
        0 => "/about/".to_owned(),
        1 => format!("/about/?page={}", random % 97),
        2 => "/old/".to_owned(),
        3 => "/media/a.txt".to_owned(),
        4 => format!("/missing/{}/", random % 1_000),
        _ => format!("/media/none-{}.txt", random % 13),
    };
    let headers = vec![
        format!("User-Agent: tester/{}", random % 7),
        format!("Accept-Language: de;q=0.{}", random % 10),
        format!("Cookie: session={random}"),
        format!("Referer: http://localhost:8080/{}", random % 5),
    ];
    (target, headers)
}

/// Handler calls: each with its event and level, and what it wrote.
pub type Record = Vec<(String, String)>;

/// The real sandbox, which records what each handler wrote, for which event, as it was written.
#[derive(Default)]
struct Recording {
    sandbox: WasmSandbox,
    heard: Mutex<Vec<(String, LogLine)>>,
}

impl Sandbox for Recording {
    type Module = PreparedModule;

    fn prepare(&self, module: &[u8]) -> Result<PreparedModule, SandboxError> {
        self.sandbox.prepare(module)
    }

    fn run(
        &self,
        module: &PreparedModule,
        call: &Call,
        access: &Access,
        around: &mut impl Surroundings,
    ) -> Invocation {
        let result = self.sandbox.run(module, call, access, around);
        let event = call
            .event
            .as_ref()
            .map_or("start", |event| event.during().as_str());
        let mut heard = self.heard.lock().unwrap();
        heard.extend(
            result
                .lines
                .iter()
                .map(|line| (event.to_owned(), line.clone())),
        );
        result
    }
}

/// Three plugins that subscribe to every event and write each to the log, one at each of the
/// levels 0 to 2.
fn three_plugins() -> Vec<(&'static str, Package)> {
    let ids = ["acme/one", "acme/three", "acme/two"].into_iter().zip(0..);
    ids.map(|(id, level)| {
        let package = listener(id, &EVENTS).with(PackagePath::MODULE, &modules::echoing(level));
        (id, package.signed(&acme()).unwrap())
    })
    .collect()
}

/// `packages`, in the order of their names, loaded with what they ask.
fn loaded(sandbox: &Recording, packages: &[(&str, Package)]) -> LoadedExtensions<PreparedModule> {
    let loaded = packages
        .iter()
        .map(|(id, package)| {
            let files_of = package.files();
            let folder = Path::new("/").join(id);
            let files = package.add_to(FakePackageFiles::default(), &folder);
            let ports = CheckPorts {
                files: &files,
                documents: &TomlFiles,
                verifier: &SshSignatures,
                modules: &WasmModules::default(),
                metrics: &FakeMetrics::default(),
                templates: &adapter_templates::Templates,
                settings: None,
            };
            let package = check_package(&ports, &folder, None, None, Operation::Validate).unwrap();
            let requests = package.manifest().capabilities.clone();
            let grants = requests.keys().copied().collect();
            let bytes = files_of.get(PackagePath::MODULE).unwrap();
            let module = sandbox.prepare(bytes).unwrap();
            LoadedExtension {
                access: Access::decide(&requests, &grants).unwrap(),
                package,
                module,
                templates: None::<()>,
                settings: None,
                sources: application::extensions::CheckedSettings::default(),
            }
        })
        .collect();
    LoadedExtensions {
        loaded,
        ..LoadedExtensions::default()
    }
}

/// Every handler call of a server of `packages` that wrote to the log, which gets the requests of [`generated`]: those before an answer in their order, and those after, which run
/// beside the next request, sorted; each without the time it took.
pub fn heard(packages: &[(&str, Package)], requests: u64) -> (Record, Record) {
    let sandbox = Recording::default();
    let extensions = loaded(&sandbox, packages);
    let commit = CommitId::parse(&"ab".repeat(20)).unwrap();
    let metrics = FakeMetrics::default();
    let bus = Arc::new(EventBus::new(
        sandbox,
        MemoryStates::default(),
        metrics,
        extensions,
        commit,
        proposing("http://localhost:8080/", None).unwrap(),
    ));
    let item = FoundItem {
        kind: ContentKind::Page,
        address: "/about/".to_owned(),
    };
    let redirect = Answer::Redirect {
        location: "/about/".to_owned(),
        permanent: true,
    };
    let answers = FakeAnswers::default()
        .with("/about/", page("hello"))
        .finding("/about/", item)
        .with("/old/", redirect)
        .with_file("/media/a.txt", b"some text", MediaType::UNKNOWN);
    let listen = LoopbackAddress::new("127.0.0.1:0".parse().unwrap()).unwrap();
    let server = Server::bind(Listening::SameMachine(listen)).unwrap();
    let (address, stopper) = (server.address(), server.stopper());
    let rules = IngressRules {
        trusted_proxies: TrustedProxies::default(),
        rate_limit: Some(RateLimit::new(1_000_000, Some(1_000_000)).unwrap()),
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("http://localhost:8080/").unwrap(),
        kept_out: false,
    };
    let phases = Arc::clone(&bus);
    let counted: &'static FakeMetrics = Box::leak(Box::default());
    let running = thread::spawn(move || {
        server.run(
            Limits::default(),
            rules,
            Arc::new(answers),
            phases,
            Timestamp::now,
            counted,
        )
    });
    for number in 0..requests {
        let (target, headers) = generated(number);
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        let _ = ask(address, "GET", &target, &headers).unwrap();
    }
    stopper.stop();
    running.join().unwrap();
    let heard = bus.sandbox().heard.lock().unwrap().clone();
    let (mut sent, before): (Vec<_>, Vec<_>) = heard
        .into_iter()
        .map(|(event, line)| (format!("{event} {:?}", line.level), timeless(&line.text)))
        .partition(|(event, _)| event.starts_with("response.sent"));
    sent.sort();
    (before, sent)
}

/// specs/022-event-bus-phases SC-004, with the server, the bus, and the sandbox of `whisper serve`.
#[test]
fn the_same_requests_are_heard_the_same_way() {
    let plugins = three_plugins();
    let first = heard(&plugins, 1_000);
    let (before, sent) = &first;
    let received = before
        .iter()
        .filter(|(event, _)| event.starts_with("request.received"));
    assert_eq!(received.count(), 3_000);
    assert_eq!(sent.len(), 3_000);
    // Each plugin, at its level, heard the stop.
    let stopping = before
        .iter()
        .filter(|(event, _)| event.starts_with("system.stopping"));
    assert_eq!(stopping.count(), 3);
    assert_eq!(heard(&plugins, 1_000), first);
}

/// specs/022-event-bus-phases contracts/whisper-cli.md: what `whisper serve` registered for each
/// extension, and what it left out.
#[test]
fn the_report_names_the_events_of_each_extension_and_those_left_out() {
    let all = listener("acme/all", &EVENTS);
    let quiet = Package::plugin("acme/quiet", "1.0.0")
        .subscribing(&["request.received", "system.started"])
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .signed(&acme())
        .unwrap();
    let site = site(&[("acme/all", &all), ("acme/quiet", &quiet)]);
    let grants = "schema = 1\nkind = \"grants\"\n\n\
                  [grants.\"acme/all\"]\ncapabilities = [\"log\", \"observe-requests\"]\n\n\
                  [grants.\"acme/quiet\"]\ncapabilities = [\"log\"]\n";
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let (extensions, _) = served(&site);
    let events: Vec<_> = extensions["loaded"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["id"].clone(), one["events"].clone()))
        .collect();
    assert_eq!(
        events,
        [
            (json!("acme/all"), json!(EVENTS)),
            (json!("acme/quiet"), json!(["system.started"]))
        ]
    );
    let (output, errors) = told(&site);
    let line = format!(
        "\nextensions  acme/all 1.0.0 (plugin) log observe-requests; events {}, \
         acme/quiet 1.0.0 (plugin) log; events system.started\n",
        EVENTS.join(" ")
    );
    assert!(output.contains(&line), "{output}");
    let warning = "warning: the extension acme/quiet does not get request.received, as the policy \
                   does not grant it `observe-requests`; `whisper validate` tells how to grant it\n";
    assert!(errors.contains(warning), "{errors}");
}

/// specs/022-event-bus-phases research R2.
#[test]
fn validate_reports_the_problems_of_events() {
    let shop = Shop::new();
    let extensions = shop.site().join("extensions");
    let install = |id: &str, package: Package| {
        let package = package.signed(&acme()).unwrap();
        package.write(&extensions.join(id)).unwrap();
    };
    let events = ["request.recieved", "system.started", "system.started"];
    let typo = Package::plugin("acme/typo", "1.0.0")
        .subscribing(&events)
        .requesting(Capability::Log, Need::Optional);
    install("acme/typo", typo);
    let end = "host_interface = \"^0.3\"\n";
    let deaf = Package::plugin("acme/deaf", "1.0.0")
        .manifest_with(end, &format!("{end}events = [\"system.started\"]\n"));
    install("acme/deaf", deaf);
    assert_eq!(
        codes(&shop),
        ["duplicate-event", "events-without-handler", "unknown-event"]
    );
}

/// The blocks of `language` under the example of docs/guide/extensions.md, in order.
fn example(language: &str) -> Vec<String> {
    const DOCS: &str = include_str!("../../../../docs/guide/extensions.md");
    let (_, section) = DOCS.split_once("\n### An example\n").unwrap();
    let (section, _) = section.split_once("\n## ").unwrap();
    let fence = format!("```{language}\n");
    section
        .split(fence.as_str())
        .skip(1)
        .filter_map(|block| block.split_once("```").map(|(text, _)| text.to_owned()))
        .collect()
}

/// specs/022-event-bus-phases FR-024: the examples of the documentation work as they are written.
#[test]
fn the_documented_examples_run_as_they_say() {
    let (modules, manifests) = (example("wat"), example("toml"));
    assert_eq!((modules.len(), manifests.len()), (2, 2));
    let package = |at: usize| {
        let (module, manifest) = (modules.get(at).unwrap(), manifests.get(at).unwrap());
        Package::plugin("acme/any", "1.0.0")
            .with("extension.toml", manifest.as_bytes())
            .with("module.wasm", &modules::text(module))
            .signed(&acme())
            .unwrap()
    };
    let (hello, requests) = (package(0), package(1));
    let site = listened(&[("acme/hello", &hello), ("acme/requests", &requests)]);
    let (mut terminal, address) = serving(&site);
    let headers = ["User-Agent: reader"];
    assert_eq!(ask(address, "GET", "/old/", &headers).unwrap().status, 301);
    terminal.wait_for(r#"\"path\":\"/old/\""#);
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
    let request = "{\"method\":\"GET\",\"path\":\"/old/\",\"query\":null,\
                   \"feed\":null,\"headers\":{\"user-agent\":\"reader\"},\"cut\":[]}";
    assert_eq!(
        by_whom(&shown),
        [
            (
                "acme/hello".to_owned(),
                "Hello from an extension".to_owned()
            ),
            ("acme/requests".to_owned(), request.to_owned())
        ]
    );
}
