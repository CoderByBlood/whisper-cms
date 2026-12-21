//! Which modules are valid: WebAssembly 2.0, and nothing that came later.

use adapter_wasm::WasmModules;
use application::extensions::{ModuleError, ModuleReader};
use domain::extension::{Import, Item, ModuleShape};
use testkit::conformance::module_reader::{Samples, check};
use testkit::packages::modules::{
    component, echoing, echoing_shape, function_type, functions, list, module, number, section,
    text, types, writing, writing_shape,
};

/// What is found in `module`.
fn shape(module: &[u8]) -> Result<ModuleShape, ModuleError> {
    WasmModules::default().check(&[module]).remove(0)
}

/// The verdict on `module`.
fn verdict(module: &[u8]) -> Result<(), ModuleError> {
    shape(module).map(drop)
}

/// A module of a memory, a table, and one function without parameters and results of `body`.
fn with_code(body: &[u8]) -> Vec<u8> {
    let body = [&[0], body, &[0x0b]].concat();
    module(&[
        section(1, &list(&[function_type(0, 0)])),
        section(3, &[1, 0]),
        section(4, &[1, 0x70, 0, 1]),
        section(5, &[1, 0, 1]),
        section(10, &list(&[[number(body.len()), body].concat()])),
    ])
}

#[test]
fn the_adapter_conforms() {
    let samples = Samples {
        valid: &writing(1, "hello"),
        shape: writing_shape(),
        handler: &echoing(1),
        handler_shape: echoing_shape(),
        component: &component(),
        invalid: b"\0asm\x01\0\0",
        complex: &types(10_001),
        starting: &text("(module (func) (start 0))"),
        large: &text("(module (memory 257))"),
    };
    assert_eq!(check(&WasmModules::default(), &samples), Ok(()));
}

#[test]
fn everything_of_webassembly_2_but_vectors_is_accepted() {
    for (what, body) in [
        ("sign extension", [0x41, 0, 0xc0, 0x1a].as_slice()),
        (
            "conversions without traps",
            &[0x43, 0, 0, 0, 0, 0xfc, 0, 0x1a],
        ),
        ("bulk memory", &[0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0b, 0]),
        ("references", &[0xd0, 0x6f, 0x1a]),
    ] {
        assert_eq!(verdict(&with_code(body)), Ok(()), "{what}");
    }
    // i32.const 0, twice, for a function of two results
    let several = functions(&[function_type(0, 2)], &[vec![0x41, 0, 0x41, 0]]);
    assert_eq!(verdict(&several), Ok(()), "several results");
    assert_eq!(verdict(&module(&[])), Ok(()), "nothing at all");
}

#[test]
fn vector_instructions_are_refused() {
    let constant = [vec![0xfd, 0x0c], vec![0; 16], vec![0x1a]].concat();
    for (what, module) in [
        ("an instruction", with_code(&constant)),
        ("a type", text("(module (type (func (param v128))))")),
        (
            "a global",
            text("(module (global v128 (v128.const i64x2 0 0)))"),
        ),
    ] {
        let reason = verdict(&module).map_err(|error| error.to_string());
        assert!(
            matches!(&reason, Err(reason) if reason.contains("SIMD")),
            "{what}: {reason:?}"
        );
    }
}

#[test]
fn what_a_module_imports_and_offers_the_host_is_found() {
    let module = text(
        r#"(module
            (import "a" "f" (func (param i32 i64 f32 f64 funcref externref) (result i32 i32)))
            (import "b" "t" (table 1 funcref))
            (import "c" "g" (global i32))
            (import "d" "\n" (func))
            (memory 1)
            (table 1 externref)
            (func $g (result f64) (f64.const 0))
            (export "memory" (memory 0))
            (export "whispercms_a" (func 0))
            (export "whispercms_b" (func $g))
            (export "whispercms_c" (table 1))
            (export "whispercms_d" (global 0))
            (export "whispercms_e" (memory 0))
            (export "Whispercms_f" (func 0))
            (export "other" (func 0)))"#,
    );
    let function = |signature: &str| Item::Function(signature.to_owned());
    let import = |module: &str, name: &str, item| Import {
        module: module.to_owned(),
        name: name.to_owned(),
        item,
    };
    let first = "(i32, i64, f32, f64, funcref, externref) -> (i32, i32)";
    assert_eq!(
        shape(&module),
        Ok(ModuleShape {
            imports: vec![
                import("a", "f", function(first)),
                import("b", "t", Item::Other),
                import("c", "g", Item::Other),
                import("d", "\n", function("() -> ()")),
            ],
            exports: [
                ("memory", Item::Memory),
                ("whispercms_a", function(first)),
                ("whispercms_b", function("() -> (f64)")),
                ("whispercms_c", Item::Other),
                ("whispercms_d", Item::Other),
                ("whispercms_e", Item::Memory),
            ]
            .map(|(name, item)| (name.to_owned(), item))
            .to_vec(),
        })
    );
    let memory = text(r#"(module (import "a" "m" (memory 1)))"#);
    assert_eq!(
        shape(&memory).map(|shape| shape.imports),
        Ok(vec![import("a", "m", Item::Memory)])
    );
}

#[test]
fn a_long_type_is_cut() {
    let of = |count: usize| {
        let values = " i32".repeat(count);
        let module = format!("(module (func (export \"whispercms_start\") (param{values})))");
        shape(&text(&module)).map(|shape| shape.exports)
    };
    let exports = |values: String| {
        let item = Item::Function(format!("({values}) -> ()"));
        Ok(vec![("whispercms_start".to_owned(), item)])
    };
    assert_eq!(of(16), exports(["i32"; 16].join(", ")));
    assert_eq!(of(17), exports(format!("{}, …", ["i32"; 16].join(", "))));
}

#[test]
fn a_memory_begins_with_16_mib_at_most() {
    assert_eq!(verdict(&text("(module (memory 256 65536))")), Ok(()));
    assert_eq!(
        verdict(&text("(module (memory 257))")).map_err(|error| error.to_string()),
        Err("its memory begins with 257 pages of 64 KiB, and at most 256 are allowed".to_owned())
    );
}

#[test]
fn later_proposals_are_refused() {
    for (what, module) in [
        ("threads", with_code(&[0xfe, 0x03, 0])),
        ("tail calls", with_code(&[0x12, 0])),
        ("relaxed vectors", with_code(&[0, 0xfd, 0x80, 0x02, 0x1a])),
        ("exceptions", module(&[section(13, &[0])])),
        ("several memories", module(&[section(5, &[2, 0, 1, 0, 1])])),
        ("large memories", module(&[section(5, &[1, 4, 1])])),
        ("structures", module(&[section(1, &[1, 0x5f, 0])])),
        (
            "typed references",
            module(&[section(1, &[1, 0x60, 1, 0x64, 0x70, 0])]),
        ),
        (
            "computed constants",
            module(&[section(6, &[1, 0x7f, 0, 0x41, 1, 0x41, 1, 0x6a, 0x0b])]),
        ),
    ] {
        assert!(
            matches!(verdict(&module), Err(ModuleError::Invalid { .. })),
            "{what}"
        );
    }
}

#[test]
fn a_group_of_types_is_refused_before_it_is_read() {
    let many = [number(1), vec![0x4e], number(900_000), vec![0x60, 0, 0]].concat();
    assert_eq!(
        verdict(&module(&[section(1, &many)])),
        Err(ModuleError::Invalid {
            offset: 11,
            reason: "a type is not a function type".to_owned(),
        })
    );
}

#[test]
fn the_place_of_a_mistake_is_given() {
    // An instruction that does not exist, in the only function.
    let wrong = functions(&[function_type(0, 0)], &[vec![0x01, 0xff]]);
    let place = wrong.len() - 2;
    let error = verdict(&wrong);
    assert!(
        matches!(&error, Err(ModuleError::Invalid { offset, .. }) if *offset == place),
        "{error:?}"
    );
}

#[test]
fn types_that_end_early_are_refused() {
    let valid = section(1, &list(&[function_type(2, 3)]));
    let body = valid.split_at(2).1;
    for length in 0..body.len() {
        let (short, _) = body.split_at(length);
        let error = verdict(&module(&[section(1, short)]));
        assert!(
            matches!(error, Err(ModuleError::Invalid { .. })),
            "{length}"
        );
    }
}
