//! The names of events and of their values (research R3).

use std::fmt;

use crate::configuration::InvalidValue;
use crate::policy::ExtensionId;

/// `text`, if it has at most `max` bytes and is `right`; if not, `reason` says what it must be.
pub(crate) fn checked(
    text: &str,
    max: usize,
    right: impl FnOnce(&str) -> bool,
    reason: &'static str,
) -> Result<String, InvalidValue> {
    if text.len() > max {
        let found = text.len();
        Err(InvalidValue::TooLong { max, found })
    } else if right(text) {
        Ok(text.to_owned())
    } else {
        Err(InvalidValue::Malformed { reason })
    }
}

/// Whether `text` begins with a lower-case letter, and all of it is such letters, digits, and `also`.
pub(crate) fn plain(text: &str, also: u8) -> bool {
    text.starts_with(|first: char| first.is_ascii_lowercase())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == also)
}

/// The name of an event within its plugin, such as `product.viewed`: parts joined by `.`, each of
/// lower-case letters, digits, and `-`, which begin with a letter and do not end with `-`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalEventName(String);

impl LocalEventName {
    /// The most bytes of a name.
    pub const MAX: usize = 100;

    /// Checks a name.
    ///
    /// ```
    /// use domain::plugin_event::LocalEventName;
    ///
    /// assert!(LocalEventName::new("product.viewed").is_ok());
    /// assert!(LocalEventName::new("Product viewed").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] and [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let part = |part: &str| plain(part, b'-') && !part.ends_with('-');
        let right = |text: &str| text.split('.').all(part);
        let reason = "must be a name such as `product.viewed`: parts of lower-case letters, digits, \
                      and `-` that begin with a letter, joined by `.`";
        checked(text, Self::MAX, right, reason).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LocalEventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The full name of an event of a plugin, such as `acme/shop:product.viewed`. No event of
/// WhisperCMS has such a name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginEventName {
    emitter: ExtensionId,
    event: LocalEventName,
}

impl PluginEventName {
    /// The name of the `event` of `emitter`.
    #[must_use]
    pub const fn new(emitter: ExtensionId, event: LocalEventName) -> Self {
        Self { emitter, event }
    }

    /// Reads a full name.
    ///
    /// ```
    /// use domain::plugin_event::PluginEventName;
    ///
    /// let name = PluginEventName::parse("acme/shop:product.viewed")?;
    /// assert_eq!(name.emitter().to_string(), "acme/shop");
    /// assert_eq!(name.event().as_str(), "product.viewed");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] without a `:`, or the error of either part.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let (emitter, event) = text.split_once(':').ok_or(InvalidValue::Malformed {
            reason: "must be a plugin and its event, such as `acme/shop:product.viewed`",
        })?;
        let emitter = ExtensionId::parse(emitter)?;
        LocalEventName::new(event).map(|event| Self { emitter, event })
    }

    /// The plugin that defines it, and alone can send it.
    #[must_use]
    pub const fn emitter(&self) -> &ExtensionId {
        &self.emitter
    }

    /// Its name within that plugin.
    #[must_use]
    pub const fn event(&self) -> &LocalEventName {
        &self.event
    }
}

impl fmt::Display for PluginEventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.emitter, self.event)
    }
}

/// The name of a value of an event, such as `price`: lower-case letters, digits, and `_`, beginning
/// with a letter, so that it can be the name of a field in code.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueName(String);

impl ValueName {
    /// The most bytes of a name.
    pub const MAX: usize = 50;

    /// Checks a name.
    ///
    /// ```
    /// use domain::plugin_event::ValueName;
    ///
    /// assert!(ValueName::new("unit_price").is_ok());
    /// assert!(ValueName::new("unitPrice").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] and [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let reason = "must be a name such as `unit_price`: lower-case letters, digits, and `_`, \
                      beginning with a letter";
        checked(text, Self::MAX, |text| plain(text, b'_'), reason).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ValueName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
