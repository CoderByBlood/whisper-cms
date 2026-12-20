//! The conformance suite of the `ModuleReader` port.

use application::extensions::{ModuleError, ModuleReader};

use super::verdict;

/// Modules for [`check`].
#[derive(Debug)]
pub struct Samples<'a> {
    /// A valid module of WebAssembly 2.0.
    pub valid: &'a [u8],
    /// A component.
    pub component: &'a [u8],
    /// Something that is no valid module.
    pub invalid: &'a [u8],
    /// A valid module beyond a limit.
    pub complex: &'a [u8],
}

/// Checks through the port only that each of `samples` gives its own result, alone and with the
/// others, in their order, and the same again.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(reader: &impl ModuleReader, samples: &Samples<'_>) -> Result<(), String> {
    let one = |module| reader.check(&[module]);
    let all = [
        samples.complex,
        samples.valid,
        samples.component,
        samples.invalid,
        samples.valid,
    ];
    let together = reader.check(&all);
    let alone: Vec<_> = all.iter().flat_map(|module| one(module)).collect();
    verdict(
        "ModuleReader",
        [
            (one(samples.valid) == [Ok(())], "a valid module must pass"),
            (
                one(samples.component) == [Err(ModuleError::Component)],
                "a component must be refused as one",
            ),
            (
                matches!(
                    one(samples.invalid).as_slice(),
                    [Err(ModuleError::Invalid { .. })]
                ),
                "a module that is not valid must be refused as invalid",
            ),
            (
                matches!(
                    one(samples.complex).as_slice(),
                    [Err(ModuleError::TooComplex { .. })]
                ),
                "a module beyond a limit must be refused as too complex",
            ),
            (
                together == alone,
                "there must be one result for each module, in their order, whatever it is checked with",
            ),
            (
                reader.check(&all) == together,
                "checking again must give the same results",
            ),
            (
                reader.check(&[]).is_empty(),
                "no modules must give no results",
            ),
        ],
    )
}
