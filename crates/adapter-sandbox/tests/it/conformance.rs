//! The adapter keeps the contract of its ports.

use adapter_sandbox::{MemoryStates, WasmSandbox};
use application::extensions::Sandbox;
use testkit::conformance;

#[test]
fn the_sandbox_conforms() {
    assert_eq!(conformance::sandbox::check(&WasmSandbox::default()), Ok(()));
}

#[test]
fn a_module_that_the_check_would_refuse_is_not_prepared() {
    use testkit::packages::modules::{component, text};
    let sandbox = WasmSandbox::default();
    for (what, module) in [
        ("a component", component()),
        ("a start section", text("(module (func) (start 0))")),
        ("two memories", text("(module (memory 1) (memory 1))")),
        ("a large memory", text("(module (memory i64 1))")),
        ("text", b"(module)".to_vec()),
    ] {
        let error = sandbox.prepare(&module).map(drop).map_err(|e| e.reason);
        assert!(
            matches!(&error, Err(reason) if !reason.is_empty() && !reason.contains('\n')),
            "{what}: {error:?}"
        );
    }
}

#[test]
fn what_is_prepared_can_be_shown() {
    let sandbox = WasmSandbox::default();
    let module = sandbox.prepare(&testkit::packages::modules::small());
    let shown = format!("{module:?} {:?}", MemoryStates::default());
    assert!(shown.starts_with("Ok(PreparedModule { .. }) MemoryStates"));
}
