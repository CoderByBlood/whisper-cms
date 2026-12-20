//! The publishers whose extensions a site accepts (specs/020-extension-packages research R5).

use std::collections::BTreeSet;

use super::{IdentityName, KeyFingerprint, SigningKey};
use crate::configuration::InvalidValue;

/// Who makes and signs extensions: a name, as it stands before the `/` of an extension's, and the
/// keys that this publisher signs with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Publisher {
    name: IdentityName,
    keys: Vec<SigningKey>,
}

impl Publisher {
    /// The publisher `name`, who signs with any of `keys`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a key, and [`InvalidValue::Duplicate`] for a key given
    /// twice.
    pub fn new(name: IdentityName, keys: Vec<SigningKey>) -> Result<Self, InvalidValue> {
        let different: BTreeSet<&SigningKey> = keys.iter().collect();
        if keys.is_empty() {
            Err(InvalidValue::TooFew { min: 1 })
        } else if different.len() < keys.len() {
            Err(InvalidValue::Duplicate)
        } else {
            Ok(Self { name, keys })
        }
    }

    /// The name.
    #[must_use]
    pub const fn name(&self) -> &IdentityName {
        &self.name
    }

    /// The keys, in the order given; at least one.
    #[must_use]
    pub fn keys(&self) -> &[SigningKey] {
        &self.keys
    }

    /// Whether this publisher signs with the key of fingerprint `key`.
    #[must_use]
    pub fn signs_with(&self, key: &KeyFingerprint) -> bool {
        self.keys.iter().any(|held| held.fingerprint() == key)
    }
}
