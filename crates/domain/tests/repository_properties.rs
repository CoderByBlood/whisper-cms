//! Property tests for `RepositoryPath` (specs/007-git-repository-access/data-model.md
//! `RepositoryPath`): every accepted path is a plain relative path, and paths built from
//! forbidden parts are always refused.

use domain::repository::RepositoryPath;
use proptest::prelude::*;

/// Whether `component` is one that must never be accepted.
fn forbidden(component: &str) -> bool {
    let lower = component.to_lowercase();
    component.is_empty()
        || component == "."
        || component == ".."
        || lower == ".git"
        || lower == "git~1"
        || component.ends_with('.')
        || component.ends_with(' ')
        || component
            .chars()
            .any(|c| c == '\\' || c == ':' || c.is_control())
}

proptest! {
    #[test]
    fn accepted_paths_have_only_plain_components(text in "[a-zA-Z0-9 ._~:/\\\\\\x00\\n-]{0,40}") {
        if let Ok(path) = RepositoryPath::new(text.clone()) {
            prop_assert_eq!(path.as_str(), text.as_str());
            prop_assert!(!text.starts_with('/'));
            for component in path.components() {
                prop_assert!(!forbidden(component), "{:?} in {:?}", component, text);
            }
        }
    }

    #[test]
    fn a_forbidden_component_anywhere_is_refused(
        before in "[a-z]{1,8}(/[a-z]{1,8}){0,3}",
        after in "[a-z]{1,8}(/[a-z]{1,8}){0,3}",
        bad in prop::sample::select(vec![
            "", ".", "..", ".git", ".GIT", "Git~1", "x.", "x ", "a\\b", "a:b", "a\u{0}b", "a\nb",
        ]),
    ) {
        for text in [
            format!("{before}/{bad}/{after}"),
            format!("{bad}/{after}"),
            format!("{before}/{bad}"),
            format!("/{before}"),
        ] {
            prop_assert!(RepositoryPath::new(text.clone()).is_err(), "{:?}", text);
        }
    }
}
