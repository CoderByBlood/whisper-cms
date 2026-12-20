//! Checking an extension's package, as installing it and every start do: its list, its signature,
//! its manifest, and its module (specs/020-extension-packages).

use std::path::Path;
use std::time::Duration;

use adapter_config::TomlFiles;
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{CheckPorts, Operation, check_package};
use testkit::fakes::FakePackageFiles;
use testkit::git::Signer;
use testkit::packages::{Package, modules};

use crate::{Benchmark, Discarded, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[Benchmark {
    name: "extensions/check",
    rounds: 6,
    tolerance: None,
    site: None,
    work: |_, rounds| check(rounds),
}];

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
