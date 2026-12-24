//! The value of a secret.

use std::fmt;

use zeroize::Zeroizing;

use crate::REDACTED;
use crate::configuration::InvalidValue;

/// The value of a secret: 1 byte to 64 KiB (FR-004). Every text form of it is `[redacted]`, and
/// its memory is overwritten when it is dropped (FR-015, FR-017).
///
/// ```
/// use domain::secrets::SecretValue;
///
/// let value = SecretValue::new(b"hunter2".to_vec())?;
/// assert_eq!(format!("{value} {value:?}"), "[redacted] [redacted]");
/// assert_eq!(value.expose(), b"hunter2");
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
///
/// It cannot be cloned, compared, or serialized:
///
/// ```compile_fail
/// let value = domain::secrets::SecretValue::new(vec![1]).ok();
/// let _ = value.clone();
/// ```
///
/// ```compile_fail
/// let a = domain::secrets::SecretValue::new(vec![1]);
/// let _ = a == domain::secrets::SecretValue::new(vec![1]);
/// ```
///
/// ```compile_fail
/// fn send(_: &impl serde::Serialize) {}
/// if let Ok(value) = domain::secrets::SecretValue::new(vec![1]) { send(&value) }
/// ```
pub struct SecretValue(Zeroizing<Vec<u8>>);

impl SecretValue {
    /// The most bytes a value may have: 64 KiB.
    pub const MAX: usize = 64 * 1024;

    /// Checks a value. A rejected value is wiped too.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::SecretValueSize`] for an empty value or one over 64 KiB.
    pub fn new(bytes: Vec<u8>) -> Result<Self, InvalidValue> {
        let bytes = Zeroizing::new(bytes);
        if bytes.is_empty() || bytes.len() > Self::MAX {
            Err(InvalidValue::SecretValueSize)
        } else {
            Ok(Self(bytes))
        }
    }

    /// A value whose length is known to be right.
    pub(crate) fn of(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The value itself, for the trusted component that sends it where it belongs. Every call is
    /// a place a value leaves this wrapper, which reviews look for.
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl fmt::Display for SecretValue {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}
