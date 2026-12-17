//! The conformance suite of the `RepositoryInitializer` port.

use std::path::Path;

use application::configuration::RepositoryInitializer;

use super::verdict;

/// Checks through the port only that creating a repository at a new path under `root` succeeds,
/// and that creating one at the same path again fails with an error naming that path.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(repositories: &impl RepositoryInitializer, root: &Path) -> Result<(), String> {
    let path = root.join("conformance-repository");
    let created = repositories.initialize(&path).is_ok();
    let refused = repositories.initialize(&path).map_err(|e| e.path) == Err(path.clone());
    verdict(
        "RepositoryInitializer",
        [
            (created, "creating a repository at a new path must succeed"),
            (
                refused,
                "creating a repository where one exists must fail with an error naming the path",
            ),
        ],
    )
}
