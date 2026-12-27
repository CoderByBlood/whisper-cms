//! The handlers that read the settings of their extension, which every `Sandbox` must run alike
//! (specs/029-extension-configuration contracts/host-interface.md).

use std::collections::BTreeMap;
use std::sync::Arc;

use application::extensions::{Call, During, Invocation, LineLevel, LogLine};
use domain::configuration::BaseAddress;
use domain::content::{FieldRules, Written};
use domain::extension::{Access, Capability, Ending, EntryPoint, InvocationLimits, Need};
use domain::media::Library;
use domain::setting::{
    About, SettingDeclaration, SettingDeclarations, SettingName, SettingType, Settings,
};

use super::answering::{asked, others};
use super::calling::ended as told_outcome;
use super::emitting::told;
use crate::packages::modules;

/// The settings of [`settings`], each with its name: `note`, which has the text that is asked for, and
/// `empty`, which has no value.
const NOTE: &str = "note";
const EMPTY: &str = "empty";

/// The settings of an extension whose `note` is `note`, if a setting can have that text, and whose `empty`
/// has no value.
fn settings(note: &str) -> Option<Settings> {
    let declare = |name| {
        let of = (SettingType::LongText, false);
        let single = |name| {
            SettingDeclaration::single(name, About::default(), of, FieldRules::default(), None)
        };
        SettingName::new(name).and_then(single)
    };
    let all = [NOTE, EMPTY].into_iter().flat_map(declare).collect();
    let declared = SettingDeclarations::new(all).unwrap_or_default();
    let (values, _) = declared.read(&[(NOTE, Written::Text(note))]);
    let base = BaseAddress::parse("https://example.org/").ok();
    base.and_then(|base| Settings::new(&declared, &values, &base, Library::NONE).ok())
}

/// The access of an extension that asks to write to the log and to read its settings, in which `note` is
/// `note`. It gets the first, and the second if that is `granted`.
#[must_use]
pub fn settings_access(note: &str, granted: bool) -> Access {
    let (log, read) = (Capability::Log, Capability::ReadSettings);
    let requests = BTreeMap::from([(log, Need::Optional), (read, Need::Optional)]);
    let grants = granted.then_some(read).into_iter().chain([log]).collect();
    let access = Access::decide(&requests, &grants).unwrap_or_default();
    let settings = settings(note).map(Arc::new);
    settings.into_iter().fold(access, Access::with_settings)
}

/// A handler that every sandbox must run alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSample {
    /// What it does.
    pub name: String,
    /// Its module.
    pub module: Vec<u8>,
    /// How it is called.
    pub call: Call,
    /// Its access, with its settings.
    pub access: Access,
    /// What it must give. The work is the least that it must do; the reason of a fault is a part
    /// of it.
    pub expected: Invocation,
    /// The settings that it asks for.
    pub reads: Vec<String>,
}

impl SettingsSample {
    /// Whether `result` is as expected.
    #[must_use]
    pub fn accepts(&self, result: &Invocation) -> bool {
        let ending = match (&self.expected.ending, &result.ending) {
            (Ending::Fault { reason: part }, Ending::Fault { reason }) => reason.contains(part),
            (expected, ending) => expected == ending,
        };
        ending
            && result.work >= self.expected.work
            && result.lines == self.expected.lines
            && result.denied == self.expected.denied
            && result.out_of_phase == self.expected.out_of_phase
    }
}

/// Where a module of [`module`] has the names that it asks for, and where it reads values to.
const NAME: usize = 0;
const VALUE: usize = 1_024;

/// A module whose `entry` runs `body`, with the bytes `name` at [`NAME`], and `untouched` at [`VALUE`].
fn module(entry: EntryPoint, memory: bool, name: &[u8], body: &str) -> Vec<u8> {
    let name: Vec<_> = name.iter().map(|byte| format!("\\{byte:02x}")).collect();
    let name = name.concat();
    let memory = if memory {
        format!(
            "(memory (export \"memory\") 1) (data (i32.const {NAME}) \"{name}\")
             (data (i32.const {VALUE}) \"untouched\")"
        )
    } else {
        String::new()
    };
    let parameters = if entry == EntryPoint::Start {
        ""
    } else {
        "(param i32 i32)"
    };
    modules::text(&format!(
        r#"(module
            (import "whispercms:settings" "read"
                (func $read (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            {memory}
            (func $is (param i32 i32)
                (if (i32.ne (local.get 0) (local.get 1)) (then unreachable)))
            (func (export "{}") {parameters} {body}))"#,
        entry.export()
    ))
}

/// The reading of a name of `length` bytes into `room` bytes at `address`, which must give `result`, or trap.
fn gives(length: usize, address: usize, room: usize, result: i32) -> String {
    format!(
        "(call $is (call $read (i32.const {NAME}) (i32.const {length}) (i32.const {address})
            (i32.const {room})) (i32.const {result}))"
    )
}

/// The writing of `length` bytes of what was read.
fn says(length: usize) -> String {
    format!("(drop (call $write (i32.const 1) (i32.const {VALUE}) (i32.const {length})))")
}

/// A handler of a request that asks for the setting `name`, whose own settings are [`settings`] of `hello`.
fn sample(what: &str, name: &[u8], body: &str, expected: Invocation) -> SettingsSample {
    let named = std::str::from_utf8(name).ok();
    SettingsSample {
        name: what.to_owned(),
        module: module(EntryPoint::Start, true, name, body),
        call: Call::start(&InvocationLimits::STANDARD),
        access: settings_access("hello", true),
        expected,
        reads: named.into_iter().map(str::to_owned).collect(),
    }
}

/// The end of a handler that came to its end after `work` at least, and wrote `lines`.
fn done(work: u64, lines: &[&str]) -> Invocation {
    let lines = lines.iter().map(|text| LogLine {
        level: LineLevel::Info,
        text: (*text).to_owned(),
    });
    Invocation {
        work,
        lines: lines.collect(),
        ..Invocation::ended(Ending::Completed)
    }
}

/// The handlers: `read` with each of its results, wherever a module runs.
#[must_use]
pub fn settings_samples() -> Vec<SettingsSample> {
    [everywhere(), values(), nothing(), faulty()].concat()
}

/// Everything that a module is called for, each with its name.
fn calls() -> Vec<(String, Call)> {
    let more = [
        ("endpoint".to_owned(), asked()),
        ("outcome of a call".to_owned(), told_outcome(0)),
        (
            "event of a plugin that a call's outcome caused".to_owned(),
            told(During::Outcome { of_a_request: true }),
        ),
    ];
    others().into_iter().chain(more).collect()
}

fn everywhere() -> Vec<SettingsSample> {
    let body = gives(NOTE.len(), VALUE, 100, 7) + &says(7);
    let samples = calls().into_iter().map(|(during, call)| SettingsSample {
        module: module(call.entry, true, NOTE.as_bytes(), &body),
        call,
        ..sample(
            &format!("reads a setting in: {during}"),
            NOTE.as_bytes(),
            "",
            done(200, &["\"hello\""]),
        )
    });
    samples.collect()
}

fn values() -> Vec<SettingsSample> {
    let note = NOTE.as_bytes();
    let long = "a".repeat(9_000);
    let read = |room, result| gives(NOTE.len(), VALUE, room, result);
    vec![
        sample(
            "reads a value with just enough room",
            note,
            &(read(7, 7) + &says(7)),
            done(200, &["\"hello\""]),
        ),
        sample(
            "reads a value with too little room, and gets its length",
            note,
            &(read(6, 7) + &read(0, 7) + &says(9)),
            done(300, &["untouched"]),
        ),
        SettingsSample {
            access: settings_access(&long, true),
            ..sample(
                "reads a long value, which is work",
                note,
                &read(60_000, 9_002),
                done(100 + (9_002 + 4) / 32, &[]),
            )
        },
        SettingsSample {
            access: settings_access("another", true),
            ..sample(
                "reads its own setting, and not that of the one before",
                note,
                &(read(100, 9) + &says(9)),
                done(200, &["\"another\""]),
            )
        },
    ]
}

fn nothing() -> Vec<SettingsSample> {
    let asks = |name: &[u8], result| gives(name.len(), VALUE, 100, result);
    let empty = EMPTY.as_bytes();
    let long = "n".repeat(65);
    let refused =
        |what: &str, name: &[u8], result| sample(what, name, &asks(name, result), done(100, &[]));
    vec![
        refused("reads a setting without a value", empty, -3),
        refused("reads a setting that is not declared", b"other", -4),
        refused("reads a setting without a name", b"", -4),
        refused("reads a name that is too long", long.as_bytes(), -4),
        refused("reads a name that is no text", b"\xff\xfe", -4),
        SettingsSample {
            access: settings_access("hello", false),
            reads: vec![NOTE.to_owned(); 2],
            ..sample(
                "reads a setting without a grant",
                NOTE.as_bytes(),
                &asks(NOTE.as_bytes(), -2).repeat(2),
                Invocation {
                    denied: BTreeMap::from([(Capability::ReadSettings, 2)]),
                    ..done(200, &[])
                },
            )
        },
    ]
}

fn faulty() -> Vec<SettingsSample> {
    let fault = |reason: &str| {
        Invocation::ended(Ending::Fault {
            reason: reason.to_owned(),
        })
    };
    let note = NOTE.as_bytes();
    let read = |address, room| gives(NOTE.len(), address, room, 7);
    vec![
        sample(
            "reads a name outside its memory",
            note,
            "(drop (call $read (i32.const 65530) (i32.const 7) (i32.const 0) (i32.const 0)))",
            fault("outside its memory"),
        ),
        sample(
            "reads a value to outside its memory",
            note,
            &read(65_530, 7),
            fault("outside its memory"),
        ),
        SettingsSample {
            module: module(EntryPoint::Start, false, b"", &read(0, 0)),
            ..sample("reads without a memory", note, "", fault("no memory"))
        },
    ]
}
