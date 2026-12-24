//! WebAssembly modules for tests, put together byte by byte, also ones that were made to take long
//! or much memory to check (specs/020-extension-packages research R7, R18).

use domain::extension::{EventName, Import, Item, ModuleShape};

/// What a core module starts with.
const HEADER: &[u8] = b"\0asm\x01\0\0\0";

/// The sections of a module.
const TYPES: u8 = 1;
const FUNCTIONS: u8 = 3;
const MEMORIES: u8 = 5;
const GLOBALS: u8 = 6;
const EXPORTS: u8 = 7;
const CODE: u8 = 10;

/// `n` as WebAssembly writes numbers: 7 bits a byte, the lowest first.
#[must_use]
pub fn number(mut n: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let low = u8::try_from(n & 127).unwrap_or(0);
        n >>= 7;
        if n == 0 {
            bytes.push(low);
            return bytes;
        }
        bytes.push(low | 128);
    }
}

/// `parts` after their number.
#[must_use]
pub fn list(parts: &[Vec<u8>]) -> Vec<u8> {
    [number(parts.len()), parts.concat()].concat()
}

/// The section `id` with `body`.
#[must_use]
pub fn section(id: u8, body: &[u8]) -> Vec<u8> {
    [&[id], number(body.len()).as_slice(), body].concat()
}

/// A module of `sections`.
#[must_use]
pub fn module(sections: &[Vec<u8>]) -> Vec<u8> {
    [HEADER, &sections.concat()].concat()
}

/// A function type of `parameters` and `results` values of type `i32`.
#[must_use]
pub fn function_type(parameters: usize, results: usize) -> Vec<u8> {
    let values = |count| [number(count), vec![0x7f; count]].concat();
    [vec![0x60], values(parameters), values(results)].concat()
}

/// A module of the function types `types`, and a function of type 0 for each of `bodies`, which are
/// instructions without the final `end`.
#[must_use]
pub fn functions(types: &[Vec<u8>], bodies: &[Vec<u8>]) -> Vec<u8> {
    exporting(types, bodies, &[])
}

/// As [`functions`], with the section `exports`, if it is not empty.
fn exporting(types: &[Vec<u8>], bodies: &[Vec<u8>], exports: &[u8]) -> Vec<u8> {
    let code: Vec<Vec<u8>> = bodies
        .iter()
        .map(|body| {
            let body = [&[0], body.as_slice(), &[0x0b]].concat();
            [number(body.len()), body].concat()
        })
        .collect();
    module(&[
        section(TYPES, &list(types)),
        section(FUNCTIONS, &list(&vec![vec![0]; bodies.len()])),
        exports.to_vec(),
        section(CODE, &list(&code)),
    ])
}

/// The module that `text` describes in WebAssembly's text form, and nothing if it describes none.
#[must_use]
pub fn text(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap_or_default()
}

/// A module that writes `line` to the log when the server starts, with `level` as the host interface
/// numbers it. The line has no quotes and no backslashes.
#[must_use]
pub fn writing(level: i32, line: &str) -> Vec<u8> {
    let length = line.len();
    text(&format!(
        r#"(module
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 0) "{line}")
            (func (export "whispercms_start")
                (drop (call $write (i32.const {level}) (i32.const 0) (i32.const {length})))))"#
    ))
}

/// What [`writing`] imports and exports.
#[must_use]
pub fn writing_shape() -> ModuleShape {
    let function = |signature: &str| Item::Function(signature.to_owned());
    ModuleShape {
        imports: vec![Import {
            module: "whispercms:log".to_owned(),
            name: "write".to_owned(),
            item: function("(i32, i32, i32) -> (i32)"),
        }],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_start".to_owned(), function("() -> ()")),
        ],
    }
}

/// A module that handles every event: it reads the event's data into its memory, and writes it to
/// the log with `level` as the host interface numbers it. When reading fails, so does the writing.
#[must_use]
pub fn echoing(level: i32) -> Vec<u8> {
    text(&format!(
        r#"(module
            (import "whispercms:events" "read" (func $read (param i32 i32) (result i32)))
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            (memory (export "memory") 1)
            (func (export "whispercms_event") (param i32 i32)
                (drop (call $write
                    (i32.const {level})
                    (i32.const 0)
                    (call $read (i32.const 0) (i32.const 65536))))))"#
    ))
}

/// What [`echoing`] imports and exports.
#[must_use]
pub fn echoing_shape() -> ModuleShape {
    let function = |signature: &str| Item::Function(signature.to_owned());
    let import = |module: &str, name: &str, signature: &str| Import {
        module: module.to_owned(),
        name: name.to_owned(),
        item: function(signature),
    };
    ModuleShape {
        imports: vec![
            import("whispercms:events", "read", "(i32, i32) -> (i32)"),
            import("whispercms:log", "write", "(i32, i32, i32) -> (i32)"),
        ],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_event".to_owned(), function("(i32, i32) -> ()")),
        ],
    }
}

/// A theme's module whose route number `n` gives answer number `n` of `answers`, after asking every
/// one of `lookups`. An empty answer, or a route beyond them, gives none. It imports only what it
/// uses.
#[must_use]
pub fn answering(lookups: &[&str], answers: &[&str]) -> Vec<u8> {
    let data = [lookups, answers].concat().concat();
    let escaped: Vec<_> = data.bytes().map(|byte| format!("\\{byte:02x}")).collect();
    let escaped = escaped.concat();
    let mut at = 0;
    let mut call = |function: &str, text: &str| {
        let call = format!(
            "(drop (call ${function} (i32.const {at}) (i32.const {})))",
            text.len()
        );
        at += text.len();
        call
    };
    let asked: String = lookups.iter().map(|text| call("find", text)).collect();
    let answered: String = answers
        .iter()
        .enumerate()
        .map(|(number, text)| {
            let call = call("answer", text);
            let equal = format!("(i32.eq (local.get $route) (i32.const {number}))");
            if text.is_empty() {
                String::new()
            } else {
                format!("(if {equal} (then {call}))")
            }
        })
        .collect();
    let find = if lookups.is_empty() {
        ""
    } else {
        r#"(import "whispercms:content" "find" (func $find (param i32 i32) (result i32)))"#
    };
    text(&format!(
        r#"(module
            {find}
            (import "whispercms:theme" "answer" (func $answer (param i32 i32) (result i32)))
            (memory (export "memory") {})
            (data (i32.const 0) "{escaped}")
            (func (export "whispercms_route") (param $route i32) (param i32)
                {asked} {answered}))"#,
        data.len() / 65_536 + 1
    ))
}

/// What a module of [`answering`] without lookups imports and exports.
#[must_use]
pub fn answering_shape() -> ModuleShape {
    let function = |signature: &str| Item::Function(signature.to_owned());
    ModuleShape {
        imports: vec![Import {
            module: "whispercms:theme".to_owned(),
            name: "answer".to_owned(),
            item: function("(i32, i32) -> (i32)"),
        }],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            ("whispercms_route".to_owned(), function("(i32, i32) -> ()")),
        ],
    }
}

/// A module that answers every request to an endpoint with `head` and `content`
/// (specs/027-plugin-endpoints contracts/host-interface.md).
#[must_use]
pub fn replying(head: &str, content: &[u8]) -> Vec<u8> {
    let data = [head.as_bytes(), content].concat();
    let escaped: Vec<_> = data.iter().map(|byte| format!("\\{byte:02x}")).collect();
    text(&format!(
        r#"(module
            (import "whispercms:endpoint" "answer"
                (func $answer (param i32 i32 i32 i32) (result i32)))
            (memory (export "memory") {})
            (data (i32.const 0) "{}")
            (func (export "whispercms_endpoint") (param i32 i32)
                (drop (call $answer
                    (i32.const 0) (i32.const {head}) (i32.const {head}) (i32.const {content})))))"#,
        data.len() / 65_536 + 1,
        escaped.concat(),
        head = head.len(),
        content = content.len(),
    ))
}

/// What the content of an answer of [`Handling`] is.
#[derive(Clone, Copy, Debug)]
pub enum Said<'a> {
    /// These bytes.
    Bytes(&'a [u8]),
    /// What the handler is told of the request.
    Request,
    /// The message.
    Message,
}

/// What the handler of an endpoint does.
#[derive(Clone, Copy, Debug)]
pub struct Handling<'a> {
    /// The head of its answer.
    pub head: &'a str,
    /// The content of its answer.
    pub content: Said<'a>,
    /// The events that it emits before.
    pub emits: &'a [&'a str],
    /// What it does afterwards, in WebAssembly's text form.
    pub end: &'a str,
}

impl<'a> Handling<'a> {
    /// A handler that only answers.
    #[must_use]
    pub const fn saying(head: &'a str, content: Said<'a>) -> Self {
        Self {
            head,
            content,
            emits: &[],
            end: "",
        }
    }
}

/// A plugin's module whose endpoints do what `all` say, in the order of their names. It imports only
/// what it uses.
#[must_use]
pub fn handling(all: &[Handling<'_>]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut put = |bytes: &[u8]| {
        let place = format!("(i32.const {}) (i32.const {})", data.len(), bytes.len());
        data.extend_from_slice(bytes);
        place
    };
    // Where a message or a request is read to, after the texts.
    let sizes = |one: &Handling<'_>| {
        let emitted: usize = one.emits.iter().map(|event| event.len()).sum();
        let said = match one.content {
            Said::Bytes(bytes) => bytes.len(),
            Said::Request | Said::Message => 0,
        };
        one.head.len() + emitted + said
    };
    let room = (all.iter().map(sizes).sum::<usize>() / 65_536 + 1) * 65_536;
    let bodies = all.iter().enumerate().map(|(number, one)| {
        let emits = one.emits.iter();
        let emits = emits.map(|event| format!("(drop (call $emit {}))", put(event.as_bytes())));
        let emits = emits.collect::<Vec<_>>().concat();
        let head = put(one.head.as_bytes());
        let content = match one.content {
            Said::Bytes(bytes) => put(bytes),
            Said::Request => read("request", room),
            Said::Message => read("message", room),
        };
        format!(
            "(if (i32.eq (local.get $number) (i32.const {number}))
                (then {emits} (drop (call $answer {head} {content})) {}))",
            one.end
        )
    });
    let bodies = bodies.collect::<Vec<_>>().concat();
    let uses = |function: &str| bodies.contains(&format!("(call ${function} "));
    let imports = [
        ("endpoint", "request", "i32 i32"),
        ("endpoint", "message", "i32 i32"),
        ("endpoint", "answer", "i32 i32 i32 i32"),
        ("plugin-events", "emit", "i32 i32"),
    ];
    let imports = imports.iter().filter(|(_, function, _)| uses(function));
    let imports = imports.map(|(module, function, parameters)| {
        format!(
            "(import \"whispercms:{module}\" \"{function}\"
                (func ${function} (param {parameters}) (result i32)))"
        )
    });
    let escaped: Vec<_> = data.iter().map(|byte| format!("\\{byte:02x}")).collect();
    text(&format!(
        r#"(module
            {}
            (memory (export "memory") {})
            (data (i32.const 0) "{}")
            (func (export "whispercms_endpoint") (param $number i32) (param i32) {bodies}))"#,
        imports.collect::<Vec<_>>().concat(),
        room / 65_536 + 17,
        escaped.concat(),
    ))
}

/// Reads with `function` to `room`: where that is, and how much it was.
fn read(function: &str, room: usize) -> String {
    format!("(i32.const {room}) (call ${function} (i32.const {room}) (i32.const 1114112))")
}

/// What a module of [`replying`] imports and exports.
#[must_use]
pub fn replying_shape() -> ModuleShape {
    let function = |signature: &str| Item::Function(signature.to_owned());
    ModuleShape {
        imports: vec![Import {
            module: "whispercms:endpoint".to_owned(),
            name: "answer".to_owned(),
            item: function("(i32, i32, i32, i32) -> (i32)"),
        }],
        exports: vec![
            ("memory".to_owned(), Item::Memory),
            (
                "whispercms_endpoint".to_owned(),
                function("(i32, i32) -> ()"),
            ),
        ],
    }
}

/// What a plugin's module that only handles outcomes imports and exports.
#[must_use]
pub fn outcome_shape() -> ModuleShape {
    ModuleShape {
        imports: Vec::new(),
        exports: vec![(
            "whispercms_outcome".to_owned(),
            Item::Function("(i32, i32) -> ()".to_owned()),
        )],
    }
}

/// The module of [`Package::theme`](super::Package::theme): it answers its only route with the
/// template `post` and a title.
#[must_use]
pub fn theme() -> Vec<u8> {
    answering(&[], &[r#"{"template":"post","context":{"title":"Hello"}}"#])
}

/// A small valid module.
#[must_use]
pub fn small() -> Vec<u8> {
    ordinary(0)
}

/// A valid module of ordinary code, at least `size` bytes and at most 2,100 more, whose functions
/// differ in nothing but their number.
#[must_use]
pub fn ordinary(size: usize) -> Vec<u8> {
    functions(&[function_type(0, 0)], &ordinary_bodies(size))
}

/// As [`ordinary`], for a theme: the first function is the handler of its routes.
#[must_use]
pub fn ordinary_theme(size: usize) -> Vec<u8> {
    let name = b"whispercms_route";
    let export = [number(name.len()), name.to_vec(), vec![0, 0]].concat();
    let exports = section(EXPORTS, &list(&[export]));
    exporting(&[function_type(2, 0)], &ordinary_bodies(size), &exports)
}

/// The bodies of the functions of [`ordinary`].
fn ordinary_bodies(size: usize) -> Vec<Vec<u8>> {
    // i32.const 0, drop
    let body = [0x41, 0, 0x1a].repeat(670);
    vec![body; size / 2_016 + 1]
}

/// A component without anything in it.
#[must_use]
pub fn component() -> Vec<u8> {
    b"\0asm\x0d\0\x01\0".to_vec()
}

/// A valid module of `count` different function types.
#[must_use]
pub fn types(count: usize) -> Vec<u8> {
    let types: Vec<Vec<u8>> = (0..count).map(different_type).collect();
    module(&[section(TYPES, &list(&types))])
}

/// The function type number `index`, of sixteen parameters.
fn different_type(index: usize) -> Vec<u8> {
    let parameters = (0..16).map(|place| match (index >> (2 * place)) & 3 {
        0 => 0x7f,
        1 => 0x7e,
        2 => 0x7d,
        _ => 0x7c,
    });
    [vec![0x60, 16], parameters.collect(), vec![0]].concat()
}

/// A valid module of a memory and `count` exports of it.
#[must_use]
pub fn exports(count: usize) -> Vec<u8> {
    module(&[
        section(MEMORIES, &[1, 0, 1]),
        section(EXPORTS, &list(&memory_exports(count))),
    ])
}

/// `count` exports of the first memory.
fn memory_exports(count: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|index| [vec![6], format!("{index:06}").into_bytes(), vec![2, 0]].concat())
        .collect()
}

/// A module of `count` branch tables of `targets` targets each, to a block with `results` results. It
/// is valid, and checking it takes `count` × `targets` × `results` steps.
#[must_use]
pub fn branch_tables(count: usize, targets: usize, results: usize) -> Vec<u8> {
    // unreachable; br_table, all to the function's own block
    let table = [vec![0x0e], number(targets), vec![0; targets + 1]].concat();
    let body = [vec![0], table.repeat(count)].concat();
    functions(&[function_type(0, results)], &[body])
}

/// A valid module of about `size` bytes with `types` types, and `items` globals and exports each, the
/// rest being functions that leave as much as they can on the stack: the most memory that checking
/// can take. It has no imports, of which a module can have too few to matter, so that it is accepted.
#[must_use]
pub fn greedy(size: usize, types: usize, items: usize) -> Vec<u8> {
    greedy_with(size, types, items, function_type(0, 0), &[])
}

/// As [`greedy`], for a theme: one of the exports is the function `handler`, which answers its routes.
#[must_use]
pub fn greedy_theme(size: usize, types: usize, items: usize, handler: &str) -> Vec<u8> {
    let name = [number(handler.len()), handler.as_bytes().to_vec()].concat();
    let export = [name, vec![0, 0]].concat();
    greedy_with(size, types, items, function_type(2, 0), &[export])
}

/// As [`greedy`], with functions of the type `function`, and `others` among the exports.
fn greedy_with(
    size: usize,
    types: usize,
    items: usize,
    function: Vec<u8>,
    others: &[Vec<u8>],
) -> Vec<u8> {
    let function = vec![function];
    let types = [function, (1..types).map(different_type).collect()].concat();
    let globals = vec![vec![0x7f, 0, 0x41, 0, 0x0b]; items];
    let before = section(TYPES, &list(&types));
    let middle = [
        section(MEMORIES, &[1, 0, 1]),
        section(GLOBALS, &list(&globals)),
        section(
            EXPORTS,
            &list(&[memory_exports(items - others.len()), others.to_vec()].concat()),
        ),
    ]
    .concat();
    // A function's body may have at most 7,654,321 bytes.
    let count = 2 + size / 7_600_000;
    let left = size.saturating_sub(before.len() + middle.len() + 100);
    let pushes = (left / count).min(7_600_000) / 2;
    // i32.const 0, as often as it fits; unreachable, which allows any stack at the end
    let body = [vec![0], [0x41, 0].repeat(pushes), vec![0, 0x0b]].concat();
    let code = vec![[number(body.len()), body].concat(); count];
    let functions = section(FUNCTIONS, &list(&vec![vec![0]; count]));
    module(&[before, functions, middle, section(CODE, &list(&code))])
}

/// A plugin's module that proposes each of `proposals`, which is the event, `response` or `script` for
/// the function to call, and the proposal, when that event happens. Then it does what `end` says in
/// WebAssembly's text form. It imports only what it uses.
#[must_use]
pub fn proposing(proposals: &[(EventName, &str, &str)], end: &str) -> Vec<u8> {
    let actions = proposals.iter();
    let actions = actions.map(|(event, function, proposal)| (event.number(), *function, *proposal));
    acting(&actions.collect::<Vec<_>>(), end)
}

/// The functions that a module of [`acting`] calls with a text: what it calls each, and its module and
/// name in the host interface.
const ACTIONS: [(&str, &str, &str); 3] = [
    ("response", "response", "propose"),
    ("script", "script", "propose"),
    ("emit", "plugin-events", "emit"),
];

/// A plugin's module that takes each of `actions` when the event with its number happens: `response` or
/// `script` to propose the text, `emit` to emit it, or `echo` to write the event's data to the log as a warning, which
/// a server shows without being asked.
/// Then it does what `end` says in WebAssembly's text form. It imports only what it uses.
#[must_use]
pub fn acting(actions: &[(i32, &str, &str)], end: &str) -> Vec<u8> {
    let data: String = actions.iter().map(|(_, _, text)| *text).collect();
    let escaped: Vec<_> = data.bytes().map(|byte| format!("\\{byte:02x}")).collect();
    // What is read comes after the texts.
    let room = (data.len() / 65_536 + 1) * 65_536;
    let mut at = 0;
    let calls = actions.iter().map(|(event, function, text)| {
        let call = if *function == "echo" {
            format!(
                "(call $write (i32.const 2) (i32.const {room})
                    (call $read (i32.const {room}) (i32.const 65536)))"
            )
        } else {
            let length = text.len();
            format!("(call ${function} (i32.const {at}) (i32.const {length}))")
        };
        at += text.len();
        format!("(if (i32.eq (local.get $event) (i32.const {event})) (then (drop {call})))")
    });
    let calls: Vec<_> = calls.collect();
    let uses = |wanted: &str| actions.iter().any(|(_, function, _)| *function == wanted);
    let called = ACTIONS.iter().filter(|(function, ..)| uses(function));
    let mut imports: Vec<_> = called
        .map(|(function, module, name)| {
            format!(
                "(import \"whispercms:{module}\" \"{name}\"
                    (func ${function} (param i32 i32) (result i32)))"
            )
        })
        .collect();
    if uses("echo") {
        let both = r#"(import "whispercms:events" "read" (func $read (param i32 i32) (result i32)))
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))"#;
        imports.push(both.to_owned());
    }
    text(&format!(
        r#"(module
            {}
            (memory (export "memory") {})
            (data (i32.const 0) "{}")
            (func (export "whispercms_event") (param $event i32) (param i32) {} {end}))"#,
        imports.concat(),
        room / 65_536 + 1,
        escaped.concat(),
        calls.concat(),
    ))
}
