//! What names a menu, a location, and an entry, and the addresses that an owner writes.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::extension::ShownText;
use crate::html::AddressUse;

/// The most characters of a name.
const NAME: usize = 32;

/// Whether `text` begins with a small letter, and then has only those, digits, and what `more` permits.
fn is_name(text: &str, more: &[char]) -> bool {
    text.len() <= NAME
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || more.contains(&c))
}

/// The name of a menu, unique in its site: 1 to 32 small letters, digits, `-`, and `_`, a letter
/// first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MenuName(String);

impl MenuName {
    /// Checks a name.
    ///
    /// ```
    /// # use domain::menu::MenuName;
    /// assert!(MenuName::new("main-menu").is_ok());
    /// assert!(MenuName::new("Main").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        is_name(text, &['-', '_'])
            .then(|| Self(text.to_owned()))
            .ok_or(InvalidValue::Malformed {
                reason: "must be 1–32 lowercase letters, digits, `-`, and `_`, starting with a letter",
            })
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MenuName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The name of a place in a theme where a menu can be shown: as that of a menu, but without `-`, which
/// a template would read as a subtraction.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocationName(String);

impl LocationName {
    /// Checks a name.
    ///
    /// ```
    /// # use domain::menu::LocationName;
    /// assert!(LocationName::new("below_article").is_ok());
    /// assert!(LocationName::new("below-article").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        is_name(text, &['_'])
            .then(|| Self(text.to_owned()))
            .ok_or(InvalidValue::Malformed {
                reason: "must be 1–32 lowercase letters, digits, and `_`, starting with a letter",
            })
    }

    /// `primary`, whose menu the built-in pages show too.
    #[must_use]
    pub fn primary() -> Self {
        Self("primary".to_owned())
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LocationName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What visitors read of an entry: one line of 1 to 200 characters that cannot change the direction
/// of writing around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Label(ShownText);

impl Label {
    /// The most characters of a label.
    pub const MAX: usize = 200;

    /// Checks a label.
    ///
    /// # Errors
    ///
    /// The errors of [`ShownText::new`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        ShownText::new(text, Self::MAX).map(Self)
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// An address that an owner or a plugin writes for an entry, kept as it is written: a path from the top
/// of the site's host, with a query and a section if wanted, or an `https:`, `http:`, `mailto:`, or
/// `tel:` address. It follows the rules of links in content, so it is safe in a link.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MenuAddress(String);

impl MenuAddress {
    /// The most bytes of an address.
    pub const MAX: usize = 2_000;

    /// Checks an address.
    ///
    /// ```
    /// # use domain::menu::MenuAddress;
    /// assert!(MenuAddress::new("/shop/?sort=price#boats").is_ok());
    /// assert!(MenuAddress::new("javascript:alert(1)").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`], and [`InvalidValue::Malformed`] for an address that a menu may not
    /// have.
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        if text.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: text.len(),
            })
        } else if text.starts_with('#') || !AddressUse::Link.accepts(text) {
            Err(InvalidValue::Malformed {
                reason: "must be a path on the site, such as `/shop/`, or an `https:`, `http:`, \
                         `mailto:`, or `tel:` address, without a user name or password",
            })
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    /// The address, as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
