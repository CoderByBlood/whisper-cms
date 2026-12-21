//! The host interface: what a module may import, and what the host calls in it
//! (specs/021-extension-sandbox-host/contracts/host-interface.md).

use std::collections::BTreeSet;
use std::fmt;

use super::{Capability, HostCall, HostInterface, Requests};

/// What an import or an export of a module is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    /// A function, with its type as [`signature`](HostFunction::signature) writes it.
    Function(String),
    /// A memory.
    Memory,
    /// A table or a global value, which the host interface has nowhere.
    Other,
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Function(signature) => write!(f, "a function {signature}"),
            Self::Memory => f.write_str("a memory"),
            Self::Other => f.write_str("a table or a global value"),
        }
    }
}

/// Something that a module wants from outside.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Import {
    /// The module it is to come from.
    pub module: String,
    /// Its name there.
    pub name: String,
    /// What it is to be.
    pub item: Item,
}

/// What of a module matters to the host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleShape {
    /// Everything it imports.
    pub imports: Vec<Import>,
    /// What it exports under the name `memory`, and under names that begin with
    /// [`HostInterface::ENTRY_PREFIX`].
    pub exports: Vec<(String, Item)>,
}

impl ModuleShape {
    /// The most imports that a module may have.
    pub const IMPORTS: usize = 1_000;
}

/// A function that extensions can call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostFunction {
    /// Which call it is.
    pub call: HostCall,
    /// The module that it is imported from.
    pub module: &'static str,
    /// The capability that it takes, if any. One without is allowed only in some phases.
    pub capability: Option<Capability>,
    /// Its name.
    pub name: &'static str,
    /// Its type, such as `(i32, i32) -> (i32)`.
    pub signature: &'static str,
}

/// When the host calls an extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryPoint {
    /// Once for each start of a server, before it listens.
    Start,
    /// For each event that the extension subscribes to (specs/022-event-bus-phases research R4).
    Event,
}

impl EntryPoint {
    /// Every entry point there is.
    pub const ALL: &'static [Self] = &[Self::Start, Self::Event];

    /// The name of the function that the module exports for it.
    #[must_use]
    pub const fn export(self) -> &'static str {
        match self {
            Self::Start => "whispercms_start",
            Self::Event => "whispercms_event",
        }
    }

    /// The type of that function.
    #[must_use]
    pub const fn signature(self) -> &'static str {
        match self {
            Self::Start => "() -> ()",
            Self::Event => "(i32, i32) -> ()",
        }
    }

    /// The name in metrics and spans.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Event => "event",
        }
    }
}

/// How a module does not fit the host interface.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Misuse {
    /// It imports something that the host does not have.
    UnknownImport {
        /// The module it is to come from.
        module: String,
        /// Its name there.
        name: String,
    },
    /// It exports something under a name kept for entry points, and the host knows none of it.
    UnknownEntryPoint {
        /// The name.
        name: String,
    },
    /// An import or an entry point has another type.
    WrongType {
        /// Its name.
        name: String,
        /// What it has to be.
        expected: String,
        /// What it is.
        found: String,
    },
    /// It imports what takes a capability that its manifest does not request.
    NotRequested {
        /// The capability.
        capability: Capability,
    },
    /// It calls functions that read its memory, and exports no memory under the name `memory`.
    NoMemory,
}

impl HostInterface {
    /// The functions that extensions can call. Each reads or writes the memory that the module
    /// exports as [`Self::MEMORY`].
    pub const FUNCTIONS: &'static [HostFunction] = &[
        HostFunction {
            call: HostCall::LogWrite,
            module: "whispercms:log",
            capability: Some(Capability::Log),
            name: "write",
            signature: "(i32, i32, i32) -> (i32)",
        },
        HostFunction {
            call: HostCall::EventsRead,
            module: "whispercms:events",
            capability: None,
            name: "read",
            signature: "(i32, i32) -> (i32)",
        },
    ];

    /// The name under which a module exports its memory.
    pub const MEMORY: &'static str = "memory";

    /// How the names of exports begin that only the host gives a meaning.
    pub const ENTRY_PREFIX: &'static str = "whispercms_";

    /// Every way in which a module of `shape`, whose manifest requests `requests`, does not fit this
    /// version of the host interface, each once. A module with none uses nothing that it does not
    /// request.
    #[must_use]
    pub fn misuses(shape: &ModuleShape, requests: &Requests) -> BTreeSet<Misuse> {
        let imports = shape.imports.iter().flat_map(|import| {
            let known = Self::FUNCTIONS.iter().find(|function| {
                (function.module, function.name) == (import.module.as_str(), import.name.as_str())
            });
            let Some(function) = known else {
                return vec![Misuse::UnknownImport {
                    module: import.module.clone(),
                    name: import.name.clone(),
                }];
            };
            let unrequested = function
                .capability
                .filter(|capability| !requests.contains_key(capability))
                .map(|capability| Misuse::NotRequested { capability });
            let name = format!("{}.{}", import.module, import.name);
            wrong_type(&name, function.signature, &import.item)
                .into_iter()
                .chain(unrequested)
                .collect()
        });
        let exports = shape
            .exports
            .iter()
            .filter(|(name, _)| name != Self::MEMORY)
            .filter_map(|(name, item)| {
                let known = EntryPoint::ALL.iter().find(|entry| entry.export() == name);
                known.map_or_else(
                    || Some(Misuse::UnknownEntryPoint { name: name.clone() }),
                    |entry| wrong_type(name, entry.signature(), item),
                )
            });
        let memory = (Self::MEMORY.to_owned(), Item::Memory);
        let no_memory = !shape.imports.is_empty() && !shape.exports.contains(&memory);
        imports
            .chain(exports)
            .chain(no_memory.then_some(Misuse::NoMemory))
            .collect()
    }
}

/// The misuse that `item`, called `name`, is no function of type `signature`.
fn wrong_type(name: &str, signature: &str, item: &Item) -> Option<Misuse> {
    let expected = Item::Function(signature.to_owned());
    (*item != expected).then(|| Misuse::WrongType {
        name: name.to_owned(),
        expected: expected.to_string(),
        found: item.to_string(),
    })
}
