//! Real Git repositories for tests (specs/007-git-repository-access/research.md R11): fixtures
//! built with the `git` program, and a loopback HTTPS server that serves them with Git's own
//! smart-HTTP backend.
//!
//! Every `git` run is isolated from the user's and the system's Git configuration and uses a
//! fixed identity, so a fixture is the same on every machine.

mod fixture;
mod https;
mod signer;

pub use fixture::Git;
pub use https::{HttpsServer, Pace, TOKEN_USER};
pub use signer::Signer;
