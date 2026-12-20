//! Extension packages: the one check that sealing, installing, and loading share, and the use cases
//! around it (Principle IX; specs/020-extension-packages).
//!
//! Only [`check_package`] and [`check_installed`] make a [`CheckedPackage`], so nothing is installed
//! or loaded that was not checked completely, and its files are had through
//! [`CheckedPackage::read`], which gives only what was checked. No code of an extension runs here.

mod check;
mod commit;
mod contents;
mod install;
mod installed;
mod manifest;
mod ports;
mod seal;

pub use check::{
    CheckError, CheckPorts, CheckedPackage, Operation, Trust, check_package, first_problem,
};
pub use commit::CommitPackages;
pub use install::{InstallError, InstallOutcome, Installation, Installed, install_package};
pub use installed::{InstalledExtensions, RefusedPackage, check_installed};
pub use manifest::{MANIFEST_SCHEMA, RESERVED_MANIFEST_SETTINGS};
pub use ports::{
    Entries, ModuleError, ModuleReader, PackageFiles, PackagePlace, PackageSeal, PlaceError,
};
pub use seal::{SealError, SealOutcome, Sealed, seal_package};
