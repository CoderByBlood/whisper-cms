//! Every limit of an invocation, at it and one beyond
//! (specs/021-extension-sandbox-host/data-model.md `InvocationLimits`).

use std::sync::{Barrier, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use adapter_sandbox::{PreparedModule, WasmSandbox};
use application::extensions::{
    Call, Invocation, LookupRefusal, NoSurroundings, Sandbox, Surroundings,
};
use domain::extension::{
    Access, Capability, Ending, Event, EventName, HostCall, InvocationLimits, Need,
};
use domain::proposal::ProposalRefusal;
use testkit::attackers::attackers;
use testkit::conformance::sandbox::{Samples, log_access};
use testkit::conformance::surroundings::{content_access, route};
use testkit::fakes::FakeSurroundings;
use testkit::packages::modules::{self, answering, proposing};

use crate::support::{PATIENT, is_fault, module, run, run_within, texts};

const ENDLESS: &str = "(func $start (loop (br 0)))";

/// Loops, writes, copies, and grows, so that portions end everywhere.
const BUSY: &str = r#"(memory (export "memory") 1) (data (i32.const 0) "a line for the log")
    (func $start (local $i i32)
        (loop $next
            (drop (call $write (i32.const 1) (i32.const 0) (i32.const 18)))
            (memory.copy (i32.const 1000) (i32.const 0) (i32.const 30000))
            (drop (memory.grow (i32.and (local.get $i) (i32.const 1))))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br_if $next (i32.lt_u (local.get $i) (i32.const 60)))))"#;

#[test]
fn work_at_the_limit_is_done_and_one_unit_less_is_not_enough() {
    for fields in [
        BUSY,
        "(func $start (local i32) (loop (br_if 0 (i32.lt_u (local.tee 0 (i32.add (local.get 0)
            (i32.const 1))) (i32.const 1000)))))",
        "(memory (export \"memory\") 1)
         (func $start (drop (call $write (i32.const 1) (i32.const 0) (i32.const 999))))",
    ] {
        let needed = run(fields).work;
        let with = |work| run_within(InvocationLimits { work, ..PATIENT }, &module(fields));
        assert!(needed > 100);
        assert_eq!(with(needed).ending, Ending::Completed);
        assert_eq!(with(needed).work, needed);
        assert_eq!(with(needed - 1).ending, Ending::OutOfWork);
        assert!(with(needed - 1).work < needed);
    }
}

#[test]
fn portions_change_nothing_about_the_work() {
    for fields in [BUSY, ENDLESS] {
        let with = |portion| {
            let limits = InvocationLimits {
                portion,
                work: 200_000,
                ..PATIENT
            };
            run_within(limits, &module(fields))
        };
        let whole = with(200_000);
        assert!(whole.work > 60 * 100);
        for portion in [1, 2, 7, 99, 100, 101, 4_096, 199_999] {
            assert_eq!(with(portion), whole, "{portion}");
        }
    }
}

#[test]
fn the_first_call_does_the_same_work_as_later_ones() {
    let sandbox = WasmSandbox::new(PATIENT);
    let module = sandbox.prepare(&module(BUSY)).unwrap();
    let once = || {
        sandbox.run(
            &module,
            &Call::start(&PATIENT),
            &log_access(true),
            &mut NoSurroundings,
        )
    };
    let first = once();
    assert_eq!([once(), once()], [first.clone(), first]);
}

#[test]
fn making_an_instance_is_work_too() {
    let large = module("(memory (export \"memory\") 200) (func $start)");
    let needed = run_within(PATIENT, &large).work;
    let copied = 200 * 65_536 / 32;
    assert!(needed >= copied, "{needed}");
    let limits = InvocationLimits {
        work: needed - 1,
        ..PATIENT
    };
    assert_eq!(run_within(limits, &large).ending, Ending::OutOfWork);
}

#[test]
fn an_invocation_ends_when_its_time_is_over() {
    let limits = InvocationLimits {
        time: Duration::ZERO,
        ..PATIENT
    };
    let result = run_within(limits, &module(ENDLESS));
    assert_eq!(result.ending, Ending::OutOfTime);
    assert!(result.work <= limits.portion);
    // What needs no second portion is done.
    let short = run_within(limits, &module("(func $start)"));
    assert_eq!(short.ending, Ending::Completed);
}

/// A handler of a request, or of an event of a plugin, may do only a part of the work, which can be less
/// than a portion of the whole. Its time counts all the same.
#[test]
fn a_call_that_may_do_little_ends_when_its_time_is_over_too() {
    let sandbox = WasmSandbox::new(PATIENT);
    let endless = sandbox.prepare(&module(ENDLESS)).unwrap();
    for part in [2, 20, 1_000] {
        let work = PATIENT.portion / part;
        let run = |time| {
            let limits = InvocationLimits {
                work,
                time,
                ..PATIENT
            };
            let call = Call::start(&limits);
            sandbox.run(&endless, &call, &log_access(true), &mut NoSurroundings)
        };
        let late = run(Duration::ZERO);
        assert_eq!(late.ending, Ending::OutOfTime, "{part}");
        assert!(late.work < work, "{part}");
        assert_eq!(run(PATIENT.time).ending, Ending::OutOfWork, "{part}");
    }
}

#[test]
fn a_memory_has_at_most_its_limit() {
    let of = |pages: usize| module(&format!("(memory {pages}) (func $start)"));
    let limits = InvocationLimits {
        memory: 10 << 16,
        ..PATIENT
    };
    assert_eq!(run_within(limits, &of(10)).ending, Ending::Completed);
    assert!(is_fault(&run_within(limits, &of(11)).ending, "memory"));
    let growing = |pages: usize, answer: i32| {
        module(&format!(
            "(memory 4) (func $start (if (i32.ne (memory.grow (i32.const {pages}))
                (i32.const {answer})) (then unreachable)))"
        ))
    };
    assert_eq!(run_within(limits, &growing(6, 4)).ending, Ending::Completed);
    assert_eq!(
        run_within(limits, &growing(7, -1)).ending,
        Ending::Completed
    );
}

#[test]
fn tables_have_at_most_their_limit_together() {
    let limits = InvocationLimits {
        table_entries: 100,
        tables: 2,
        ..PATIENT
    };
    let of = |fields: &str| run_within(limits, &module(&format!("{fields} (func $start)")));
    let two = of("(table 60 funcref) (table 40 externref)");
    assert_eq!(two.ending, Ending::Completed);
    let over = of("(table 60 funcref) (table 41 externref)");
    assert!(is_fault(&over.ending, "table"), "{:?}", over.ending);
    let three = of("(table 0 funcref) (table 0 funcref) (table 0 funcref)");
    assert!(is_fault(&three.ending, "table"), "{:?}", three.ending);
    // What a table refuses by itself is not taken from the others.
    let growing = "(table $a 0 1 funcref) (table $b 0 funcref)
        (func $start
            (if (i32.ne (table.grow $a (ref.null func) (i32.const 90)) (i32.const -1))
                (then unreachable))
            (if (i32.ne (table.grow $b (ref.null func) (i32.const 100)) (i32.const 0))
                (then unreachable))
            (if (i32.ne (table.grow $b (ref.null func) (i32.const 1)) (i32.const -1))
                (then unreachable)))";
    let result = run_within(limits, &module(growing));
    assert_eq!(result.ending, Ending::Completed);
}

#[test]
fn calls_are_nested_as_deep_as_the_limit() {
    let deep = |calls: usize| {
        module(&format!(
            "(func $start (call $down (i32.const {calls})))
             (func $down (param i32) (if (local.get 0)
                (then (call $down (i32.sub (local.get 0) (i32.const 1))))))"
        ))
    };
    let limits = InvocationLimits {
        depth: 100,
        ..PATIENT
    };
    assert_eq!(run_within(limits, &deep(90)).ending, Ending::Completed);
    let over = run_within(limits, &deep(100));
    assert!(is_fault(&over.ending, "stack"), "{:?}", over.ending);
    // The stack of values has a limit of its own.
    let limits = InvocationLimits {
        stack: 4_096,
        ..PATIENT
    };
    assert_eq!(run_within(limits, &deep(10)).ending, Ending::Completed);
    let over = run_within(limits, &deep(900));
    assert!(is_fault(&over.ending, "stack"), "{:?}", over.ending);
}

/// Writes `count` lines of `length` bytes at `address`, and fails if any but those over the limit
/// is left out.
fn writing(data: &str, (address, length): (usize, usize), count: usize) -> Invocation {
    run(&format!(
        "(memory (export \"memory\") 1) (data (i32.const 0) \"{data}\")
         (func $start (local $i i32) (loop $next
            (if (i32.ne (call $write (i32.const 1) (i32.const {address}) (i32.const {length}))
                    (select (i32.const 2) (i32.const 0) (i32.ge_u (local.get $i) (i32.const 20))))
                (then unreachable))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br_if $next (i32.lt_u (local.get $i) (i32.const {count})))))"
    ))
}

#[test]
fn twenty_lines_are_kept_and_the_others_counted() {
    let result = writing("x", (0, 1), 20);
    assert_eq!((result.lines.len(), result.lines_left_out), (20, 0));
    let result = writing("x", (0, 1), 23);
    assert_eq!(result.ending, Ending::Completed);
    assert_eq!((result.lines.len(), result.lines_left_out), (20, 3));
}

#[test]
fn a_long_line_is_cut_at_a_character() {
    let data = format!("{}€€", "x".repeat(998));
    let line = |length| {
        let result = writing(&data, (0, length), 1);
        assert_eq!(result.ending, Ending::Completed, "{length}");
        texts(&result)[0].to_owned()
    };
    assert_eq!(line(998), "x".repeat(998));
    assert_eq!(line(1_001), "x".repeat(998), "the limit cuts the character");
    assert_eq!(line(1_004), "x".repeat(998));
    assert_eq!(line(0), "");
    // Cut by the extension itself, it is no text.
    for length in [999, 1_000] {
        let result = writing(&data, (0, length), 1);
        assert!(is_fault(&result.ending, "UTF-8"), "{length}");
    }
    // Up to the very end of the memory.
    let last = writing("", (65_535, 1), 1);
    assert_eq!(texts(&last), ["\0"]);
    assert_eq!(writing("", (65_536, 0), 1).ending, Ending::Completed);
    assert!(is_fault(&writing("", (65_537, 0), 1).ending, "outside"));
}

#[test]
fn only_so_many_run_at_once_and_one_more_waits_for_its_time() {
    let samples = Samples::default();
    // One portion takes far longer than anyone waits, so that the place is not free within that.
    let limits = InvocationLimits {
        at_once: 1,
        work: 1_000_000_000,
        portion: 1_000_000_000,
        clock: Duration::from_millis(10),
        ..PATIENT
    };
    let sandbox = WasmSandbox::new(limits);
    let endless = sandbox.prepare(&samples.endless).unwrap();
    let silent = sandbox.prepare(&samples.silent).unwrap();
    let run = |module: &PreparedModule| {
        sandbox.run(
            module,
            &Call::start(&limits),
            &log_access(true),
            &mut NoSurroundings,
        )
    };
    let (sender, results) = mpsc::channel();
    let begin = Barrier::new(4);
    thread::scope(|scope| {
        for _ in 0..4 {
            let sender = sender.clone();
            let (run, endless, begin) = (&run, &endless, &begin);
            scope.spawn(move || {
                begin.wait();
                sender.send(run(endless)).unwrap();
            });
        }
    });
    drop(sender);
    let endings: Vec<_> = results.iter().map(|result| result.ending).collect();
    assert!(endings.contains(&Ending::OutOfWork), "{endings:?}");
    assert!(endings.contains(&Ending::Busy), "{endings:?}");
    // Afterwards every place is free again.
    assert_eq!(run(&silent).ending, Ending::Completed);
}

#[test]
fn without_a_place_nothing_is_run() {
    let limits = InvocationLimits {
        at_once: 0,
        clock: Duration::from_millis(1),
        ..PATIENT
    };
    let result = run_within(limits, &Samples::default().writing);
    assert_eq!(result, Invocation::ended(Ending::Busy));
}

#[test]
fn a_server_stops_every_attacker_within_its_limits() {
    let sandbox = WasmSandbox::default();
    for attacker in attackers() {
        let module = sandbox.prepare(&attacker.module()).unwrap();
        let result = sandbox.run(
            &module,
            &Call::start(&InvocationLimits::STANDARD),
            &log_access(true),
            &mut NoSurroundings,
        );
        assert!(result.work <= InvocationLimits::STANDARD.work);
        assert!(result.lines.len() <= InvocationLimits::STANDARD.lines);
    }
}

/// Takes this long to answer a lookup, or to take a proposal.
#[derive(Clone, Copy)]
enum Slow {
    /// While the processor does something else.
    Asleep(Duration),
    /// Of the processor's time.
    Working(Duration),
}

impl Slow {
    fn take(self) {
        match self {
            Self::Asleep(time) => thread::sleep(time),
            Self::Working(time) => {
                let mut worked = Duration::ZERO;
                // Pauses are far longer than this loop takes, and are not counted.
                while worked < time {
                    let began = Instant::now();
                    while began.elapsed() < Duration::from_micros(20) {}
                    worked += Duration::from_micros(20);
                }
            }
        }
    }
}

/// As the second one says, with this much time left by the clock.
struct Left(Duration, Slow);

impl Surroundings for Left {
    fn clock(&self) -> Duration {
        self.0
    }

    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        self.1.propose(call, proposal)
    }
}

/// specs/021-extension-sandbox-host FR-007: a pause is not the time of who is paused.
#[test]
fn only_the_time_of_a_processor_is_that_of_an_invocation() {
    let limits = InvocationLimits {
        time: Duration::from_millis(100),
        ..PATIENT
    };
    let sandbox = WasmSandbox::new(limits);
    let module = sandbox
        .prepare(&answering(&["{}", "{}"], &["", "{}"]))
        .unwrap();
    let (access, call) = (content_access(true), Call::route(route(), &limits));
    let pause = Duration::from_millis(150);
    let paused = sandbox.run(&module, &call, &access, &mut Slow::Asleep(pause));
    assert_eq!(paused.ending, Ending::Completed);
    assert!(paused.spent.clock >= pause * 2, "{:?}", paused.spent);
    assert!(paused.spent.processor < limits.time, "{:?}", paused.spent);
    let worked = sandbox.run(&module, &call, &access, &mut Slow::Working(pause));
    assert_eq!(worked.ending, Ending::OutOfTime);
    assert!(worked.spent.processor >= limits.time, "{:?}", worked.spent);
}

/// FR-007a: nor is an invocation to blame that the clock stops, whatever is left of its own time.
#[test]
fn an_invocation_that_is_not_done_in_time_by_the_clock_is_overdue() {
    let limits = InvocationLimits {
        clock: Duration::from_millis(50),
        work: u64::MAX,
        ..PATIENT
    };
    assert_eq!(run_within(limits, &module(ENDLESS)).ending, Ending::Overdue);
    let sandbox = WasmSandbox::new(PATIENT);
    let module = sandbox.prepare(&proposing_twice()).unwrap();
    let access = propose_access(&[Capability::ProposeResponses]);
    let mut none = Left(Duration::ZERO, Slow::Asleep(Duration::ZERO));
    let nothing = sandbox.run(&module, &received(&PATIENT), &access, &mut none);
    assert_eq!(
        nothing,
        Invocation::ended(Ending::Overdue),
        "it did not begin"
    );
}

impl Surroundings for Slow {
    fn find(&mut self, _: &[u8]) -> Result<&str, LookupRefusal> {
        self.take();
        Ok("null")
    }

    fn asset(&self, _: &str) -> Option<&str> {
        None
    }

    fn propose(&mut self, _: HostCall, _: &[u8]) -> Result<(), ProposalRefusal> {
        self.take();
        Ok(())
    }
}

/// A handler of `request.received` that proposes the same status twice.
fn proposing_twice() -> Vec<u8> {
    let status = (EventName::RequestReceived, "response", r#"{"status":410}"#);
    proposing(&[status, status], "")
}

/// Its call, within `limits`.
fn received(limits: &InvocationLimits) -> Call {
    let event = Event::request("GET", "/", None, None, &[]);
    Call::event(event, limits.work, limits.time)
}

/// As after a lookup: cleaning what is proposed is not interrupted.
#[test]
fn a_proposal_that_takes_too_long_is_the_last_one() {
    let sandbox = WasmSandbox::new(PATIENT);
    let module = sandbox.prepare(&proposing_twice()).unwrap();
    let access = propose_access(&[Capability::ProposeResponses]);
    let run = |clock: Duration, slow: Slow| {
        let mut around = Left(clock, slow);
        let call = received(&PATIENT);
        sandbox.run(&module, &call, &access, &mut around).ending
    };
    let (little, much) = (Duration::from_millis(200), Duration::from_millis(250));
    assert_eq!(run(little, Slow::Asleep(much)), Ending::Overdue);
    assert_eq!(run(PATIENT.clock, Slow::Asleep(much)), Ending::Completed);
}

/// The time is looked at after each lookup, not only at the end of a portion of the work.
#[test]
fn a_lookup_that_takes_too_long_is_the_last_one() {
    let sandbox = WasmSandbox::new(PATIENT);
    let module = sandbox
        .prepare(&answering(&["{}", "{}"], &["", "{}"]))
        .unwrap();
    let access = content_access(true);
    let run = |time: Duration, slow: Duration| {
        let limits = InvocationLimits { time, ..PATIENT };
        let call = Call::route(route(), &limits);
        sandbox.run(&module, &call, &access, &mut Slow::Working(slow))
    };
    let late = run(Duration::from_millis(200), Duration::from_millis(250));
    assert_eq!((late.ending, late.answer), (Ending::OutOfTime, None));
    let early = run(PATIENT.time, Duration::ZERO);
    assert_eq!(early.ending, Ending::Completed);
    assert_eq!(early.answer.as_deref(), Some(b"{}".as_slice()));
}

/// The access of a plugin that asks for `asked`, and gets all of it.
fn propose_access(asked: &[Capability]) -> Access {
    let requests = asked.iter().map(|one| (*one, Need::Required)).collect();
    Access::decide(&requests, &asked.iter().copied().collect()).unwrap_or_default()
}

#[test]
fn a_function_that_was_not_asked_for_is_missing() {
    let sandbox = WasmSandbox::new(PATIENT);
    let both = [Capability::ProposeResponses, Capability::AddScripts];
    let module = |functions: &[&str]| {
        let proposals: Vec<_> = functions
            .iter()
            .map(|function| (EventName::RequestReceived, *function, "{}"))
            .collect();
        sandbox.prepare(&proposing(&proposals, "")).unwrap()
    };
    for (functions, asked, runs) in [
        (&["response"][..], &both[..1], true),
        (&["response", "script"], &both, true),
        (&["response"], &[], false),
        (&["response", "script"], &both[..1], false),
        (&["response", "script"], &both[1..], false),
    ] {
        let access = propose_access(asked);
        let call = received(&PATIENT);
        let result = sandbox.run(&module(functions), &call, &access, &mut NoSurroundings);
        if runs {
            assert_eq!(result.ending, Ending::Completed, "{functions:?}");
        } else {
            assert!(is_fault(&result.ending, "propose"), "{:?}", result.ending);
        }
    }
}

/// Others took all of the time that the request may take.
#[test]
fn without_any_time_nothing_is_run() {
    struct Late;
    impl Surroundings for Late {
        fn clock(&self) -> Duration {
            Duration::ZERO
        }
    }
    let sandbox = WasmSandbox::new(PATIENT);
    let endless = sandbox.prepare(&module(ENDLESS)).unwrap();
    let call = Call::start(&PATIENT);
    let ran = sandbox.run(&endless, &call, &log_access(true), &mut Late);
    assert_eq!((ran.ending, ran.work), (Ending::Overdue, 0));
}

/// A module that uses what its manifest does not request is not started.
#[test]
fn what_was_not_requested_is_not_offered() {
    for (of, function) in [
        ("whispercms:content", "find"),
        ("whispercms:sitemap", "answer"),
    ] {
        let text = format!(
            r#"(module (import "{of}" "{function}" (func (param i32 i32) (result i32)))
                (func (export "whispercms_start")))"#
        );
        let module = modules::text(&text);
        let ran = run_within(PATIENT, &module);
        assert!(is_fault(&ran.ending, of), "{ran:?}");
        // Nor when there is something to read.
        let sandbox = WasmSandbox::new(PATIENT);
        let module = sandbox.prepare(&module).unwrap();
        let mut around = FakeSurroundings::default();
        let call = Call::start(&PATIENT);
        let same = sandbox.run(&module, &call, &log_access(true), &mut around);
        assert_eq!(same.ending, ran.ending);
    }
}
