//! Featured images.

use crate::configuration::InvalidValue;
use crate::repository::RepositoryPath;

/// An item's featured image: a path inside the repository's `media/` folder, or an absolute
/// `https` address. Only its form is checked (feature 37 checks what it refers to). It keeps the
/// text it was written as.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeaturedImage {
    /// A path relative to `media/`, such as `2026/photo.jpg`.
    Media(RepositoryPath),
    /// An `https` address without a user name or password.
    Address(String),
}

impl FeaturedImage {
    /// The most characters an address may have.
    pub const MAX_ADDRESS: usize = 2048;

    /// Checks a featured image: text with `://` in it is an address, anything else a path.
    ///
    /// # Errors
    ///
    /// For a path, the errors of [`RepositoryPath::new`]. For an address,
    /// [`InvalidValue::TooLong`], [`InvalidValue::Scheme`] for a scheme other than `https`,
    /// [`InvalidValue::Credentials`], or [`InvalidValue::FeaturedImage`] when it is not an
    /// address or has surrounding whitespace or control characters.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        if !value.contains("://") {
            return RepositoryPath::new(value).map(Self::Media);
        }
        let length = value.chars().count();
        let plain = !value.starts_with(char::is_whitespace)
            && !value.ends_with(char::is_whitespace)
            && !value.contains(char::is_control);
        match url::Url::parse(value) {
            _ if length > Self::MAX_ADDRESS => Err(InvalidValue::TooLong {
                max: Self::MAX_ADDRESS,
                found: length,
            }),
            Ok(address) if plain && address.scheme() != "https" => Err(InvalidValue::Scheme {
                allowed: &["https"],
            }),
            Ok(address)
                if plain && (!address.username().is_empty() || address.password().is_some()) =>
            {
                Err(InvalidValue::Credentials)
            }
            Ok(_) if plain => Ok(Self::Address(value.to_owned())),
            _ => Err(InvalidValue::FeaturedImage),
        }
    }

    /// The text it was written as.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Media(path) => path.as_str(),
            Self::Address(address) => address,
        }
    }
}
