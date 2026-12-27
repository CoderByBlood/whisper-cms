//! The host interface: what a module may import, and what the host calls in it
//! (specs/021-extension-sandbox-host/contracts/host-interface.md).

use std::collections::BTreeSet;
use std::fmt;

use super::{Capability, ExtensionKind, HostCall, HostInterface, Requests};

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
    /// The only kind of extension that may import it, if not every kind may.
    pub only: Option<ExtensionKind>,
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
    /// For each request that one of a theme's routes answers (specs/025-theme-runtime research R1).
    Route,
    /// For each request that one of a plugin's endpoints answers (specs/027-plugin-endpoints
    /// research R1).
    Endpoint,
    /// For each call to a service that was handed over and has ended (specs/028-outbound-network
    /// research R2).
    Outcome,
}

impl EntryPoint {
    /// Every entry point there is.
    pub const ALL: &'static [Self] = &[
        Self::Start,
        Self::Event,
        Self::Route,
        Self::Endpoint,
        Self::Outcome,
    ];

    /// The name of the function that the module exports for it.
    #[must_use]
    pub const fn export(self) -> &'static str {
        match self {
            Self::Start => "whispercms_start",
            Self::Event => "whispercms_event",
            Self::Route => "whispercms_route",
            Self::Endpoint => "whispercms_endpoint",
            Self::Outcome => "whispercms_outcome",
        }
    }

    /// The type of that function.
    #[must_use]
    pub const fn signature(self) -> &'static str {
        match self {
            Self::Start => "() -> ()",
            Self::Event | Self::Route | Self::Endpoint | Self::Outcome => "(i32, i32) -> ()",
        }
    }

    /// The name in metrics and spans.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Event => "event",
            Self::Route => "route",
            Self::Endpoint => "endpoint",
            Self::Outcome => "outcome",
        }
    }

    /// The only kind of extension that may export it, if not every kind may.
    #[must_use]
    pub const fn only(self) -> Option<ExtensionKind> {
        match self {
            Self::Start | Self::Event => None,
            Self::Route => Some(ExtensionKind::Theme),
            Self::Endpoint | Self::Outcome => Some(ExtensionKind::Plugin),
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
    /// It imports or exports what only another kind of extension may.
    NotForKind {
        /// The name of the import or export.
        name: String,
        /// The kind that may.
        only: ExtensionKind,
    },
    /// It is a theme's, and exports no function that answers its routes.
    NoRoute,
}

/// The type of a function that takes an address and a length of the memory.
const COPY: &str = "(i32, i32) -> (i32)";

/// A function by which a theme answers a route: what all of them have in common.
const OF_THEME: HostFunction = HostFunction {
    call: HostCall::ThemeRequest,
    module: "whispercms:theme",
    capability: None,
    only: Some(ExtensionKind::Theme),
    name: "request",
    signature: COPY,
};

/// A function by which an extension asks for published content: what both of them have in common.
const OF_CONTENT: HostFunction = HostFunction {
    call: HostCall::ContentFind,
    module: "whispercms:content",
    capability: Some(Capability::ReadContent),
    only: None,
    name: "find",
    signature: COPY,
};

/// A function by which a plugin proposes: what both of them have in common.
const OF_PLUGIN: HostFunction = HostFunction {
    call: HostCall::ResponsePropose,
    module: "whispercms:response",
    capability: Some(Capability::ProposeResponses),
    only: Some(ExtensionKind::Plugin),
    name: "propose",
    signature: COPY,
};

/// A function by which a plugin answers at an endpoint: what all of them have in common.
const OF_ENDPOINT: HostFunction = HostFunction {
    call: HostCall::EndpointRequest,
    module: "whispercms:endpoint",
    capability: Some(Capability::ServeEndpoints),
    only: Some(ExtensionKind::Plugin),
    name: "request",
    signature: COPY,
};

/// A function by which a plugin calls services: what all of them have in common.
const OF_SERVICES: HostFunction = HostFunction {
    call: HostCall::ServiceCall,
    module: "whispercms:services",
    capability: Some(Capability::CallServices),
    only: Some(ExtensionKind::Plugin),
    name: "call",
    signature: "(i32, i32, i32, i32) -> (i32)",
};

impl HostInterface {
    /// The functions that extensions can call. Each reads or writes the memory that the module
    /// exports as [`Self::MEMORY`].
    pub const FUNCTIONS: &'static [HostFunction] = &[
        HostFunction {
            call: HostCall::LogWrite,
            module: "whispercms:log",
            capability: Some(Capability::Log),
            only: None,
            name: "write",
            signature: "(i32, i32, i32) -> (i32)",
        },
        HostFunction {
            call: HostCall::SettingsRead,
            module: "whispercms:settings",
            capability: Some(Capability::ReadSettings),
            only: None,
            name: "read",
            signature: "(i32, i32, i32, i32) -> (i32)",
        },
        HostFunction {
            call: HostCall::EventsRead,
            module: "whispercms:events",
            capability: None,
            only: None,
            name: "read",
            signature: COPY,
        },
        OF_THEME,
        HostFunction {
            call: HostCall::ThemeFound,
            name: "found",
            ..OF_THEME
        },
        HostFunction {
            call: HostCall::ThemeAsset,
            name: "asset",
            signature: "(i32, i32, i32, i32) -> (i32)",
            ..OF_THEME
        },
        HostFunction {
            call: HostCall::ThemeAnswer,
            name: "answer",
            ..OF_THEME
        },
        OF_CONTENT,
        HostFunction {
            call: HostCall::ContentRead,
            name: "read",
            ..OF_CONTENT
        },
        OF_PLUGIN,
        HostFunction {
            call: HostCall::ScriptPropose,
            module: "whispercms:script",
            capability: Some(Capability::AddScripts),
            ..OF_PLUGIN
        },
        HostFunction {
            call: HostCall::EventsEmit,
            module: "whispercms:plugin-events",
            capability: Some(Capability::EmitEvents),
            name: "emit",
            ..OF_PLUGIN
        },
        OF_ENDPOINT,
        HostFunction {
            call: HostCall::EndpointMessage,
            name: "message",
            ..OF_ENDPOINT
        },
        HostFunction {
            call: HostCall::EndpointAnswer,
            name: "answer",
            signature: "(i32, i32, i32, i32) -> (i32)",
            ..OF_ENDPOINT
        },
        OF_SERVICES,
        HostFunction {
            call: HostCall::ServiceOutcome,
            name: "outcome",
            signature: COPY,
            ..OF_SERVICES
        },
        HostFunction {
            call: HostCall::ServiceContent,
            name: "content",
            signature: COPY,
            ..OF_SERVICES
        },
        HostFunction {
            call: HostCall::ServiceWait,
            module: "whispercms:services-wait",
            capability: Some(Capability::WaitForServices),
            name: "wait",
            ..OF_SERVICES
        },
        HostFunction {
            call: HostCall::SitemapAnswer,
            module: "whispercms:sitemap",
            capability: Some(Capability::GuideCrawlers),
            only: None,
            name: "answer",
            signature: COPY,
        },
    ];

    /// The name under which a module exports its memory.
    pub const MEMORY: &'static str = "memory";

    /// How the names of exports begin that only the host gives a meaning.
    pub const ENTRY_PREFIX: &'static str = "whispercms_";

    /// Every way in which a module of `shape`, whose manifest is of an extension of `kind`, if that
    /// is known, and requests `requests`, does not fit this version of the host interface, each
    /// once. A module with none uses nothing that it does not request.
    #[must_use]
    pub fn misuses(
        shape: &ModuleShape,
        kind: Option<ExtensionKind>,
        requests: &Requests,
    ) -> BTreeSet<Misuse> {
        let foreign = |name: &str, only: Option<ExtensionKind>| {
            only.filter(|only| kind.is_some_and(|kind| kind != *only))
                .map(|only| Misuse::NotForKind {
                    name: name.to_owned(),
                    only,
                })
        };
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
            let name = format!("{}.{}", import.module, import.name);
            if let Some(foreign) = foreign(&name, function.only) {
                return vec![foreign];
            }
            let unrequested = function
                .capability
                .filter(|capability| !requests.contains_key(capability))
                .map(|capability| Misuse::NotRequested { capability });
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
                    |entry| {
                        foreign(name, entry.only())
                            .or_else(|| wrong_type(name, entry.signature(), item))
                    },
                )
            });
        let memory = (Self::MEMORY.to_owned(), Item::Memory);
        let no_memory = !shape.imports.is_empty() && !shape.exports.contains(&memory);
        let route = EntryPoint::Route.export();
        let no_route = kind == Some(ExtensionKind::Theme)
            && !shape.exports.iter().any(|(name, _)| name == route);
        imports
            .chain(exports)
            .chain(no_memory.then_some(Misuse::NoMemory))
            .chain(no_route.then_some(Misuse::NoRoute))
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
