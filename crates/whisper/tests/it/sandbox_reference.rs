//! How long running extensions takes, and that hostile ones take no longer than they may:
//! specs/021-extension-sandbox-host SC-002 to SC-004 and SC-007. Unix only, as `measuring` is.
#![cfg(unix)]

use std::io::{BufRead as _, BufReader};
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

use crate::extensions::acme;
use crate::machine::Machine;
use crate::many_extensions::{processors, random};
use crate::measuring::{fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// SC-002.
#[test]
fn no_random_module_of_a_million_takes_a_second() {
    let slowest = random();
    println!("the slowest of a million random modules: {slowest:?}");
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
}

/// SC-003, with the limits of servers.
#[test]
fn no_attacker_runs_longer_than_it_may() {
    let sandbox = WasmSandbox::default();
    let most = InvocationLimits::STANDARD.time + Duration::from_millis(10);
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

/// Runs every attacker again and again until `stopping`, on a quarter of the processors; gives how many there were.
#[expect(clippy::unwrap_used, reason = "a test fails by panicking")]
pub fn attack(stopping: &AtomicBool) -> u64 {
    let sandbox = WasmSandbox::default();
    let modules: Vec<_> = attackers()
        .iter()
        .map(|attacker| sandbox.prepare(&attacker.module()).unwrap())
        .collect();
    let attacks = AtomicU64::new(0);
    thread::scope(|scope| {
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
    });
    attacks.into_inner()
}

/// SC-004: the attackers are beside the server and not in it, as nothing in it calls an extension for
/// a visitor yet. They take from it what they would: processors and memory.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn visitors_are_answered_while_extensions_attack() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    let server = Serving::start(&site, &[]);
    let machine = Machine::reference().expect("the attackers are on the reference machine");
    let mut attackers =
        machine.start("run on_the_machine::extensions_attack_until_the_visitors_are_done");
    let mut lines = BufReader::new(attackers.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap() == "ATTACKING"));
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    drop(attackers.stdin.take());
    for line in lines.map_while(Result::ok) {
        println!("{line}");
    }
    assert!(attackers.wait().unwrap().success());
    assert!(slow < Duration::from_millis(50), "{slow:?}");
}

/// SC-007.
#[test]
fn an_invocation_that_does_nothing_takes_a_tenth_of_a_millisecond() {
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
    assert!(usual < Duration::from_micros(100), "{usual:?}");
}
