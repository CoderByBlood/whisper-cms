//! The WebAssembly adapter: implements the `ModuleReader` port with `wasmparser`. It says whether a
//! module is valid WebAssembly 2.0 and within the limits, and what it imports and exports, and never
//! runs one (specs/020-extension-packages/research.md R6, R7, R18;
//! specs/021-extension-sandbox-host/research.md R2).
//!
//! It is pure Rust and builds for every server and admin client platform.

mod shape;
mod work;

use std::fmt;
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;

use application::extensions::{ModuleError, ModuleReader};
use domain::extension::{ModuleLimits, ModuleShape};
use wasmparser::{
    BinaryReaderError, FuncValidatorAllocations, Parser, Payload, ValidPayload, Validator,
    WasmFeatures,
};

use work::{Arity, too_much_work};

/// The proposals that became part of WebAssembly 2.0, and no later ones; and no vector instructions,
/// which the sandbox does not run.
const FEATURES: WasmFeatures = WasmFeatures::WASM2.difference(WasmFeatures::SIMD);

/// Checks modules with `wasmparser`.
///
/// It keeps the memory that following a function's values takes, at most
/// [`ModuleLimits::AT_ONCE`] times, and uses it for the next module: some systems keep what a
/// program gives back for a while, so that new memory for each module would add up. It is given back
/// when this is dropped.
#[derive(Default)]
pub struct WasmModules {
    spare: Mutex<Vec<FuncValidatorAllocations>>,
}

impl fmt::Debug for WasmModules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WasmModules").finish_non_exhaustive()
    }
}

impl WasmModules {
    /// Checks one module, with memory of an earlier check if there is any.
    fn check_one(&self, module: &[u8]) -> Result<ModuleShape, ModuleError> {
        let spare = || self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        let mut memory = spare().pop().unwrap_or_default();
        let result = check(module, &mut memory);
        spare().push(memory);
        result
    }
}

impl ModuleReader for WasmModules {
    fn check(&self, modules: &[&[u8]]) -> Vec<Result<ModuleShape, ModuleError>> {
        if let [module] = modules {
            return vec![self.check_one(module)];
        }
        let threads = ModuleLimits::AT_ONCE.min(modules.len());
        let (sender, results) = mpsc::channel();
        thread::scope(|scope| {
            for first in 0..threads {
                let sender = sender.clone();
                scope.spawn(move || {
                    let own = modules.iter().enumerate().skip(first).step_by(threads);
                    for (index, module) in own {
                        // The receiver is there until all have ended.
                        let _ = sender.send((index, self.check_one(module)));
                    }
                });
            }
        });
        drop(sender);
        let mut checked: Vec<_> = results.into_iter().collect();
        checked.sort_by_key(|(index, _)| *index);
        checked.into_iter().map(|(_, result)| result).collect()
    }
}

/// Checks one module. Everything that bounds the time and memory of the check is looked at before
/// the part of the module that it is about is read. `memory` is used, and left for the next.
fn check(module: &[u8], memory: &mut FuncValidatorAllocations) -> Result<ModuleShape, ModuleError> {
    // The magic number, a version of two bytes, and what it is: 0 for a module, 1 for a component.
    if module.starts_with(b"\0asm") && module.get(6..8) == Some(&[1, 0]) {
        return Err(ModuleError::Component);
    }
    let mut parser = Parser::new(0);
    parser.set_features(FEATURES);
    let mut validator = Validator::new_with_features(FEATURES);
    let mut arity = Arity::default();
    let mut functions = Vec::new();
    let mut shape = ModuleShape::default();
    for payload in parser.parse_all(module) {
        let payload = payload.map_err(invalid)?;
        within_limits(&payload)?;
        if let Payload::TypeSection(section) = &payload {
            arity = Arity::of(section, module)?;
        }
        if let ValidPayload::Func(function, body) = validator.payload(&payload).map_err(invalid)? {
            functions.push((function, body));
        }
        shape::read(&mut shape, payload, &validator)?;
    }
    if too_much_work(arity, functions.iter().map(|(_, body)| body)) {
        return Err(ModuleError::TooComplex {
            reason: "its code has too many branches, calls, and blocks for the number of values \
                     that its types have"
                .to_owned(),
        });
    }
    functions
        .into_iter()
        .try_for_each(|(function, body)| {
            let mut validator = function.into_validator(std::mem::take(memory));
            let result = validator.validate(&body);
            *memory = validator.into_allocations();
            result
        })
        .map_err(invalid)
        .map(|()| shape)
}

/// The most imports.
#[expect(clippy::cast_possible_truncation, reason = "it is 1,000")]
const IMPORTS: u32 = ModuleShape::IMPORTS as u32;

/// Refuses a section with more entries than the limits allow, by the number at its start.
fn within_limits(payload: &Payload<'_>) -> Result<(), ModuleError> {
    let (count, most, what) = match payload {
        Payload::TypeSection(section) => (section.count(), ModuleLimits::TYPES, "types"),
        Payload::ImportSection(section) => (section.count(), IMPORTS, "imports"),
        Payload::FunctionSection(section) => (section.count(), ModuleLimits::ITEMS, "functions"),
        Payload::TableSection(section) => (section.count(), ModuleLimits::ITEMS, "tables"),
        Payload::MemorySection(section) => (section.count(), ModuleLimits::ITEMS, "memories"),
        Payload::GlobalSection(section) => (section.count(), ModuleLimits::ITEMS, "globals"),
        Payload::ExportSection(section) => (section.count(), ModuleLimits::ITEMS, "exports"),
        Payload::ElementSection(section) => (section.count(), ModuleLimits::ITEMS, "elements"),
        Payload::DataSection(section) => (section.count(), ModuleLimits::ITEMS, "data segments"),
        // The number of bodies has to be that of the functions, and the count of data segments is
        // compared with theirs. Nothing else is accepted, or has a number.
        _ => return Ok(()),
    };
    if count > most {
        return Err(ModuleError::TooComplex {
            reason: format!("it has {count} {what}, and at most {most} are allowed"),
        });
    }
    Ok(())
}

/// `error` as the port gives it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "used as a function of `map_err`, which gives the error away"
)]
fn invalid(error: BinaryReaderError) -> ModuleError {
    ModuleError::Invalid {
        offset: error.offset(),
        // Some messages have line breaks.
        reason: error
            .message()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    }
}
