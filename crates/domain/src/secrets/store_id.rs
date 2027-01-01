//! The permanent name of a secrets store.

use std::fmt;

/// The random name that a store gets when it is made, and keeps. It finds the store's protection key after
/// the site's folder was moved. It is no secret (specs/088-one-key-file/data-model.md).
///
/// ```
/// use domain::secrets::StoreId;
///
/// let id = StoreId::from_bytes([0xAB; 16]);
/// assert_eq!(id.to_string(), "ab".repeat(16));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoreId([u8; 16]);

impl StoreId {
    /// The name made of `bytes`, such as new random bytes, or those in a store.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Its bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Display for StoreId {
    /// Writes 32 lowercase hexadecimal characters.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", u128::from_be_bytes(self.0))
    }
}
