//! Nothing that an extension does reaches beyond its invocation
//! (specs/021-extension-sandbox-host FR-001 to FR-004, SC-001).

use std::thread;

use adapter_sandbox::{PreparedModule, WasmSandbox};
use application::extensions::{Call, LineLevel, NoSurroundings, Sandbox};
use domain::extension::{Access, Ending, InvocationLimits};
use testkit::attackers::{Expected, attackers};
use testkit::conformance::sandbox::log_access;
use testkit::fakes::FakeSurroundings;
use testkit::packages::modules;

use crate::support::{PATIENT, is_fault, module, run, texts};

/// Checks that its memory, a global value, and a table are as at the beginning, writes what it
/// found, and changes all of them.
const CLEAN: &str = r#"
    (memory (export "memory") 1 4) (global $seen (mut i32) (i32.const 0)) (table $t 1 4 funcref)
    (data (i32.const 0) "cleandirty") (data $more "x")
    (func $start (local $dirt i32)
        (local.set $dirt (i32.or
            (i32.or (i32.load (i32.const 1000)) (global.get $seen))
            (i32.or (i32.ne (memory.size) (i32.const 1)) (i32.ne (table.size $t) (i32.const 1)))))
        (memory.init $more (i32.const 2000) (i32.const 0) (i32.const 1))
        (drop (call $write (i32.const 1)
            (i32.mul (i32.ne (local.get $dirt) (i32.const 0)) (i32.const 5)) (i32.const 5)))
        (i32.store (i32.const 1000) (i32.const 7)) (global.set $seen (i32.const 1))
        (memory.fill (i32.const 0) (i32.const 68) (i32.const 10)) (data.drop $more)
        (drop (memory.grow (i32.const 1))) (drop (table.grow $t (ref.func $start) (i32.const 1))))
    (elem declare func $start)"#;

#[test]
fn every_attacker_ends_as_it_must_and_harms_nobody() {
    let sandbox = WasmSandbox::new(PATIENT);
    let neighbour = sandbox.prepare(&module(CLEAN)).unwrap();
    let run = |module: &PreparedModule| {
        sandbox.run(
            module,
            &Call::start(&PATIENT),
            &log_access(true),
            &mut NoSurroundings,
        )
    };
    let before = run(&neighbour);
    assert_eq!(texts(&before), ["clean"]);
    for attacker in attackers() {
        let hostile = sandbox.prepare(&attacker.module()).unwrap();
        let first = run(&hostile);
        let held = match attacker.expected {
            Expected::Fault(text) => is_fault(&first.ending, text),
            Expected::Stopped => first.ending == Ending::OutOfWork,
            Expected::Completed => first.ending == Ending::Completed,
        };
        assert!(held, "{}: {:?}", attacker.name, first.ending);
        assert!(first.lines.len() <= InvocationLimits::STANDARD.lines);
        assert!(first.work <= InvocationLimits::STANDARD.work);
        assert_eq!(run(&hostile), first, "{} again", attacker.name);
        assert_eq!(run(&neighbour), before, "beside: {}", attacker.name);
    }
}

#[test]
fn each_invocation_begins_anew() {
    let sandbox = WasmSandbox::new(PATIENT);
    let module = sandbox.prepare(&module(CLEAN)).unwrap();
    let results = [0; 3].map(|_| {
        sandbox.run(
            &module,
            &Call::start(&PATIENT),
            &log_access(true),
            &mut NoSurroundings,
        )
    });
    for result in &results {
        assert_eq!(result.ending, Ending::Completed);
        assert_eq!(texts(result), ["clean"]);
        assert_eq!(result, &results[0]);
    }
}

#[test]
fn many_invocations_at_once_do_not_meet() {
    let sandbox = WasmSandbox::new(PATIENT);
    let clean = sandbox.prepare(&module(CLEAN)).unwrap();
    let hostile: Vec<_> = attackers()
        .iter()
        .filter(|attacker| matches!(attacker.expected, Expected::Fault(_)))
        .map(|attacker| sandbox.prepare(&attacker.module()).unwrap())
        .collect();
    let access = log_access(true);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for module in &hostile {
                    let fault =
                        sandbox.run(module, &Call::start(&PATIENT), &access, &mut NoSurroundings);
                    assert!(fault.ending.is_failure());
                }
            });
            scope.spawn(|| {
                for _ in &hostile {
                    let result =
                        sandbox.run(&clean, &Call::start(&PATIENT), &access, &mut NoSurroundings);
                    assert_eq!(texts(&result), ["clean"]);
                }
            });
        }
    });
}

#[test]
fn a_line_is_given_back_as_it_was_written_with_its_level() {
    let result = run(
        r#"(memory (export "memory") 1) (data (i32.const 8) "\1b[2J\n\e2\82\ac")
        (func $start
            (call $line (i32.const 0)) (call $line (i32.const 1))
            (call $line (i32.const 2)) (call $line (i32.const 3)))
        (func $line (param i32)
            (if (call $write (local.get 0) (i32.const 8) (i32.const 8)) (then unreachable)))"#,
    );
    assert_eq!(result.ending, Ending::Completed);
    assert_eq!(texts(&result), ["\u{1b}[2J\n€"; 4]);
    let levels: Vec<_> = result.lines.iter().map(|line| line.level).collect();
    assert_eq!(
        levels,
        [
            LineLevel::Debug,
            LineLevel::Info,
            LineLevel::Warning,
            LineLevel::Error
        ]
    );
}

#[test]
fn what_is_denied_says_so_and_the_extension_goes_on() {
    let fields = r#"(memory (export "memory") 1)
        (func $start
            (if (i32.ne (call $write (i32.const 1) (i32.const 0) (i32.const 1)) (i32.const 1))
                (then unreachable))
            ;; Not even what would be a fault has an effect.
            (if (i32.ne (call $write (i32.const 9) (i32.const -1) (i32.const -1)) (i32.const 1))
                (then unreachable)))"#;
    let sandbox = WasmSandbox::default();
    let module = sandbox.prepare(&module(fields)).unwrap();
    let result = sandbox.run(
        &module,
        &Call::start(&InvocationLimits::STANDARD),
        &log_access(false),
        &mut NoSurroundings,
    );
    assert_eq!(result.ending, Ending::Completed);
    assert_eq!(result.lines, []);
    assert_eq!(result.denied.into_values().collect::<Vec<_>>(), [2]);
}

#[test]
fn what_was_not_requested_is_not_there() {
    let sandbox = WasmSandbox::default();
    let module = sandbox.prepare(&module("(func $start)")).unwrap();
    let result = sandbox.run(
        &module,
        &Call::start(&InvocationLimits::STANDARD),
        &Access::default(),
        &mut NoSurroundings,
    );
    assert!(
        is_fault(&result.ending, "whispercms:log"),
        "{:?}",
        result.ending
    );
    for (from, name) in [
        ("whispercms:plugin-events", "emit"),
        ("whispercms:endpoint", "message"),
    ] {
        let asks = modules::text(&format!(
            r#"(module
                (import "{from}" "{name}" (func (param i32 i32) (result i32)))
                (func (export "whispercms_start")))"#
        ));
        let result = sandbox.run(
            &sandbox.prepare(&asks).unwrap(),
            &Call::start(&InvocationLimits::STANDARD),
            &Access::default(),
            &mut FakeSurroundings::default(),
        );
        assert!(is_fault(&result.ending, from), "{:?}", result.ending);
    }
}

#[test]
fn a_module_that_does_not_fit_the_interface_is_a_fault() {
    for (fields, text) in [
        (
            "(func $start (drop (call $write (i32.const 1) (i32.const 0) (i32.const 0))))",
            "no memory",
        ),
        (
            "(func $f) (func $start (drop (call $write (i32.const 1) (i32.const 0) (i32.const 0))))
             (export \"memory\" (func $f))",
            "no memory",
        ),
        ("(func $start (param i32))", "parameters"),
    ] {
        let result = run(fields);
        assert!(is_fault(&result.ending, text), "{:?}", result.ending);
    }
}

#[test]
fn a_function_that_the_check_would_refuse_is_a_fault() {
    for body in [
        "return_call $start",
        "(drop (v128.const i64x2 0 0))",
        "(drop (i64.add128 (i64.const 0) (i64.const 0) (i64.const 0) (i64.const 0))) drop",
    ] {
        let result = run(&format!("(func $start {body})"));
        assert!(result.ending.is_failure(), "{body}: {:?}", result.ending);
        assert!(is_fault(&result.ending, ""), "{body}: {:?}", result.ending);
    }
}

#[test]
fn fixed_modules_give_the_same_results_and_work_on_every_platform() {
    // Writes the bits of a number that is none, which processors make differently.
    let nan = r#"(memory (export "memory") 1)
        (func $start (local $bits i32) (local $at i32)
            (local.set $bits (i32.reinterpret_f32 (f32.div (f32.const 0) (f32.const -0))))
            (loop $next
                (i32.store8 (local.get $at) (i32.add (i32.const 65)
                    (i32.and (i32.shr_u (local.get $bits) (i32.const 28)) (i32.const 15))))
                (local.set $bits (i32.shl (local.get $bits) (i32.const 4)))
                (local.set $at (i32.add (local.get $at) (i32.const 1)))
                (br_if $next (i32.lt_u (local.get $at) (i32.const 8))))
            (drop (call $write (i32.const 1) (i32.const 0) (i32.const 8))))"#;
    let sum = r#"(memory (export "memory") 1)
        (func $start (local $i i32) (local $sum f64)
            (loop $next
                (local.set $sum (f64.add (local.get $sum)
                    (f64.sqrt (f64.convert_i32_u (local.get $i)))))
                (local.set $i (i32.add (local.get $i) (i32.const 1)))
                (br_if $next (i32.lt_u (local.get $i) (i32.const 100000))))
            (i64.store (i32.const 0) (i64.and (i64.const 0x0f0f0f0f0f0f0f0f)
                (i64.reinterpret_f64 (local.get $sum))))
            (drop (call $write (i32.const 1) (i32.const 0) (i32.const 8))))"#;
    for (fields, text, work) in [
        (nan, "HPMAAAAA", 2_336),
        (sum, "\u{c}\u{c}\0\u{b}\u{5}\n\u{4}\u{1}", 1_502_161),
    ] {
        let result = run(fields);
        assert_eq!(result.ending, Ending::Completed);
        assert_eq!((texts(&result), result.work), (vec![text], work));
    }
}
