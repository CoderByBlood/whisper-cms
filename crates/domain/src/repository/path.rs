//! Paths inside a commit's tree.

use std::fmt;

use crate::configuration::InvalidValue;

/// A plain relative path inside a commit's tree, such as `content/posts/hello.md`
/// (data-model.md `RepositoryPath`): at most 4,096 bytes of components separated by `/`. No
/// component is empty, `.`, or `..`; none contains `\`, `:`, or a control character; none ends
/// with `.` or a space; and none is `.git` in any case, or `git~1`, which Windows reads as
/// `.git`. So a path can never leave the repository, reach its `.git` directory, or mean
/// different files on different platforms. [`RepositoryPath::root`] is the top of the tree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepositoryPath(String);

impl RepositoryPath {
    /// The most bytes a path may have.
    pub const MAX: usize = 4096;

    /// Checks a path.
    ///
    /// ```
    /// use domain::repository::RepositoryPath;
    ///
    /// assert!(RepositoryPath::new("content/post.md").is_ok());
    /// assert!(RepositoryPath::new("../secrets").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::RepositoryPath`]
    /// naming the rule broken.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Self::checked(value.into())
    }

    /// The checks of [`RepositoryPath::new`], kept out of the generic function.
    fn checked(value: String) -> Result<Self, InvalidValue> {
        if value.is_empty() {
            Err(InvalidValue::Empty)
        } else if value.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: value.len(),
            })
        } else if value.starts_with('/') {
            Err(refused("must be relative, not start with `/`"))
        } else {
            value
                .split('/')
                .try_for_each(component)
                .map(|()| Self(value))
        }
    }

    /// The top of the tree.
    #[must_use]
    pub const fn root() -> Self {
        Self(String::new())
    }

    /// Whether this is the top of the tree.
    #[must_use]
    pub const fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// The path of `name` inside this one.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] for an empty name, and [`InvalidValue::RepositoryPath`] for a name
    /// that is not one valid component.
    pub fn join(&self, name: &str) -> Result<Self, InvalidValue> {
        if name.is_empty() {
            Err(InvalidValue::Empty)
        } else if name.contains('/') {
            Err(refused("must be a single name, without `/`"))
        } else if self.is_root() {
            Self::new(name)
        } else {
            Self::new(format!("{}/{name}", self.0))
        }
    }

    /// The path's components, from the top; none for the root.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|part| !part.is_empty())
    }

    /// The last component; `None` for the root.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.components().last()
    }

    /// The path; empty for the root.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RepositoryPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The error for a broken rule.
const fn refused(reason: &'static str) -> InvalidValue {
    InvalidValue::RepositoryPath { reason }
}

/// Checks one component.
fn component(part: &str) -> Result<(), InvalidValue> {
    let lower = part.to_ascii_lowercase();
    if part.is_empty() {
        Err(refused(
            "must not have an empty component (`//` or a trailing `/`)",
        ))
    } else if part == "." || part == ".." {
        Err(refused("must not have a `.` or `..` component"))
    } else if part.contains('\\') {
        Err(refused("must not contain `\\`"))
    } else if part.contains('\0') {
        Err(refused("must not contain NUL"))
    } else if part.contains(':') {
        Err(refused("must not contain `:`"))
    } else if part.chars().any(char::is_control) {
        Err(refused("must not contain control characters"))
    } else if part.ends_with(['.', ' ']) {
        Err(refused(
            "must not have a component that ends with `.` or a space",
        ))
    } else if lower == ".git" || lower == "git~1" {
        Err(refused("must not have a `.git` component"))
    } else {
        Ok(())
    }
}
