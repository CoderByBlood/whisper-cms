//! The Git adapter: creating site repositories with `gix`, isolated from any user or system Git
//! configuration (research R8). Feature 07 adds reading.

use std::path::Path;

use application::configuration::{InitializeError, RepositoryInitializer};

/// Creates site repositories with `gix`.
#[derive(Clone, Copy, Debug, Default)]
pub struct GixRepositories;

impl RepositoryInitializer for GixRepositories {
    fn initialize(&self, path: &Path) -> Result<(), InitializeError> {
        let options = gix::create::Options {
            destination_must_be_empty: Some(true),
            ..gix::create::Options::default()
        };
        gix::ThreadSafeRepository::init_opts(
            path,
            gix::create::Kind::WithWorktree,
            options,
            gix::open::Options::isolated(),
        )
        .map(drop)
        .map_err(|e| InitializeError {
            path: path.to_path_buf(),
            reason: e.to_string(),
        })
    }
}
