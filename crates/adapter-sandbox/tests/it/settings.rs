//! What reading settings costs, and which modules get the function that does
//! (specs/029-extension-configuration contracts/host-interface.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;

use adapter_sandbox::WasmSandbox;
use application::extensions::{Call, Invocation, NoSurroundings, Sandbox};
use domain::extension::{Access, Capability, Ending, EntryPoint, InvocationLimits, Need};
use testkit::conformance::configured::settings_access;
use testkit::conformance::sandbox::log_access;
use testkit::packages::settings::reading;

/// What reading `note` and writing it to the log gives with `access`.
fn read(access: &Access) -> Invocation {
    let sandbox = WasmSandbox::default();
    let module = sandbox
        .prepare(&reading(&["note"], &[EntryPoint::Start]))
        .unwrap();
    let start = Call::start(&InvocationLimits::STANDARD);
    sandbox.run(&module, &start, access, &mut NoSurroundings)
}

#[test]
fn each_32_bytes_of_a_value_are_a_unit_of_work() {
    // Both lines are longer than a line may be, so writing them is the same work.
    let [short, long] = [1_500, 1_500 + 320].map(|length| {
        let result = read(&settings_access(&"a".repeat(length), true));
        assert_eq!(result.ending, Ending::Completed);
        result.work
    });
    assert_eq!(long - short, 10);
}

#[test]
fn what_is_read_is_told_or_why_not() {
    let line = |access: &Access| read(access).lines.remove(0).text;
    assert_eq!(line(&settings_access("hello", true)), "note=\"hello\"");
    assert_eq!(line(&settings_access("hello", false)), "note=-2");
    // It may read settings, and declares none.
    let wants = [Capability::Log, Capability::ReadSettings];
    let requests = BTreeMap::from(wants.map(|one| (one, Need::Required)));
    let none = Access::decide(&requests, &wants.into()).unwrap();
    assert_eq!(line(&none), "note=-4");
}

/// An extension that did not request the capability cannot import the function, as with any other.
#[test]
fn without_a_request_there_is_no_function() {
    let ending = read(&log_access(true)).ending;
    assert!(matches!(ending, Ending::Fault { .. }), "{ending:?}");
}
