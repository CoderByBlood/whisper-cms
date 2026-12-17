//! The site repository: its ports, its errors, and the use cases that open, clone, pull, check,
//! and read it (Principle X; specs/007-git-repository-access).
//!
//! The Git library sits behind [`SiteRepositories`] and [`SiteRepository`], which `adapter-git`
//! implements. Every decision about what is accepted (which branches move, which paths may be
//! read, how much) is made here, so it is the same whatever the adapter. Remote credentials reach
//! the adapter only through [`RemoteCredentials`], read from the secrets store when a remote asks
//! for them, so no adapter but the binaries' depends on the secrets adapter.

mod credentials;
mod decide;
mod error;
mod ports;
mod use_cases;

pub use credentials::SecretCredentials;
pub use decide::decide;
pub use error::{GitError, TreeReadError};
pub use ports::{BranchMove, RemoteCredentials, SiteRepositories, SiteRepository};
pub use use_cases::{
    READ_LIMIT, check_integrity, environment_head, list_environment, open_or_clone, pull,
    read_environment,
};
