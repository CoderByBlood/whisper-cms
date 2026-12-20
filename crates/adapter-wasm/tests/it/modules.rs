//! Which modules are valid: WebAssembly 2.0, and nothing that came later.

use adapter_wasm::WasmModules;
use application::extensions::{ModuleError, ModuleReader};
use testkit::conformance::module_reader::{Samples, check};
use testkit::packages::modules::{
    component, function_type, functions, list, module, number, section, small, types,
};

/// The verdict on `module`.
fn verdict(module: &[u8]) -> Result<(), ModuleError> {
    WasmModules::default()
        .check(&[module])
        .into_iter()
        .collect()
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
        valid: &small(),
        component: &component(),
        invalid: b"\0asm\x01\0\0",
        complex: &types(10_001),
    };
    assert_eq!(check(&WasmModules::default(), &samples), Ok(()));
}

#[test]
fn everything_of_webassembly_2_is_accepted() {
    let constant = [vec![0xfd, 0x0c], vec![0; 16], vec![0x1a]].concat();
    for (what, body) in [
        ("sign extension", [0x41, 0, 0xc0, 0x1a].as_slice()),
        (
            "conversions without traps",
            &[0x43, 0, 0, 0, 0, 0xfc, 0, 0x1a],
        ),
        ("bulk memory", &[0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0b, 0]),
        ("references", &[0xd0, 0x6f, 0x1a]),
        ("vectors", &constant),
    ] {
        assert_eq!(verdict(&with_code(body)), Ok(()), "{what}");
    }
    // i32.const 0, twice, for a function of two results
    let several = functions(&[function_type(0, 2)], &[vec![0x41, 0, 0x41, 0]]);
    assert_eq!(verdict(&several), Ok(()), "several results");
    assert_eq!(verdict(&module(&[])), Ok(()), "nothing at all");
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
