//! The names of templates.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::extension::PackagePath;

/// The name of a template: its path below `templates/` without `.html`, such as
/// `partials/post-summary`. The file `templates/<name>.html` is a valid package path, so a name has
/// the letters A to Z, digits, `.`, `-`, and `_`, and at most seven parts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TemplateName(String);

/// The folder of templates, and the ending of their files.
const FOLDER: &str = "templates/";
const ENDING: &str = ".html";

impl TemplateName {
    /// Checks a name.
    ///
    /// ```
    /// use domain::template::TemplateName;
    ///
    /// assert_eq!(TemplateName::new("partials/summary")?.as_str(), "partials/summary");
    /// assert!(TemplateName::new("../secrets").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`PackagePath::new`] for `templates/<name>.html`.
    pub fn new(name: &str) -> Result<Self, InvalidValue> {
        PackagePath::new(&format!("{FOLDER}{name}{ENDING}")).map(|_| Self(name.to_owned()))
    }

    /// The name of the template in the file at `path`; `None` for a file that is not in `templates/`
    /// or whose name does not end in `.html`.
    #[must_use]
    pub fn of(path: &PackagePath) -> Option<Self> {
        path.as_str()
            .strip_prefix(FOLDER)
            .and_then(|rest| rest.strip_suffix(ENDING))
            .map(|name| Self(name.to_owned()))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path of its file in a package.
    #[must_use]
    pub fn file(&self) -> String {
        format!("{FOLDER}{}{ENDING}", self.0)
    }
}

impl fmt::Display for TemplateName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
