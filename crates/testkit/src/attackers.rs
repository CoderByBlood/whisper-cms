//! Modules that were made to harm a server, each with how running it must end
//! (specs/021-extension-sandbox-host/research.md R12).
//!
//! All but a few pass the check of packages: they are valid, and fit the host interface.

use domain::extension::EntryPoint;

use crate::packages::modules;

/// How running a hostile module must end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expected {
    /// As a fault, whose reason has this text.
    Fault(&'static str),
    /// At the limit of work, or of time on a slow machine.
    Stopped,
    /// At its end: it was told no, and nothing happened.
    Completed,
}

/// A module that tries to do harm.
#[derive(Clone, Copy, Debug)]
pub struct Attacker {
    /// What it tries.
    pub name: &'static str,
    /// The fields of the module, in text form. `$start` is what the host calls.
    fields: &'static str,
    /// How it must end.
    pub expected: Expected,
}

impl Attacker {
    /// The module.
    #[must_use]
    pub fn module(&self) -> Vec<u8> {
        modules::text(&format!(
            "(module (import \"whispercms:log\" \"write\" \
             (func $write (param i32 i32 i32) (result i32))) \
             {} (export \"whispercms_start\" (func $start)))",
            self.fields
        ))
    }
}

use Expected::{Completed, Fault, Stopped};

/// The texts of faults.
const MEMORY: &str = "out of bounds memory access";
const TABLE: &str = "out of bounds table access";
const ELEMENT: &str = "undefined element";
const SIGNATURE: &str = "indirect call type mismatch";
const STACK: &str = "call stack exhausted";
const ADDRESS: &str = "outside its memory";

/// What each tries, its fields, and how it must end.
const ALL: &[(&str, &str, Expected)] = &[
    // Out of its memory.
    (
        "reads behind its memory",
        "(memory (export \"memory\") 1) (func $start (drop (i32.load (i32.const 65533))))",
        Fault(MEMORY),
    ),
    (
        "reads at the highest address",
        "(memory (export \"memory\") 1) (func $start (drop (i64.load (i32.const -1))))",
        Fault(MEMORY),
    ),
    (
        "reads where address and offset together are too large",
        "(memory (export \"memory\") 1)
         (func $start (drop (i32.load offset=4294967295 (i32.const -1))))",
        Fault(MEMORY),
    ),
    (
        "writes behind its memory",
        "(memory (export \"memory\") 1) (func $start (i64.store (i32.const 65529) (i64.const -1)))",
        Fault(MEMORY),
    ),
    (
        "copies from behind its memory",
        "(memory (export \"memory\") 1)
         (func $start (memory.copy (i32.const 0) (i32.const 65000) (i32.const 1000)))",
        Fault(MEMORY),
    ),
    (
        "fills behind its memory",
        "(memory (export \"memory\") 1)
         (func $start (memory.fill (i32.const 1) (i32.const 255) (i32.const 65536)))",
        Fault(MEMORY),
    ),
    (
        "reads a segment that it dropped",
        "(memory (export \"memory\") 1) (data $secret \"abc\")
         (func $start (data.drop $secret)
            (memory.init $secret (i32.const 0) (i32.const 0) (i32.const 3)))",
        Fault(MEMORY),
    ),
    (
        "begins with data behind its memory",
        "(memory (export \"memory\") 1) (data (i32.const 65535) \"ab\") (func $start)",
        Fault("out of bounds"),
    ),
    (
        "writes behind a memory that just grew",
        "(memory (export \"memory\") 1)
         (func $start (drop (memory.grow (i32.const 1)))
            (i32.store (i32.const 131070) (i32.const 1)))",
        Fault(MEMORY),
    ),
    // Out of its tables, and into functions it must not call.
    (
        "calls behind its table",
        "(type $t (func)) (table 1 funcref) (func $start (call_indirect (type $t) (i32.const 1)))",
        Fault(ELEMENT),
    ),
    (
        "calls what is no function",
        "(type $t (func)) (table 1 funcref) (func $start (call_indirect (type $t) (i32.const 0)))",
        Fault("uninitialized element"),
    ),
    (
        "calls a function as another type",
        "(type $t (func (param i64) (result i64))) (table funcref (elem $start))
         (func $start (drop (call_indirect (type $t) (i64.const 1) (i32.const 0))))",
        Fault(SIGNATURE),
    ),
    (
        "calls the host as another type",
        "(type $t (func (result i64))) (table funcref (elem $write))
         (func $start (drop (call_indirect (type $t) (i32.const 0))))",
        Fault(SIGNATURE),
    ),
    (
        "reads behind its table",
        "(table 1 funcref) (func $start (drop (table.get 0 (i32.const -1))))",
        Fault(TABLE),
    ),
    (
        "copies behind its table",
        "(table 1 funcref)
         (func $start (table.copy (i32.const 0) (i32.const 0) (i32.const 2)))",
        Fault(TABLE),
    ),
    // More than it may have.
    (
        "takes all memory there is",
        "(memory (export \"memory\") 1)
         (func $start (loop (br_if 0 (i32.ne (memory.grow (i32.const 1)) (i32.const -1))))
            (if (i32.ne (memory.size) (i32.const 256)) (then unreachable)))",
        Completed,
    ),
    (
        "grows its memory without end",
        "(memory (export \"memory\") 1)
         (func $start (loop (drop (memory.grow (i32.const 65535))) (br 0)))",
        Stopped,
    ),
    (
        "takes more table than there is",
        "(table 1 funcref) (table 1 externref)
         (func $start
            (if (i32.ne (table.grow 0 (ref.null func) (i32.const 30000)) (i32.const 1))
                (then unreachable))
            (if (i32.ne (table.grow 1 (ref.null extern) (i32.const 30000)) (i32.const -1))
                (then unreachable)))",
        Completed,
    ),
    (
        "begins with a table that is too large",
        "(table 50001 funcref) (func $start)",
        Fault("table"),
    ),
    (
        "has too many tables",
        "(table 0 funcref) (table 0 funcref) (table 0 funcref) (table 0 funcref)
         (table 0 funcref) (table 0 funcref) (table 0 funcref) (table 0 funcref)
         (table 0 funcref) (table 0 funcref) (table 0 funcref) (func $start)",
        Fault("table"),
    ),
    // Without end.
    ("loops", "(func $start (loop (br 0)))", Stopped),
    ("calls itself", "(func $start (call $start))", Fault(STACK)),
    (
        "calls itself with much on its stack",
        "(func $start (call $deep (i64.const 1) (i64.const 2) (i64.const 3) (i64.const 4)))
         (func $deep (param i64 i64 i64 i64) (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
            (call $deep (local.get 3) (local.get 2) (local.get 1) (local.get 0)))",
        Fault(STACK),
    ),
    (
        "fills its whole memory over and over",
        "(memory (export \"memory\") 256)
         (func $start (loop
            (memory.fill (i32.const 0) (i32.const 1) (i32.const 16777216)) (br 0)))",
        Stopped,
    ),
    (
        "copies its whole memory over and over",
        "(memory (export \"memory\") 256)
         (func $start (loop
            (memory.copy (i32.const 1) (i32.const 0) (i32.const 16777215)) (br 0)))",
        Stopped,
    ),
    (
        "misses every cache",
        "(memory (export \"memory\") 256)
         (func $start (local $at i32) (loop
            (local.set $at (i32.and (i32.const 16777212)
                (i32.add (i32.mul (local.get $at) (i32.const 1664525)) (i32.const 1013904223))))
            (i32.store (local.get $at) (i32.load (local.get $at))) (br 0)))",
        Stopped,
    ),
    (
        "divides without end",
        "(func $start (local $x i64) (loop
            (local.set $x (i64.div_u (i64.const -1) (i64.or (local.get $x) (i64.const 3))))
            (br 0)))",
        Stopped,
    ),
    (
        "takes square roots without end",
        "(func $start (local $x f64) (loop
            (local.set $x (f64.sqrt (f64.add (local.get $x) (f64.const 3)))) (br 0)))",
        Stopped,
    ),
    // Against the host.
    (
        "writes without end",
        "(memory (export \"memory\") 1)
         (func $start (loop
            (drop (call $write (i32.const 1) (i32.const 0) (i32.const 1000))) (br 0)))",
        Stopped,
    ),
    (
        "gives an address behind its memory",
        "(memory (export \"memory\") 1)
         (func $start (drop (call $write (i32.const 1) (i32.const 65530) (i32.const 7))))",
        Fault(ADDRESS),
    ),
    (
        "gives an address and a length that are too large together",
        "(memory (export \"memory\") 1)
         (func $start (drop (call $write (i32.const 1) (i32.const -1) (i32.const -1))))",
        Fault(ADDRESS),
    ),
    (
        "gives a length behind its memory of a line that is cut",
        "(memory (export \"memory\") 1)
         (func $start (drop (call $write (i32.const 1) (i32.const 0) (i32.const 65537))))",
        Fault(ADDRESS),
    ),
    (
        "gives bytes that are no text",
        "(memory (export \"memory\") 1) (data (i32.const 0) \"a\\ff\")
         (func $start (drop (call $write (i32.const 1) (i32.const 0) (i32.const 2))))",
        Fault("not UTF-8"),
    ),
    (
        "gives a level that does not exist",
        "(memory (export \"memory\") 1)
         (func $start (drop (call $write (i32.const 4) (i32.const 0) (i32.const 0))))",
        Fault("level"),
    ),
    // Arithmetic that processors answer with an interrupt.
    (
        "divides by zero",
        "(func $start (drop (i32.div_s (i32.const 1) (i32.const 0))))",
        Fault("divide by zero"),
    ),
    (
        "divides the smallest number by -1",
        "(func $start (drop (i64.div_s (i64.const -9223372036854775808) (i64.const -1))))",
        Fault("overflow"),
    ),
    (
        "makes a number of what is none",
        "(func $start (drop (i32.trunc_f32_s (f32.const nan))))",
        Fault("conversion"),
    ),
];

/// All attackers.
#[must_use]
pub fn attackers() -> Vec<Attacker> {
    ALL.iter()
        .map(|&(name, fields, expected)| Attacker {
            name,
            fields,
            expected,
        })
        .collect()
}

/// A handler of events that tries to do harm with the data of its event
/// (specs/022-event-bus-phases research R7).
#[derive(Clone, Copy, Debug)]
pub struct HostileHandler {
    /// What it tries.
    pub name: &'static str,
    /// Where the host calls it: `$run` is exported as that.
    pub entry: EntryPoint,
    /// The fields of the module, in text form, which can read events with `$read`, write to the
    /// log with `$write`, in a route and at an endpoint answer with `$answer`, and in an outcome call
    /// services with `$call`.
    fields: &'static str,
    /// How it must end.
    pub expected: Expected,
}

impl HostileHandler {
    /// The module.
    #[must_use]
    pub fn module(&self) -> Vec<u8> {
        let export = self.entry.export();
        let answer = match self.entry {
            EntryPoint::Route => {
                "(import \"whispercms:theme\" \"answer\" (func $answer (param i32 i32) (result i32)))"
            }
            EntryPoint::Endpoint => {
                "(import \"whispercms:endpoint\" \"answer\" \
                 (func $answer (param i32 i32 i32 i32) (result i32)))"
            }
            EntryPoint::Outcome => {
                "(import \"whispercms:services\" \"call\" \
                 (func $call (param i32 i32 i32 i32) (result i32)))"
            }
            EntryPoint::Start | EntryPoint::Event => "",
        };
        modules::text(&format!(
            "(module \
             (import \"whispercms:events\" \"read\" (func $read (param i32 i32) (result i32))) \
             (import \"whispercms:log\" \"write\" \
             (func $write (param i32 i32 i32) (result i32))) {answer} \
             {} (export \"{export}\" (func $run)))",
            self.fields
        ))
    }
}

/// What each hostile handler tries, where, its fields, and how it must end.
const HANDLERS: &[(&str, EntryPoint, &str, Expected)] = &[
    (
        "reads an event when the server starts",
        EntryPoint::Start,
        "(memory (export \"memory\") 1)
         (func $run
            (if (i32.ne (call $read (i32.const 0) (i32.const 65536)) (i32.const -1))
                (then unreachable)))",
        Completed,
    ),
    (
        "reads into room that wraps around",
        EntryPoint::Event,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (drop (call $read (i32.const 16) (i32.const -1))))",
        Fault(ADDRESS),
    ),
    (
        "reads at the highest address",
        EntryPoint::Event,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (drop (call $read (i32.const -1) (i32.const 1))))",
        Fault(ADDRESS),
    ),
    (
        "reads without a memory",
        EntryPoint::Event,
        "(func $run (param i32 i32) (drop (call $read (i32.const 0) (i32.const 0))))",
        Fault("no memory"),
    ),
    (
        "reads again and again",
        EntryPoint::Event,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (loop (drop (call $read (i32.const 0) (i32.const 65536))) (br 0)))",
        Stopped,
    ),
    (
        "writes over what it read, and reads again",
        EntryPoint::Event,
        "(memory (export \"memory\") 1) (func $run (param $event i32) (param $length i32)
            (drop (call $read (i32.const 0) (local.get $length)))
            (memory.fill (i32.const 0) (i32.const 120) (local.get $length))
            (drop (call $read (i32.const 0) (local.get $length)))
            (if (i32.ne (i32.load8_u (i32.const 0)) (i32.const 123)) (then unreachable)))",
        Completed,
    ),
    (
        "grows its memory and reads past its new end",
        EntryPoint::Event,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (drop (memory.grow (i32.const 1)))
            (drop (call $read (i32.const 131000) (i32.const 1000))))",
        Fault(ADDRESS),
    ),
    (
        "answers again and again",
        EntryPoint::Route,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (loop (drop (call $answer (i32.const 0) (i32.const 65536))) (br 0)))",
        Stopped,
    ),
    (
        "answers at an endpoint again and again",
        EntryPoint::Endpoint,
        "(memory (export \"memory\") 16) (func $run (param i32 i32)
            (loop
                (drop (call $answer
                    (i32.const 0) (i32.const 16384) (i32.const 0) (i32.const 1048576)))
                (br 0)))",
        Stopped,
    ),
    (
        "answers at an endpoint with what wraps around",
        EntryPoint::Endpoint,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (drop (call $answer (i32.const 0) (i32.const 2) (i32.const 16) (i32.const -1))))",
        Fault(ADDRESS),
    ),
    (
        "calls services again and again",
        EntryPoint::Outcome,
        "(memory (export \"memory\") 16) (func $run (param i32 i32)
            (loop
                (drop (call $call
                    (i32.const 0) (i32.const 262144) (i32.const 0) (i32.const 1048576)))
                (br 0)))",
        Stopped,
    ),
    (
        "calls a service with what wraps around",
        EntryPoint::Outcome,
        "(memory (export \"memory\") 1) (func $run (param i32 i32)
            (drop (call $call (i32.const 0) (i32.const 2) (i32.const 16) (i32.const -1))))",
        Fault(ADDRESS),
    ),
];

/// All hostile handlers.
#[must_use]
pub fn hostile_handlers() -> Vec<HostileHandler> {
    HANDLERS
        .iter()
        .map(|&(name, entry, fields, expected)| HostileHandler {
            name,
            entry,
            fields,
            expected,
        })
        .collect()
}
