//! Checking an extension's package, as installing it and every start do: its list, its signature,
//! its manifest, and its module (specs/020-extension-packages). And invoking a loaded extension
//! (specs/021-extension-sandbox-host).

use std::path::Path;
use std::time::Duration;

use adapter_config::TomlFiles;
use adapter_sandbox::{MemoryStates, WasmSandbox};
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{
    CheckPorts, InvokePorts, Invoked, LoadedExtension, Operation, Sandbox, check_package, invoke,
};
use domain::extension::{Capability, EntryPoint, Need};
use testkit::conformance::sandbox::log_access;
use testkit::fakes::FakePackageFiles;
use testkit::git::Signer;
use testkit::packages::{Package, modules};

use crate::{Benchmark, Discarded, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "extensions/check",
        rounds: 6,
        tolerance: None,
        site: None,
        work: |_, rounds| check(rounds),
    },
    Benchmark {
        name: "extensions/invoke",
        rounds: 700,
        tolerance: None,
        site: None,
        work: |_, rounds| invocations(rounds),
    },
];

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
    };
    let sandbox = WasmSandbox::default();
    let extension = LoadedExtension {
        package: check_package(&ports, folder, None, None, Operation::Validate).map_err(text)?,
        access: log_access(true),
        module: sandbox.prepare(&module).map_err(text)?,
    };
    let ports = InvokePorts {
        sandbox: &sandbox,
        states: &MemoryStates::default(),
        metrics: &Discarded,
    };
    timed(rounds, |_| {
        let result = invoke(&ports, &extension, EntryPoint::Start, Duration::ZERO);
        expect(result == Invoked::Completed, result)
    })
}

/// Checks a theme with a module of 100 KB, which must be accepted.
fn check(rounds: u32) -> Result<Duration, String> {
    let folder = Path::new("/package");
    let package = Package::theme("acme/gallery", "1.0.0")
        .with("module.wasm", &modules::ordinary(100_000))
        .signed(&Signer::new(1)?)
        .map_err(text)?;
    let files = package.add_to(FakePackageFiles::default(), folder);
    let ports = CheckPorts {
        files: &files,
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules: &WasmModules::default(),
        metrics: &Discarded,
    };
    timed(rounds, |_| {
        let checked = check_package(&ports, folder, None, None, Operation::Validate);
        expect(checked.is_ok(), checked.err())
    })
}
