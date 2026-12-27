//! Running modules in text form.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use adapter_sandbox::WasmSandbox;
use application::extensions::{Call, Invocation, NoSurroundings, Sandbox};
use domain::extension::{Ending, InvocationLimits};
use testkit::conformance::sandbox::log_access;
use testkit::packages::modules;

/// The limits of servers, but for the time, so that a slow machine changes no result.
pub const PATIENT: InvocationLimits = InvocationLimits {
    time: Duration::from_mins(5),
    clock: Duration::from_mins(5),
    ..InvocationLimits::STANDARD
};

/// A module of `fields`, whose function `$start` the host calls, and which may write as `$write`.
pub fn module(fields: &str) -> Vec<u8> {
    modules::text(&format!(
        "(module (import \"whispercms:log\" \"write\" \
         (func $write (param i32 i32 i32) (result i32))) \
         {fields} (export \"whispercms_start\" (func $start)))"
    ))
}

/// What running `module` with `limits` gives, when it may write.
pub fn run_within(limits: InvocationLimits, module: &[u8]) -> Invocation {
    let sandbox = WasmSandbox::new(limits);
    let module = sandbox.prepare(module).unwrap();
    sandbox.run(
        &module,
        &Call::start(&limits),
        &log_access(true),
        &mut NoSurroundings,
    )
}

/// What running the module of `fields` gives.
pub fn run(fields: &str) -> Invocation {
    run_within(PATIENT, &module(fields))
}

/// The lines of `invocation`.
pub fn texts(invocation: &Invocation) -> Vec<&str> {
    let lines = invocation.lines.iter();
    lines.map(|line| line.text.as_str()).collect()
}

/// Whether `ending` is a fault whose reason has `text`.
pub fn is_fault(ending: &Ending, text: &str) -> bool {
    matches!(ending, Ending::Fault { reason } if reason.contains(text))
}
