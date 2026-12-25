//! The names of templates.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::extension::PackagePath;

/// The name of a template: its path below `templates/`, without `.html` for HTML, such as
/// `partials/post-summary`, and with `.xml` for XML, such as `feed.xml`. The file is a valid package
/// path, so a name has the letters A to Z, digits, `.`, `-`, and `_`, and at most seven parts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TemplateName(String);

/// The folder of templates, and the endings of their files.
const FOLDER: &str = "templates/";
const HTML: &str = ".html";
const XML: &str = ".xml";

impl TemplateName {
    /// Checks a name.
    ///
    /// ```
    /// use domain::template::TemplateName;
    ///
    /// assert_eq!(TemplateName::new("partials/summary")?.file(), "templates/partials/summary.html");
    /// assert_eq!(TemplateName::new("feed.xml")?.file(), "templates/feed.xml");
    /// assert!(TemplateName::new("../secrets").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`PackagePath::new`] for the file of the name.
    pub fn new(name: &str) -> Result<Self, InvalidValue> {
        let name = Self(name.to_owned());
        PackagePath::new(&name.file()).map(|_| name)
    }

    /// The name of the template in the file at `path`; `None` for a file that is not in `templates/`
    /// or whose name ends neither in `.html` nor in `.xml`, or in `.xml.html`, which would have the
    /// name of an XML template.
    #[must_use]
    pub fn of(path: &PackagePath) -> Option<Self> {
        let rest = path.as_str().strip_prefix(FOLDER)?;
        let html = rest.strip_suffix(HTML).filter(|name| !name.ends_with(XML));
        html.or_else(|| Some(rest).filter(|name| name.ends_with(XML)))
            .map(|name| Self(name.to_owned()))
    }

    /// Whether the template writes XML, and not HTML. Templates of one format do not name those of the
    /// other.
    #[must_use]
    pub fn is_xml(&self) -> bool {
        self.0.ends_with(XML)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path of its file in a package.
    #[must_use]
    pub fn file(&self) -> String {
        let ending = if self.is_xml() { "" } else { HTML };
        format!("{FOLDER}{}{ending}", self.0)
    }
}

impl fmt::Display for TemplateName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
