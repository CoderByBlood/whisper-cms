//! What names a widget: its title for visitors, and for owners the name that a plugin gives it.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::menu::Label;
use crate::policy::ExtensionId;

/// The title of a widget: one line of 1 to 200 characters that cannot change the direction of writing
/// around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Title(Label);

impl Title {
    /// Checks a title.
    ///
    /// # Errors
    ///
    /// The errors of [`Label::new`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        Label::new(text).map(Self)
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// The name of a widget in its plugin: 1 to 32 small letters, digits, and `-`, a letter first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WidgetName(String);

impl WidgetName {
    /// Checks a name.
    ///
    /// ```
    /// # use domain::widget::WidgetName;
    /// assert!(WidgetName::new("offers-2").is_ok());
    /// assert!(WidgetName::new("Offers").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let may = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let begins = text.starts_with(|c: char| c.is_ascii_lowercase());
        (begins && text.len() <= 32 && text.chars().all(may))
            .then(|| Self(text.to_owned()))
            .ok_or(InvalidValue::Malformed {
                reason: "must be 1–32 lowercase letters, digits, and `-`, starting with a letter",
            })
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WidgetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A widget that a plugin offers, written as `publisher/name:widget`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginWidget {
    /// The plugin.
    pub plugin: ExtensionId,
    /// Its name for the widget.
    pub name: WidgetName,
}

impl PluginWidget {
    /// Reads `publisher/name:widget`.
    ///
    /// ```
    /// # use domain::widget::PluginWidget;
    /// let offers = PluginWidget::parse("acme/shop:offers")?;
    /// assert_eq!(offers.to_string(), "acme/shop:offers");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] without a `:`, or the error of either part.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let parts = text.split_once(':').ok_or(InvalidValue::Malformed {
            reason: "must be `publisher/name:widget`",
        });
        let (plugin, name) = parts?;
        let plugin = ExtensionId::parse(plugin)?;
        WidgetName::new(name).map(|name| Self { plugin, name })
    }
}

impl fmt::Display for PluginWidget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.plugin, self.name)
    }
}
