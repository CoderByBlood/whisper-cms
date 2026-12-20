//! What a module imports, and what of its exports matters to the host
//! (specs/021-extension-sandbox-host/data-model.md `ModuleShape`).

use application::extensions::ModuleError;
use domain::extension::{HostInterface, Import, InvocationLimits, Item, ModuleShape};
use wasmparser::types::{EntityType, TypesRef};
use wasmparser::{FuncType, Payload, ValType, Validator};

/// The most parameters, and the most results, that the type of a function is shown with. What the
/// host knows has fewer.
const SHOWN: usize = 16;

/// Adds to `shape` what `payload` says, which `validator` has just accepted. Refuses what the
/// sandbox does not run.
pub fn read(
    shape: &mut ModuleShape,
    payload: Payload<'_>,
    validator: &Validator,
) -> Result<(), ModuleError> {
    let types = validator.types(0);
    let types = types.as_ref();
    match payload {
        Payload::StartSection { .. } => Err(ModuleError::StartSection),
        Payload::MemorySection(section) => {
            // There is one at most.
            let memories = section.into_iter().flatten();
            let pages = memories.map(|memory| memory.initial).max().unwrap_or(0);
            let most = InvocationLimits::STANDARD.memory >> 16;
            if usize::try_from(pages).is_ok_and(|pages| pages <= most) {
                Ok(())
            } else {
                Err(ModuleError::MemoryTooLarge { pages })
            }
        }
        Payload::ImportSection(section) => {
            let imports = section.into_iter().flatten().map(|import| Import {
                module: import.module.to_owned(),
                name: import.name.to_owned(),
                item: item(types, |types| types.entity_type_from_import(&import)),
            });
            shape.imports.extend(imports);
            Ok(())
        }
        Payload::ExportSection(section) => {
            let exports = section
                .into_iter()
                .flatten()
                .filter(|export| {
                    export.name == HostInterface::MEMORY
                        || export.name.starts_with(HostInterface::ENTRY_PREFIX)
                })
                .map(|export| {
                    let item = item(types, |types| types.entity_type_from_export(&export));
                    (export.name.to_owned(), item)
                });
            shape.exports.extend(exports);
            Ok(())
        }
        _ => Ok(()),
    }
}

/// What `find` finds among `types`.
fn item(
    types: Option<&TypesRef<'_>>,
    find: impl FnOnce(&TypesRef<'_>) -> Option<EntityType>,
) -> Item {
    let found = types.and_then(|types| {
        find(types).map(|entity| match entity {
            EntityType::Func(id) => Item::Function(signature(types[id].unwrap_func())),
            EntityType::Memory(_) => Item::Memory,
            _ => Item::Other,
        })
    });
    found.unwrap_or(Item::Other)
}

/// The type of a function, such as `(i32, i32) -> (i32)`.
fn signature(function: &FuncType) -> String {
    let shown = |values: &[ValType]| {
        let more = (values.len() > SHOWN).then(|| "…".to_owned());
        let values = values.iter().take(SHOWN).map(ToString::to_string);
        values.chain(more).collect::<Vec<_>>().join(", ")
    };
    format!(
        "({}) -> ({})",
        shown(function.params()),
        shown(function.results())
    )
}
