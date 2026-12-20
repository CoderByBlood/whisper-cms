//! The limits that keep a valid module from taking long or much memory to check
//! (specs/020-extension-packages/data-model.md `ModuleLimits`).

use adapter_wasm::WasmModules;
use application::extensions::{ModuleError, ModuleReader};
use domain::extension::ModuleLimits;
use testkit::packages::modules::{
    branch_tables, exports, function_type, functions, greedy, module, number, ordinary, section,
    types,
};

/// The verdict on `module`.
fn verdict(module: &[u8]) -> Result<(), ModuleError> {
    WasmModules::default().check(&[module]).remove(0).map(drop)
}

/// Whether `module` is refused as too complex, for a reason that mentions `what`.
fn too_complex(module: &[u8], what: &str) -> bool {
    matches!(verdict(module), Err(ModuleError::TooComplex { reason }) if reason.contains(what))
}

#[test]
fn as_many_entries_as_allowed_are_accepted() {
    assert_eq!(verdict(&types(10_000)), Ok(()));
    assert_eq!(verdict(&exports(50_000)), Ok(()));
    assert_eq!(verdict(&greedy(0, 1, 1_000)), Ok(()));
}

#[test]
fn one_entry_more_is_refused_before_any_is_read() {
    let most = ModuleLimits::TYPES + 1;
    assert!(too_complex(
        &module(&[section(1, &number(10_001))]),
        &format!("it has {most} types, and at most 10000 are allowed")
    ));
    let imports = module(&[section(2, &number(1_001))]);
    assert!(too_complex(
        &imports,
        "it has 1001 imports, and at most 1000 are allowed"
    ));
    for (id, what) in [
        (3, "functions"),
        (4, "tables"),
        (5, "memories"),
        (6, "globals"),
        (7, "exports"),
        (9, "elements"),
        (11, "data segments"),
    ] {
        let many = module(&[section(id, &number(50_001))]);
        assert!(too_complex(&many, &format!("50001 {what}")), "{what}");
    }
}

/// A module of one function with a thousand results, whose checking takes 250 million units of work
/// less 1,000, and `more`: branch tables of 249,999 targets together, the instruction before, and the
/// end. One table may have at most 131,072 targets.
fn work(more: &[u8]) -> Vec<u8> {
    let table = |targets| [vec![0x0e], number(targets - 1), vec![0; targets]].concat();
    let code = [vec![0], table(124_999), table(125_000), more.to_vec()].concat();
    functions(&[function_type(0, 1_000)], &[code])
}

#[test]
fn as_much_work_as_allowed_is_accepted_and_no_more() {
    let nothing = vec![0x01; 998];
    assert_eq!(verdict(&work(&nothing)), Ok(()));
    assert!(too_complex(
        &work(&[nothing, vec![0x01]].concat()),
        "branches"
    ));
}

#[test]
fn what_is_expensive_is_counted_as_such() {
    // Each is repeated often enough for the limit at 1,000 units, and far from often enough at 1.
    for (what, code) in [
        ("block", [0x02, 0x40, 0x0b].as_slice()),
        ("loop", &[0x03, 0x40, 0x0b]),
        ("if", &[0x41, 0, 0x04, 0x40, 0x0b]),
        ("else", &[0x41, 0, 0x04, 0x40, 0x05, 0x0b]),
        ("br", &[0x0c, 0]),
        ("br_if", &[0x0d, 0]),
        ("return", &[0x0f]),
        ("call", &[0x10, 0]),
        ("call_indirect", &[0x11, 0, 0]),
    ] {
        let body = [vec![0], code.repeat(250_001)].concat();
        let module = functions(&[function_type(0, 1_000)], &[body]);
        assert!(too_complex(&module, "branches"), "{what}");
    }
    assert!(too_complex(&branch_tables(26, 10_000, 1_000), "branches"));
}

#[test]
fn counting_changes_no_verdict() {
    // Enough code, with a type of enough values, to be counted; hardly any of it is expensive.
    let cheap = |end: &[u8]| {
        let body = [[0x41, 0, 0x1a].repeat(90_000), end.to_vec()].concat();
        functions(&[function_type(0, 0), function_type(1_000, 0)], &[body])
    };
    assert_eq!(verdict(&cheap(&[])), Ok(()));
    let error = verdict(&cheap(&[0xff]));
    assert!(
        matches!(error, Err(ModuleError::Invalid { .. })),
        "{error:?}"
    );
    let error = verdict(&cheap(&[0x1a]));
    assert!(
        matches!(error, Err(ModuleError::Invalid { .. })),
        "{error:?}"
    );
}

#[test]
fn results_are_in_the_order_of_the_modules() {
    let (good, bad) = (ordinary(50_000), b"bad".to_vec());
    let modules: Vec<&[u8]> = (0..11)
        .map(|index| {
            if index % 3 == 1 {
                bad.as_slice()
            } else {
                &good
            }
        })
        .collect();
    let results = WasmModules::default().check(&modules);
    let refused: Vec<bool> = results.iter().map(Result::is_err).collect();
    let expected: Vec<bool> = (0..11).map(|index| index % 3 == 1).collect();
    assert_eq!(refused, expected);
}

#[test]
fn a_check_after_another_gives_the_same_verdict() {
    let modules = WasmModules::default();
    let bad = functions(&[function_type(0, 0)], &[vec![0x41, 0, 0x41, 0]]);
    let good = ordinary(50_000);
    for _ in 0..3 {
        let verdicts = [&bad, &good].map(|module| modules.check(&[module]));
        assert!(matches!(&verdicts, [bad, good] if bad[0].is_err() && good[0].is_ok()));
    }
    assert_eq!(format!("{modules:?}"), "WasmModules { .. }");
}
