//! Random modules neither end the host, nor get more than they may, nor behave differently the
//! second time (specs/021-extension-sandbox-host SC-002). `sandbox_functional` of `whisper` runs a million.

use std::collections::BTreeMap;

use adapter_sandbox::WasmSandbox;
use application::extensions::{Call, NoSurroundings, Sandbox};
use domain::extension::{Ending, InvocationLimits};
use testkit::conformance::sandbox::log_access;
use testkit::random_modules;

use crate::support::PATIENT;

#[test]
fn random_modules_stay_within_their_limits() {
    let limits = InvocationLimits {
        work: 200_000,
        portion: 10_000,
        ..PATIENT
    };
    let sandbox = WasmSandbox::new(limits);
    let mut endings: BTreeMap<&str, usize> = BTreeMap::new();
    for seed in 0..200 {
        let module = sandbox.prepare(&random_modules::module(seed)).unwrap();
        let access = log_access(seed % 2 == 0);
        let first = sandbox.run(&module, &Call::start(&limits), &access, &mut NoSurroundings);
        let second = sandbox.run(&module, &Call::start(&limits), &access, &mut NoSurroundings);
        assert_eq!(first, second, "{seed}");
        assert!(first.work <= limits.work, "{seed}");
        assert!(first.lines.len() <= limits.lines, "{seed}");
        *endings
            .entry(match first.ending {
                Ending::Completed => "completed",
                Ending::OutOfWork => "out of work",
                _ => "fault",
            })
            .or_default() += 1;
    }
    // All of them happen, or this would prove little.
    assert!(endings.len() == 3, "{endings:?}");
}
