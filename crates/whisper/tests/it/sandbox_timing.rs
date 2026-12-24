//! What running extensions costs, and that hostile ones cost no more than they may:
//! specs/021-extension-sandbox-host SC-002 to SC-007. The bounds of time are the spec's in builds
//! without debug assertions and ten times them otherwise. Unix only, for `ps`.
#![cfg(unix)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use adapter_config::TomlFiles;
use adapter_sandbox::{MemoryStates, WasmSandbox};
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{
    Call, CheckPorts, InvokePorts, Invoked, LoadedExtension, NoSurroundings, Operation, Sandbox,
    check_package, invoke,
};
use domain::extension::InvocationLimits;
use testkit::attackers::attackers;
use testkit::conformance::sandbox::log_access;
use testkit::fakes::{FakeMetrics, FakePackageFiles};
use testkit::http::Connection;
use testkit::packages::{Package, modules};
use testkit::random_modules;

use crate::extension_timing::{MANY, install, kept_by, loaded, ordinary, start};
use crate::extensions::acme;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// How many threads can work at the same moment here.
fn processors() -> usize {
    thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// SC-002: each with half of the memory and little work, so that a million are done in minutes.
#[test]
fn a_million_random_modules_do_no_harm() {
    let _measuring = MEASURING.lock();
    let cases: u64 = if cfg!(debug_assertions) {
        5_000
    } else {
        1_000_000
    };
    let limits = InvocationLimits {
        work: 20_000,
        portion: 10_000,
        time: Duration::from_mins(1),
        at_once: processors(),
        ..InvocationLimits::STANDARD
    };
    let sandbox = WasmSandbox::new(limits);
    let next = AtomicU64::new(0);
    let started = Instant::now();
    let slowest = thread::scope(|scope| {
        let workers: Vec<_> = (0..processors())
            .map(|_| {
                scope.spawn(|| {
                    let mut slowest = Duration::ZERO;
                    loop {
                        let seed = next.fetch_add(1, Ordering::Relaxed);
                        if seed >= cases {
                            return slowest;
                        }
                        let started = Instant::now();
                        let module = sandbox.prepare(&random_modules::module(seed)).unwrap();
                        let access = log_access(seed.is_multiple_of(2));
                        let ended = sandbox.run(
                            &module,
                            &Call::start(&limits),
                            &access,
                            &mut NoSurroundings,
                        );
                        slowest = slowest.max(started.elapsed());
                        assert!(ended.work <= limits.work, "{seed}");
                        assert!(ended.lines.len() <= limits.lines, "{seed}");
                        assert!(
                            ended
                                .lines
                                .iter()
                                .all(|line| line.text.len() <= limits.line),
                            "{seed}"
                        );
                        assert!(seed.is_multiple_of(2) || ended.lines.is_empty(), "{seed}");
                    }
                })
            })
            .collect();
        let slowest = workers.into_iter().map(|worker| worker.join().unwrap());
        slowest.max().unwrap()
    });
    let (memory, _) = usage(std::process::id());
    println!(
        "{cases} modules in {:?}, the slowest {slowest:?}, {memory} KB",
        started.elapsed()
    );
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
    assert!(memory < 512 * 1024, "{memory} KB");
}

/// SC-003, with the limits of servers.
#[test]
fn no_attacker_runs_longer_than_it_may() {
    let _measuring = MEASURING.lock();
    let sandbox = WasmSandbox::default();
    let most = InvocationLimits::STANDARD.time + Duration::from_millis(10) * SLACK;
    for attacker in attackers() {
        let module = sandbox.prepare(&attacker.module()).unwrap();
        let slowest = (0..20).map(|_| {
            let started = Instant::now();
            sandbox.run(
                &module,
                &Call::start(&InvocationLimits::STANDARD),
                &log_access(false),
                &mut NoSurroundings,
            );
            started.elapsed()
        });
        let slowest = slowest.max().unwrap();
        println!("{}: {slowest:?}", attacker.name);
        assert!(slowest < most, "{}: {slowest:?}", attacker.name);
    }
}

/// SC-004: the attackers are beside the server and not in it, as nothing in it calls an extension for
/// a visitor yet. They take from it what they would: processors and memory.
#[test]
fn visitors_are_answered_while_extensions_attack() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 10_000, 10);
    let server = Serving::start(&site, &[]);
    let address = server.address;
    let sandbox = WasmSandbox::default();
    let modules: Vec<_> = attackers()
        .iter()
        .map(|attacker| sandbox.prepare(&attacker.module()).unwrap())
        .collect();
    let (stopping, attacks) = (AtomicBool::new(false), AtomicU64::new(0));
    let slow = thread::scope(|scope| {
        for _ in 0..processors().div_ceil(4) {
            scope.spawn(|| {
                for module in modules.iter().cycle() {
                    if stopping.load(Ordering::SeqCst) {
                        return;
                    }
                    sandbox.run(
                        module,
                        &Call::start(&InvocationLimits::STANDARD),
                        &log_access(true),
                        &mut NoSurroundings,
                    );
                    attacks.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        let slow = fifty_visitors(|visitor| over(Connection::open(address).unwrap(), visitor));
        stopping.store(true, Ordering::SeqCst);
        slow
    });
    println!("{} attacks meanwhile", attacks.into_inner());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// The memory in kilobytes of an idle server of a site of 1,000 posts with `modules`.
fn idle(modules: &[Vec<u8>]) -> u64 {
    let site = site_with(&site_toml(ONE), 1_000, 10);
    install(&site, modules);
    let _ = start(&site);
    let server = Serving::start(&site, &[]);
    assert_eq!(loaded(&server), modules.len(), "{}", server.report);
    thread::sleep(Duration::from_secs(2));
    usage(server.child.id()).0
}

/// SC-005: what each extension adds, measured with 20 more of them. What the checks at a start worked
/// with comes once, however many there are: the system's allocator may keep it for the process.
#[test]
fn loaded_extensions_take_little_memory() {
    const ONCE: u64 = 16 * 1024;
    let _measuring = MEASURING.lock();
    let (some, twice) = (ordinary(MANY), ordinary(2 * MANY));
    let bytes = |modules: &[Vec<u8>]| modules.iter().map(Vec::len).sum::<usize>();
    let (plain, extended, more) = (idle(&[]), idle(&some), idle(&twice));
    println!(
        "idle: {plain} KB, with {MANY} extensions {extended} KB, with twice as many {more} KB"
    );
    assert!(plain < 50 * 1024, "{plain} KB");
    let allowed = kept_by(MANY, bytes(&twice) - bytes(&some));
    assert!(more < extended + allowed, "more than {allowed} KB");
    let allowed = kept_by(MANY, bytes(&some)) + ONCE;
    assert!(extended < plain + allowed, "more than {allowed} KB");
}

/// SC-007.
#[test]
fn an_invocation_that_does_nothing_takes_a_tenth_of_a_millisecond() {
    let _measuring = MEASURING.lock();
    let nothing = modules::text(
        "(module (memory (export \"memory\") 1) (func (export \"whispercms_start\")))",
    );
    let package = Package::plugin("acme/a", "1.0.0").with("module.wasm", &nothing);
    let folder = Path::new("/package");
    let files = package.signed(&acme()).unwrap();
    let files = files.add_to(FakePackageFiles::default(), folder);
    let ports = CheckPorts {
        files: &files,
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules: &WasmModules::default(),
        metrics: &FakeMetrics::default(),
        templates: &adapter_templates::Templates,
        settings: None,
    };
    let sandbox = WasmSandbox::default();
    let extension = LoadedExtension {
        package: check_package(&ports, folder, None, None, Operation::Validate).unwrap(),
        access: log_access(true),
        module: sandbox.prepare(&nothing).unwrap(),
        templates: None::<()>,
        settings: None,
        sources: application::extensions::CheckedSettings::default(),
    };
    let ports = InvokePorts {
        sandbox: &sandbox,
        states: &MemoryStates::default(),
        metrics: &FakeMetrics::default(),
    };
    let mut times: Vec<_> = (0..1_000)
        .map(|_| {
            let started = Instant::now();
            let result = invoke(
                &ports,
                &extension,
                &Call::start(&InvocationLimits::STANDARD),
                Duration::ZERO,
            );
            let elapsed = started.elapsed();
            assert_eq!(result, Invoked::Completed);
            elapsed
        })
        .collect();
    times.sort();
    let usual = times.get(500).copied().unwrap();
    println!("an invocation that does nothing: {usual:?}");
    assert!(usual < Duration::from_micros(100) * SLACK, "{usual:?}");
}
