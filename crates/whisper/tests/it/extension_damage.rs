//! Damaged and random packages with the real adapters: each is refused, soon, and none ends the
//! program (specs/020-extension-packages SC-008, research R17).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use adapter_config::TomlFiles;
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{CheckPorts, Operation, check_package};
use testkit::fakes::{FakeMetrics, FakePackageFiles};
use testkit::git::Signer;
use testkit::packages::Package;

use crate::extensions::{acme, gallery};

/// How many kinds of damage there are.
pub const KINDS: u64 = 8;

/// Numbers that look random, the same for the same start.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(end.max(1)).unwrap()).unwrap()
    }

    fn bytes(&mut self, most: usize) -> Vec<u8> {
        let count = self.below(most);
        (0..count).map(|_| self.next().to_le_bytes()[0]).collect()
    }
}

/// `package` with the damage of case `number`.
fn damaged(package: &Package, number: u64) -> Package {
    let mut numbers = Numbers(number);
    let paths: Vec<&String> = package.files().keys().collect();
    let path = paths[numbers.below(paths.len())].clone();
    let mut bytes = package.files()[&path].clone();
    let at = numbers.below(bytes.len());
    match number % KINDS {
        0 => bytes[at] ^= 1 << numbers.below(8),
        1 => bytes.truncate(at),
        2 => {
            let more = [vec![b'x'], numbers.bytes(200)].concat();
            bytes.splice(at..at, more);
        }
        3 => {
            bytes.drain(at..=at);
        }
        4 => bytes = [vec![b'?'], numbers.bytes(2_000)].concat(),
        5 => {
            for _ in 0..4 {
                let (from, to) = (numbers.below(bytes.len()), numbers.below(bytes.len()));
                bytes.swap(from, to);
            }
            bytes.push(b'\n');
        }
        6 => return package.clone().without(&path),
        _ => {
            let name = String::from_utf8_lossy(&numbers.bytes(40)).replace(['/', '\\'], "-");
            return package.clone().with(&format!("assets/{name}?"), &bytes);
        }
    }
    package.clone().with(&path, &bytes)
}

/// Checks the damaged package number `number`, and again with a list and a signature that fit it, so
/// that its damage is met by what reads the manifest and the module; gives the time of the slower.
pub fn check(package: &Package, signer: &Signer, number: u64) -> Duration {
    let metrics = FakeMetrics::default();
    let check = |package: &Package| {
        let files = package.add_to(FakePackageFiles::default(), Path::new("/p"));
        let ports = CheckPorts {
            files: &files,
            documents: &TomlFiles,
            verifier: &SshSignatures,
            modules: &WasmModules::default(),
            metrics: &metrics,
            templates: &adapter_templates::Templates,
            settings: None,
        };
        let started = Instant::now();
        let folder = Path::new("/p");
        let checked = check_package(&ports, folder, None, None, Operation::Validate);
        (checked.is_ok(), started.elapsed())
    };
    let damaged = damaged(package, number);
    let (accepted, first) = check(&damaged);
    assert!(!accepted, "case {number} was accepted");
    // Who signs it may make any package; it must only never do harm.
    let (_, second) = check(&damaged.signed(signer).unwrap());
    first.max(second)
}

#[test]
fn every_kind_of_damage_is_refused() {
    let (package, signer) = (gallery("1.0.0"), acme());
    for number in 0..KINDS * 32 {
        check(&package, &signer, number);
    }
}
