//! Extension packages as checked values: the names of their files, the list that is signed, the
//! manifest, and the versions that decide whether an extension can run
//! (specs/020-extension-packages/data-model.md); and the rules for running them: capabilities, the
//! host interface, limits, and quarantine (specs/021-extension-sandbox-host/data-model.md); and the
//! events, phases, and budgets of requests (specs/022-event-bus-phases/data-model.md); and the
//! projects that plugins are built from, and the tests of plugins (specs/024-extension-sdk/data-model.md).

mod access;
mod capability;
mod events;
mod health;
mod interface;
mod limits;
mod list;
mod manifest;
mod order;
mod path;
mod phase;
pub mod project;
pub mod starter;
mod templates;
pub mod trial;
mod version;
mod voice;

pub use access::Access;
pub use capability::{Capability, Need, Requests};
pub use events::{
    Event, EventLimits, EventName, REQUEST_HEADERS, RESPONSE_HEADERS, Subscriber, Subscriptions,
};
pub use health::{Admission, Health, QuarantineChange};
pub use interface::{EntryPoint, HostFunction, Import, Item, Misuse, ModuleShape};
pub use limits::{Ending, InvocationLimits};
pub use list::{Digest, FileList, FileListError, PackageFingerprint};
pub use manifest::{ExtensionKind, HomePage, Manifest, Parent, ShownText, installed_at};
pub use order::PluginOrder;
pub use path::{FileRole, PackagePath};
pub use phase::{HostCall, Phase, RequestBudget};
pub use templates::Templates;
pub use version::{ExtensionVersion, HostInterface, HostRequirement, Incompatible, VersionRange};
pub use voice::{Allowance, Voice, Warning};

/// The folder of the site repository that holds the installed packages.
pub const EXTENSIONS_DIRECTORY: &str = "extensions";

/// The schema version of manifests that this release reads.
pub const MANIFEST_SCHEMA: u32 = 1;

/// The most that a package may hold. Sizes are in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackageLimits;

impl PackageLimits {
    /// The size of the module.
    pub const MODULE: u64 = 16 << 20;
    /// The size of any other file.
    pub const FILE: u64 = 8 << 20;
    /// The size of the manifest.
    pub const MANIFEST: u64 = 256 << 10;
    /// The size of the signature.
    pub const SIGNATURE: u64 = 16 << 10;
    /// The size of all files together, without the list and the signature.
    pub const PACKAGE: u64 = 64 << 20;
    /// How many files there may be, without the list and the signature, and how many folders.
    pub const FILES: usize = 2_000;
    /// The most files, and folders, that all installed packages may have together.
    pub const INSTALLED: usize = 50 * Self::FILES;
}

/// The most that a module may hold and the work that checking one may take. Every limit is counted,
/// never timed, so that every machine decides alike (research R7, R18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleLimits;

impl ModuleLimits {
    /// How many types there may be.
    pub const TYPES: u32 = 10_000;
    /// How many entries any other section may have.
    pub const ITEMS: u32 = 50_000;
    /// The units of work that checking a module may take.
    pub const WORK: u64 = 250_000_000;
    /// The bytes of modules that are checked together, unless it is a single larger one.
    pub const TOGETHER: usize = 4 << 20;
    /// How many modules are checked at the same moment.
    pub const AT_ONCE: usize = 4;
}
