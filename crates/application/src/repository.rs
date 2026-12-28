//! The site repository: its ports, its errors, and the use cases that open, clone, pull, check,
//! verify the signers of its commits, and read it (Principles IX and X; specs/007-git-repository-access
//! and specs/008-commit-signer-verification).
//!
//! The Git library sits behind [`SiteRepositories`] and [`SiteRepository`], which `adapter-git`
//! implements. Every decision about what is accepted (which branches move, which paths may be
//! read, how much) is made here, so it is the same whatever the adapter. Remote credentials reach
//! the adapter only through [`RemoteCredentials`], read from the secrets store when a remote asks
//! for them, so no adapter but the binaries' depends on the secrets adapter.

mod credentials;
mod decide;
mod error;
mod judge;
mod ports;
mod pull;
mod use_cases;
mod verify;

pub use credentials::SecretCredentials;
pub use decide::decide;
pub use error::{GitError, TreeReadError};
pub use judge::{Evidence, judge};
pub use ports::{
    Beginning, BranchMove, ChangedPath, CommitRecord, RemoteCredentials, SignatureError,
    SignatureVerifier, SignedContent, SiteRepositories, SiteRepository, WorkingFiles,
};
pub use pull::{Adopted, Fetched, adopt, ahead, fetch, pull, verify_branches, verify_environments};
pub use use_cases::{
    READ_LIMIT, check_integrity, environment_head, list_environment, open_or_clone,
    read_environment,
};
pub use verify::{Chain, Stop, Verification, verify_commits};
