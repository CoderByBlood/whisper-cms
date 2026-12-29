//! Handlers that wait for a service: without a place, and while their time stands still
//! (specs/028-outbound-network research R8).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

use adapter_sandbox::WasmSandbox;
use application::extensions::outbound::HandlerPlace;
use application::extensions::{Call, Invocation, NoSurroundings, Sandbox, Surroundings};
use domain::extension::{Access, Capability, Ending, InvocationLimits, Need};
use domain::service::CallRefusal;
use testkit::conformance::sandbox::Samples;
use testkit::packages::modules;

use crate::support::PATIENT;

/// Surroundings in which a wait does `during`, and must get the place back within `time`. In no time it is
/// lost.
struct Waiting<F> {
    during: F,
    time: Duration,
}

impl<F: FnMut()> Surroundings for Waiting<F> {
    fn wait_for_service(&mut self, _: &[u8], _: &[u8]) -> Result<(), CallRefusal> {
        Ok(())
    }

    fn waited(&mut self, place: &mut impl HandlerPlace) -> bool {
        let until = Instant::now() + self.time;
        place.without(until, &mut self.during).is_some() && !self.time.is_zero()
    }
}

/// The module of an endpoint that does `body`, in which `(call $pause)` waits.
fn endpoint(body: &str) -> Vec<u8> {
    modules::text(&format!(
        r#"(module
            (import "whispercms:services-wait" "wait"
                (func $wait (param i32 i32 i32 i32) (result i32)))
            (memory (export "memory") 1)
            (func $pause (drop (call $wait
                (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 0))))
            (func (export "whispercms_endpoint") (param i32 i32) {body}))"#
    ))
}

/// What the endpoint that does `body` gives within `limits`, when each wait does `during`.
fn run(
    sandbox: &WasmSandbox,
    limits: InvocationLimits,
    body: &str,
    (time, during): (Duration, impl FnMut()),
) -> Invocation {
    let module = sandbox.prepare(&endpoint(body)).unwrap();
    let all = [Capability::CallServices, Capability::WaitForServices];
    let requests = all.map(|one| (one, Need::Required)).into();
    let access = Access::decide(&requests, &all.into()).unwrap();
    let asked = testkit::conformance::answering::asked();
    let call = Call::endpoint(asked.endpoint.unwrap(), &limits);
    sandbox.run(&module, &call, &access, &mut Waiting { during, time })
}

const LONG: Duration = Duration::from_mins(1);

/// Surroundings in which asking for a service takes until `free`, with the place still taken.
struct Holding<'a> {
    held: &'a Barrier,
    free: &'a Barrier,
}

impl Surroundings for Holding<'_> {
    fn wait_for_service(&mut self, _: &[u8], _: &[u8]) -> Result<(), CallRefusal> {
        self.held.wait();
        self.free.wait();
        Ok(())
    }
}

/// Nothing around it but this much time by the clock.
struct Until(Duration);

impl Surroundings for Until {
    fn clock(&self) -> Duration {
        self.0
    }
}

/// specs/025-theme-runtime FR-021: who got its place late, and then had too little time, did nothing wrong.
#[test]
fn a_late_place_is_not_the_fault_of_who_waited_for_it() {
    let time = Duration::from_secs(1);
    let limits = InvocationLimits {
        at_once: 1,
        work: u64::MAX,
        portion: 1_000_000,
        time,
        ..PATIENT
    };
    let sandbox = WasmSandbox::new(limits);
    let holder = sandbox.prepare(&endpoint("(call $pause)")).unwrap();
    let endless = sandbox.prepare(&Samples::default().endless).unwrap();
    let all = [Capability::CallServices, Capability::WaitForServices];
    let requests = all.map(|one| (one, Need::Required)).into();
    let access = Access::decide(&requests, &all.into()).unwrap();
    let asked = testkit::conformance::answering::asked();
    let slow = Call::endpoint(asked.endpoint.unwrap(), &limits);
    let start = Call::start(&limits);
    let (held, free) = (Barrier::new(2), Barrier::new(2));
    let ending = thread::scope(|scope| {
        let (held, free) = (&held, &free);
        let (sandbox, access) = (&sandbox, &access);
        scope.spawn(move || sandbox.run(&holder, &slow, access, &mut Holding { held, free }));
        held.wait();
        let late = scope.spawn(|| sandbox.run(&endless, &start, access, &mut Until(time)));
        thread::sleep(time * 4 / 5);
        free.wait();
        late.join().unwrap().ending
    });
    assert_eq!(ending, Ending::Overdue);
    // It is its own fault when it used up its time, however long that took.
    let alone = sandbox.run(&endless, &start, &access, &mut NoSurroundings);
    assert_eq!(alone.ending, Ending::OutOfTime);
}

/// FR-016.
#[test]
fn others_run_while_one_waits() {
    let limits = InvocationLimits {
        at_once: 1,
        time: LONG,
        ..PATIENT
    };
    let sandbox = WasmSandbox::new(limits);
    let silent = sandbox.prepare(&Samples::default().silent).unwrap();
    let mut others = Vec::new();
    let other = || {
        let call = Call::start(&limits);
        let ran = sandbox.run(&silent, &call, &Access::default(), &mut NoSurroundings);
        others.push(ran.ending);
    };
    let result = run(
        &sandbox,
        limits,
        "(call $pause) (call $pause)",
        (LONG, other),
    );
    assert_eq!(result.ending, Ending::Completed);
    assert_eq!(others, [Ending::Completed, Ending::Completed]);
}

#[test]
fn a_wait_is_neither_time_nor_work() {
    let limits = InvocationLimits {
        time: Duration::from_secs(1),
        ..InvocationLimits::STANDARD
    };
    let sandbox = WasmSandbox::new(limits);
    let waits = "(call $pause) (call $pause) (call $pause)";
    let quick = run(&sandbox, limits, waits, (LONG, || {}));
    let slow = || thread::sleep(Duration::from_millis(600));
    let slow = run(&sandbox, limits, waits, (LONG, slow));
    assert_eq!(quick.ending, Ending::Completed);
    assert_eq!(slow, quick);
    // Each has the cost of a call.
    assert!(quick.work >= 300, "{}", quick.work);
}

#[test]
fn a_handler_has_only_the_rest_of_its_time_and_work_after_it_waited() {
    let limits = InvocationLimits {
        time: Duration::from_millis(200),
        work: u64::MAX / 2,
        ..InvocationLimits::STANDARD
    };
    let sandbox = WasmSandbox::new(limits);
    let endless = "(call $pause) (loop (br 0))";
    let began = Instant::now();
    let result = run(&sandbox, limits, endless, (LONG, || {}));
    assert_eq!(result.ending, Ending::OutOfTime);
    assert!(began.elapsed() < Duration::from_secs(30));

    let limits = InvocationLimits {
        work: 100_000,
        ..PATIENT
    };
    let result = run(&WasmSandbox::new(limits), limits, endless, (LONG, || {}));
    assert_eq!(result.ending, Ending::OutOfWork);
}

/// Spec Changes 3.
#[test]
fn a_handler_whose_place_is_not_free_in_time_ends_as_busy() {
    let limits = InvocationLimits {
        at_once: 1,
        time: Duration::from_secs(2),
        clock: LONG,
        work: u64::MAX / 2,
        ..InvocationLimits::STANDARD
    };
    let sandbox = WasmSandbox::new(limits);
    let endless = sandbox.prepare(&Samples::default().endless).unwrap();
    thread::scope(|scope| {
        let mut other = None;
        let occupy = || {
            let running = scope.spawn(|| {
                let call = Call::start(&limits);
                sandbox.run(&endless, &call, &Access::default(), &mut NoSurroundings)
            });
            // It has the place by then.
            thread::sleep(Duration::from_millis(300));
            other = Some(running);
        };
        let time = Duration::from_millis(400);
        let result = run(&sandbox, limits, "(call $pause)", (time, occupy));
        assert_eq!(result.ending, Ending::Busy);
        assert_eq!(other.unwrap().join().unwrap().ending, Ending::OutOfTime);
    });
    let after = run(&sandbox, limits, "", (LONG, || {}));
    assert_eq!(after.ending, Ending::Completed, "every place is free again");
}

/// Whatever comes after a wait ends the handler as it would without one.
#[test]
fn a_handler_ends_after_a_wait_as_any_other() {
    let ending = |limits, time, body: &str| {
        let during: fn() = || {};
        run(&WasmSandbox::new(limits), limits, body, (time, during)).ending
    };
    let little = InvocationLimits {
        work: 60_000,
        ..PATIENT
    };
    let short = InvocationLimits {
        time: Duration::from_millis(50),
        work: u64::MAX / 2,
        ..PATIENT
    };
    let endless = "(call $pause) (loop $on (br $on))";
    assert_eq!(ending(PATIENT, LONG, "(call $pause)"), Ending::Completed);
    assert_eq!(
        ending(PATIENT, Duration::ZERO, "(call $pause)"),
        Ending::Busy
    );
    assert_eq!(ending(little, LONG, endless), Ending::OutOfWork);
    assert_eq!(ending(short, LONG, endless), Ending::OutOfTime);
    let far = "(drop (call $wait (i32.const -1) (i32.const 9) (i32.const 0) (i32.const 0)))";
    for wrong in [far, "(call $pause) unreachable"] {
        let ending = ending(PATIENT, LONG, wrong);
        assert!(
            matches!(ending, Ending::Fault { .. }),
            "{wrong}: {ending:?}"
        );
    }
}

/// A plugin that can only wait gets that function, and no other.
#[test]
fn a_plugin_can_wait_without_handing_over() {
    let sandbox = WasmSandbox::new(PATIENT);
    let module = sandbox.prepare(&endpoint("(call $pause)")).unwrap();
    let asked = testkit::conformance::answering::asked();
    let call = Call::endpoint(asked.endpoint.unwrap(), &PATIENT);
    let during: fn() = || {};
    let mut here = Waiting { during, time: LONG };
    let mut ending = |one| {
        let access = Access::decide(&[(one, Need::Required)].into(), &[one].into()).unwrap();
        sandbox.run(&module, &call, &access, &mut here).ending
    };
    assert_eq!(ending(Capability::WaitForServices), Ending::Completed);
    // One that can only hand over has no function to wait with.
    assert_ne!(ending(Capability::CallServices), Ending::Completed);
}

/// Surroundings that take 400 ms by the clock before a wait, and work for 250 ms during it.
struct Working;

impl Surroundings for Working {
    fn wait_for_service(&mut self, _: &[u8], _: &[u8]) -> Result<(), CallRefusal> {
        thread::sleep(Duration::from_millis(400));
        Ok(())
    }

    fn waited(&mut self, place: &mut impl HandlerPlace) -> bool {
        let until = Instant::now() + LONG;
        let work = || {
            let began = Instant::now();
            while began.elapsed() < Duration::from_millis(250) {}
        };
        place.without(until, work).is_some()
    }
}

/// What the host works while a handler waits is no work of the handler.
#[test]
fn work_during_a_wait_is_not_that_of_the_handler() {
    let limits = InvocationLimits {
        time: Duration::from_millis(300),
        clock: LONG,
        ..PATIENT
    };
    let sandbox = WasmSandbox::new(limits);
    let module = sandbox.prepare(&endpoint("(call $pause)")).unwrap();
    let all = [Capability::CallServices, Capability::WaitForServices];
    let requests = all.map(|one| (one, Need::Required)).into();
    let access = Access::decide(&requests, &all.into()).unwrap();
    let asked = testkit::conformance::answering::asked();
    let call = Call::endpoint(asked.endpoint.unwrap(), &limits);
    let result = sandbox.run(&module, &call, &access, &mut Working);
    assert_eq!(result.ending, Ending::Completed);
}
