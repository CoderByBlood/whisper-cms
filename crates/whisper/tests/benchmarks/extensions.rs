//! Checking an extension's package, as installing it and every start do: its list, its signature,
//! its manifest, and its module (specs/020-extension-packages). And invoking a loaded extension
//! (specs/021-extension-sandbox-host).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use adapter_config::TomlFiles;
use adapter_sandbox::{MemoryStates, WasmSandbox};
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{
    AnswerFacts, Call, CheckPorts, EventBus, InvokePorts, Invoked, LoadedExtension,
    LoadedExtensions, Operation, RequestFacts, RequestPhases, Sandbox, SentFacts, check_package,
    invoke,
};
use application::proposals::Made;
use application::serving::FoundItem;
use application::telemetry::catalogue::EXTENSION_HANDLED;
use application::telemetry::{Counter, Gauge, Histogram, Label, Metrics};
use domain::certificate::CertificateFacts;
use domain::content::ContentKind;
use domain::extension::{Access, Capability, InvocationLimits, Need};
use domain::repository::CommitId;
use testkit::conformance::sandbox::log_access;
use testkit::fakes::{FakePackageFiles, proposing};
use testkit::git::Signer;
use testkit::packages::{Package, modules};

use crate::{Benchmark, Discarded, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "extensions/check",
        rounds: 6,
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
];

/// Handles every event, and does nothing with it.
const IDLE: &str = r#"(module
  (memory (export "memory") 1)
  (func (export "whispercms_event") (param i32 i32)))"#;

/// The events of a request that five idle handlers hear: four each.
const HEARD: u64 = 5 * 4;

/// Counts the handlers that completed.
#[derive(Clone, Default)]
struct Completed(Arc<AtomicU64>);

impl Metrics for Completed {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        let completed = labels.iter().any(|label| label.value() == "completed");
        if counter.name() == EXTENSION_HANDLED.name() && completed {
            self.0.fetch_add(value, Ordering::Relaxed);
        }
    }
    fn record(&self, _: &Histogram, _: f64, _: &[Label]) {}
    fn set(&self, _: &Gauge, _: f64, _: &[Label]) {}
    fn set_certificate(&self, _: &Gauge, _: f64, _: &CertificateFacts) {}
}

/// One request through every phase, with five idle handlers of each of its events, which must all
/// complete (specs/022-event-bus-phases research R13).
fn dispatch(rounds: u32) -> Result<Duration, String> {
    let module = modules::text(IDLE);
    let sandbox = WasmSandbox::default();
    let requests = BTreeMap::from([(Capability::ObserveRequests, Need::Required)]);
    let access =
        Access::decide(&requests, &BTreeSet::from([Capability::ObserveRequests])).map_err(text)?;
    let ids = ["acme/a", "acme/b", "acme/c", "acme/d", "acme/e"];
    let loaded = ids.iter().map(|id| {
        let folder = Path::new("/package");
        // After the events, which come with a module of their own.
        let package = Package::plugin(id, "1.0.0")
            .subscribing(&[
                "request.received",
                "content.resolved",
                "response.answering",
                "response.sent",
            ])
            .with("module.wasm", &module)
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
        };
        let package = check_package(&ports, folder, None, None, Operation::Validate);
        Ok(LoadedExtension {
            package: package.map_err(text)?,
            access: access.clone(),
            module: sandbox.prepare(&module).map_err(text)?,
            templates: None::<()>,
        })
    });
    let extensions = LoadedExtensions {
        loaded: loaded.collect::<Result<_, String>>()?,
        ..LoadedExtensions::default()
    };
    let commit = CommitId::parse(&"a".repeat(40)).map_err(text)?;
    let completed = Completed::default();
    let bus = EventBus::new(
        sandbox,
        MemoryStates::default(),
        completed.clone(),
        extensions,
        commit,
        proposing("https://example.com/", None).map_err(text)?,
    );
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
    let sent = SentFacts {
        status: 200,
        bytes: 1_000,
        complete: true,
        time: Duration::from_millis(1),
    };
    timed(rounds, |round| {
        let (proposed, _) = bus.propose(bus.observe(facts));
        let (answered, ()) = bus.answer(proposed, || (), answer);
        bus.finalize(bus.apply(answered, Made::Other).0, sent);
        let count = completed.0.load(Ordering::Relaxed);
        expect(count == HEARD * u64::from(round + 1), count)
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
    let folder = Path::new("/package");
    let package = Package::plugin("acme/a", "1.0.0")
        .with("module.wasm", &module)
        .requesting(Capability::Log, Need::Required)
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
    };
    let sandbox = WasmSandbox::default();
    let extension = LoadedExtension {
        package: check_package(&ports, folder, None, None, Operation::Validate).map_err(text)?,
        access: log_access(true),
        module: sandbox.prepare(&module).map_err(text)?,
        templates: None::<()>,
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
    };
    timed(rounds, |_| {
        let checked = check_package(&ports, folder, None, None, Operation::Validate);
        expect(checked.is_ok(), checked.err())
    })
}
