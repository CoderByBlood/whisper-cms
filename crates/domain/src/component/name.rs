//! What names a component: the name that its plugin gives it, and the tag that authors write.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::policy::ExtensionId;
use crate::widget::WidgetName;

/// The name of a component in its plugin: 1 to 32 small letters, digits, and `-`, a letter first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentName(WidgetName);

impl ComponentName {
    /// Checks a name.
    ///
    /// ```
    /// # use domain::component::ComponentName;
    /// assert!(ComponentName::new("notice").is_ok());
    /// assert!(ComponentName::new("Notice").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`WidgetName::new`], whose rule it follows.
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        WidgetName::new(text).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for ComponentName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The names with two hyphens or more that HTML has for itself.
const RESERVED: [&str; 4] = [
    "font-face-format",
    "font-face-name",
    "font-face-src",
    "font-face-uri",
];

/// The name of the tag by which authors use a component: `acme-shop-notice` for `notice` of `acme/shop`. It has
/// two hyphens or more, so it is never an element that a body may have.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentTag(String);

impl ComponentTag {
    /// The tag of the component `name` of the plugin `id`. `_` and `.` become `-`, as a tag has neither.
    ///
    /// ```
    /// use domain::component::{ComponentName, ComponentTag};
    /// use domain::policy::ExtensionId;
    ///
    /// let tag = ComponentTag::of(&ExtensionId::parse("acme/my_shop")?, &ComponentName::new("notice")?)?;
    /// assert_eq!(tag.as_str(), "acme-my-shop-notice");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for a publisher whose name begins with a digit, as no tag does, and for a tag
    /// that HTML has for itself.
    pub fn of(id: &ExtensionId, name: &ComponentName) -> Result<Self, InvalidValue> {
        let tag = format!("{}{name}", Self::prefix(id));
        Self::parse(&tag).ok_or(InvalidValue::Malformed {
            reason: "cannot be a component: its tag, `publisher-plugin-component`, has to begin with a letter \
                     and must not be a name that HTML has for itself",
        })
    }

    /// Whether this can be the tag of a component of the plugin `id`.
    #[must_use]
    pub fn is_of(&self, id: &ExtensionId) -> bool {
        self.0.starts_with(&Self::prefix(id))
    }

    /// What the tags of all components of the plugin `id` begin with.
    pub(super) fn prefix(id: &ExtensionId) -> String {
        format!("{}-{}-", id.publisher(), id.name()).replace(['_', '.'], "-")
    }

    /// The tag that `written`, the name of an element in any case, is, if a component can have it.
    ///
    /// ```
    /// use domain::component::ComponentTag;
    ///
    /// assert!(ComponentTag::parse("acme-shop-notice").is_some());
    /// assert!(ComponentTag::parse("details").is_none());
    /// ```
    #[must_use]
    pub fn parse(written: &str) -> Option<Self> {
        let tag = written.to_ascii_lowercase();
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let is_one = tag.starts_with(|c: char| c.is_ascii_lowercase())
            && !tag.ends_with('-')
            && tag.chars().all(allowed)
            && tag.matches('-').count() >= 2
            && !RESERVED.contains(&tag.as_str());
        is_one.then_some(Self(tag))
    }

    /// The tag, in small letters.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ComponentTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
