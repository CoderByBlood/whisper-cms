//! Modules that read their settings (specs/029-extension-configuration contracts/host-interface.md).

use domain::extension::EntryPoint;

use super::modules::text;

/// How much room each setting has in the memory of [`reading`], its name included.
const ROOM: usize = 4_096;

/// A module that has `entries`, and in each reads the settings `names`, one after the other, and writes what it
/// finds to the log as a warning, which a server shows without being asked: `days=14`, or the result, as in
/// `days=-3`. The names have no quotes and no backslashes.
#[must_use]
pub fn reading(names: &[&str], entries: &[EntryPoint]) -> Vec<u8> {
    let places = || names.iter().zip((0..).step_by(ROOM));
    let data = places().map(|(name, at)| format!("(data (i32.const {at}) \"{name}=\")"));
    let reads = places().map(|(name, at)| {
        let length = name.len();
        format!("(call $tell (i32.const {at}) (i32.const {length}))")
    });
    let reads = reads.collect::<Vec<_>>().concat();
    let entries = entries.iter().map(|entry| {
        let parameters = if *entry == EntryPoint::Start {
            ""
        } else {
            "(param i32 i32)"
        };
        let export = entry.export();
        format!("(func (export \"{export}\") {parameters} {reads})")
    });
    text(&format!(
        r#"(module
            (import "whispercms:settings" "read"
                (func $read (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            (memory (export "memory") {pages})
            {data}
            (func $tell (param $at i32) (param $length i32) (local $value i32) (local $result i32)
                (local.set $value (i32.add (i32.add (local.get $at) (local.get $length)) (i32.const 1)))
                (local.set $result (call $read (local.get $at) (local.get $length)
                    (local.get $value) (i32.const {room})))
                (if (i32.lt_s (local.get $result) (i32.const 0))
                    (then
                        (i32.store8 (local.get $value) (i32.const 45))
                        (i32.store8 (i32.add (local.get $value) (i32.const 1))
                            (i32.sub (i32.const 48) (local.get $result)))
                        (local.set $result (i32.const 2))))
                (drop (call $write (i32.const 2) (local.get $at)
                    (i32.add (i32.sub (local.get $value) (local.get $at)) (local.get $result)))))
            {entries})"#,
        pages = names.len() * ROOM / (1 << 16) + 1,
        data = data.collect::<Vec<_>>().concat(),
        room = ROOM - 100,
        entries = entries.collect::<Vec<_>>().concat(),
    ))
}

/// The settings of [`using`], of which there can be as many as an extension may declare.
#[must_use]
pub fn hundred() -> Vec<String> {
    (0..100).map(|number| format!("setting_{number}")).collect()
}

/// What declares the settings `names`: texts of 300 characters by default.
#[must_use]
pub fn texts(names: &[String]) -> String {
    let default = "a".repeat(300);
    let tables = names.iter().map(|name| {
        format!("\n[settings.{name}]\ntype = \"long_text\"\ndefault = \"{default}\"\n")
    });
    tables.collect()
}

/// A module that has `entries`, and in each reads the settings `names`, one after the other, and fails if one has
/// no value. If one is [`EntryPoint::Route`], it then gives `answer`. Without names, it knows nothing of settings.
#[must_use]
pub fn using(names: &[String], entries: &[EntryPoint], answer: &str) -> Vec<u8> {
    let places = || names.iter().zip((0..).step_by(64));
    let data = places().map(|(name, at)| format!("(data (i32.const {at}) \"{name}\")"));
    let reads = places().map(|(name, at)| {
        let length = name.len();
        format!(
            "(if (i32.lt_s (call $read (i32.const {at}) (i32.const {length}) (i32.const 65536)
                (i32.const 65536)) (i32.const 0)) (then unreachable))"
        )
    });
    let reads = reads.collect::<Vec<_>>().concat();
    let answers = entries.contains(&EntryPoint::Route);
    let entries = entries.iter().map(|entry| {
        let parameters = if *entry == EntryPoint::Start {
            ""
        } else {
            "(param i32 i32)"
        };
        let end = if *entry == EntryPoint::Route {
            format!(
                "(drop (call $answer (i32.const 32768) (i32.const {})))",
                answer.len()
            )
        } else {
            String::new()
        };
        let export = entry.export();
        format!("(func (export \"{export}\") {parameters} {reads} {end})")
    });
    let read = if names.is_empty() {
        ""
    } else {
        r#"(import "whispercms:settings" "read"
                (func $read (param i32 i32 i32 i32) (result i32)))"#
    };
    let import = if answers {
        r#"(import "whispercms:theme" "answer" (func $answer (param i32 i32) (result i32)))"#
    } else {
        ""
    };
    text(&format!(
        r#"(module
            {read}
            {import}
            (memory (export "memory") 2)
            {data}
            (data (i32.const 32768) "{answer}")
            {entries})"#,
        data = data.collect::<Vec<_>>().concat(),
        answer = answer.replace('"', "\\22"),
        entries = entries.collect::<Vec<_>>().concat(),
    ))
}
