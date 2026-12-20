//! What checking the code of a module costs, counted and never timed
//! (specs/020-extension-packages/research.md R7).

use application::extensions::ModuleError;
use domain::extension::ModuleLimits;
use wasmparser::{BinaryReader, FunctionBody, Operator, TypeSectionReader};

use crate::invalid;

/// How a function type starts, the only kind of type in WebAssembly 2.0.
const FUNCTION_TYPE: u8 = 0x60;

/// The most values that any type of a module takes or gives, at least 1. A branch, a call, or a
/// block takes at most that many steps to check.
#[derive(Clone, Copy, Debug)]
pub struct Arity(u64);

impl Default for Arity {
    /// The arity of a module without types: a block may still give one value.
    fn default() -> Self {
        Self(1)
    }
}

impl Arity {
    /// The arity of the types in `section` of `module`. Refuses any type that is no function type:
    /// a group of types would be read at once, however many there are, only to be refused then.
    pub fn of(section: &TypeSectionReader<'_>, module: &[u8]) -> Result<Self, ModuleError> {
        let range = section.range();
        let start = usize::try_from(range.start).unwrap_or(usize::MAX);
        let bytes = module.get(start..).unwrap_or_default();
        let mut reader = BinaryReader::new(bytes, range.start);
        let count = reader.read_var_u32().map_err(invalid);
        count.and_then(|_| {
            (0..section.count()).try_fold(Self::default(), |Self(most), _| {
                let offset = reader.original_position();
                let form = reader.read_u8().map_err(invalid)?;
                if form != FUNCTION_TYPE {
                    return Err(ModuleError::Invalid {
                        offset: usize::try_from(offset).unwrap_or(usize::MAX),
                        reason: "a type is not a function type".to_owned(),
                    });
                }
                let mut values = || {
                    // Every type of a value is one byte in WebAssembly 2.0. Any other is refused when
                    // the section is validated.
                    let count = reader.read_var_u32()?;
                    let size = usize::try_from(count).unwrap_or(usize::MAX);
                    reader.read_bytes(size).map(|_| u64::from(count))
                };
                let parameters = values().map_err(invalid)?;
                let results = values().map_err(invalid)?;
                Ok(Self(most.max(parameters).max(results)))
            })
        })
    }
}

/// Whether checking `bodies` takes more work than is allowed. An instruction counts 1; a branch, a
/// call, or a block the `arity`; and a branch table that much for each of its targets. Nothing is
/// counted if not even the worst code of this size could be too much.
pub fn too_much_work<'a, 'm: 'a>(
    Arity(arity): Arity,
    mut bodies: impl Iterator<Item = &'a FunctionBody<'m>> + Clone,
) -> bool {
    let size: u64 = bodies
        .clone()
        .map(|body| body.range().end - body.range().start)
        .sum();
    size.saturating_mul(arity) > ModuleLimits::WORK
        && bodies
            .try_fold(0_u64, |work, body| {
                // What cannot be read ends the count: the validation ends there as well.
                body.get_operators_reader()
                    .into_iter()
                    .flatten()
                    .map_while(Result::ok)
                    .map(|operator| cost(&operator, arity))
                    .try_fold(work, |work, cost| {
                        Some(work.saturating_add(cost)).filter(|work| *work <= ModuleLimits::WORK)
                    })
            })
            .is_none()
}

/// The work of checking `operator`.
fn cost(operator: &Operator<'_>, arity: u64) -> u64 {
    match operator {
        Operator::BrTable { targets } => arity.saturating_mul(u64::from(targets.len()) + 1),
        Operator::Block { .. }
        | Operator::Loop { .. }
        | Operator::If { .. }
        | Operator::Else
        | Operator::Br { .. }
        | Operator::BrIf { .. }
        | Operator::Return
        | Operator::Call { .. }
        | Operator::CallIndirect { .. } => arity,
        _ => 1,
    }
}
