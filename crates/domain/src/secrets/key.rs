//! The protection key and its key check.

use std::fmt;
use std::fmt::Write as _;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::configuration::InvalidValue;
use crate::{REDACTED, Sensitive};

/// The context the key check hashes before the key (research R1).
const CHECK_CONTEXT: &[u8] = b"WhisperCMS secrets key check v1";

/// The 32-byte key that protects a secrets store. Text forms are `[redacted]`; its memory is
/// overwritten when it is dropped; it cannot be cloned or compared.
///
/// ```
/// use domain::secrets::ProtectionKey;
///
/// let key = ProtectionKey::parse_hex(&"ab".repeat(32))?;
/// assert_eq!(format!("{key:?}"), "[redacted]");
/// assert!(key.check().matches(&key));
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
///
/// ```compile_fail
/// let key = domain::secrets::ProtectionKey::from_bytes([0; 32]);
/// let _ = key.clone();
/// ```
///
/// ```compile_fail
/// let key = domain::secrets::ProtectionKey::from_bytes([0; 32]);
/// let _ = key == domain::secrets::ProtectionKey::from_bytes([0; 32]);
/// ```
pub struct ProtectionKey(Zeroizing<[u8; 32]>);

impl ProtectionKey {
    /// Reads a key written as 64 hexadecimal characters, in either case. Whitespace around it,
    /// such as a key file's final newline, is ignored.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ProtectionKeyText`], which does not contain the text.
    pub fn parse_hex(text: &str) -> Result<Self, InvalidValue> {
        let text = text.trim().as_bytes();
        let mut key = Zeroizing::new([0_u8; 32]);
        if text.len() != 64 {
            return Err(InvalidValue::ProtectionKeyText);
        }
        let (pairs, _) = text.as_chunks::<2>();
        for (byte, [high, low]) in key.iter_mut().zip(pairs) {
            *byte = nibble(*high)
                .zip(nibble(*low))
                .map(|(high, low)| (high << 4) | low)
                .ok_or(InvalidValue::ProtectionKeyText)?;
        }
        Ok(Self(key))
    }

    /// The key made of `bytes`, such as freshly generated random bytes.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The key itself, for the cipher.
    #[must_use]
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }

    /// The key's check, which identifies it without revealing it.
    #[must_use]
    pub fn check(&self) -> KeyCheck {
        let digest = Sha256::new()
            .chain_update(CHECK_CONTEXT)
            .chain_update(self.0.as_slice())
            .finalize();
        let mut bytes = [0_u8; 32];
        bytes.copy_from_slice(&digest);
        KeyCheck(bytes)
    }

    /// The key as 64 lowercase hexadecimal characters, for writing a key file.
    #[must_use]
    pub fn to_hex(&self) -> Sensitive<Zeroizing<String>> {
        let mut text = Zeroizing::new(String::with_capacity(64));
        for byte in self.0.iter() {
            let _ = write!(text, "{byte:02x}");
        }
        Sensitive::new(text)
    }
}

/// The value of one hexadecimal digit.
const fn nibble(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

impl fmt::Debug for ProtectionKey {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl fmt::Display for ProtectionKey {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

/// SHA-256 of a fixed context and a protection key (research R1). Stored beside the encrypted
/// store, it tells a wrong key from an altered store. It is not secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyCheck([u8; 32]);

impl KeyCheck {
    /// A check read from a store.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The check's bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Whether `key` is the key this check was made from. Takes the same time whatever the
    /// result.
    #[must_use]
    pub fn matches(&self, key: &ProtectionKey) -> bool {
        let other = key.check();
        self.0
            .iter()
            .zip(other.0.iter())
            .fold(0_u8, |difference, (a, b)| difference | (a ^ b))
            == 0
    }
}
