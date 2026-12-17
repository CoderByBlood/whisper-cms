//! The public keys admins sign commits with (specs/008-commit-signer-verification, research R10).

use std::fmt;

use base64ct::{Base64, Base64Unpadded, Encoding as _};
use sha2::{Digest as _, Sha256};

use crate::configuration::InvalidValue;

/// The fingerprint of a [`SigningKey`]: `SHA256:` and the unpadded base64 of the SHA-256 of its
/// wire form, as `ssh-keygen -l` shows it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyFingerprint(String);

impl KeyFingerprint {
    /// The fingerprint, starting with `SHA256:`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for KeyFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A public key that may sign commits: an OpenSSH Ed25519 key, also one held by a security key,
/// or an ECDSA key on the P-256 or P-384 curve. Only its structure is checked; whether it is a
/// point on its curve is found when a signature is verified. `Display` writes it as
/// [`SigningKey::parse`] reads it, without a comment.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SigningKey {
    kind: &'static str,
    blob: Vec<u8>,
    fingerprint: KeyFingerprint,
}

impl SigningKey {
    /// The accepted key types. RSA keys are not accepted (TD-19).
    pub const KINDS: [&'static str; 4] = [
        "ssh-ed25519",
        "sk-ssh-ed25519@openssh.com",
        "ecdsa-sha2-nistp256",
        "ecdsa-sha2-nistp384",
    ];

    /// Reads a public key as `ssh-keygen` writes it to a `.pub` file: `<type> <base64>`, and an
    /// optional comment, which is not kept.
    ///
    /// ```
    /// use domain::policy::SigningKey;
    ///
    /// let key = SigningKey::parse(
    ///     "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIC7pTlN1laDT6iFyPKIt8hD5lCF+l35ER6mNseZFEha0 ana",
    /// )?;
    /// assert_eq!(
    ///     key.fingerprint().as_str(),
    ///     "SHA256:OFQ/ueQbrVt02DGMQdRjRubNIMqML7xSQLKEWcTyb24",
    /// );
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::UnsupportedKey`] for a type not in [`SigningKey::KINDS`], and
    /// [`InvalidValue::InvalidKey`] for anything else that is not one such key on one line.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let text = text.trim();
        let mut words = text.split_whitespace();
        match (words.next(), words.next()) {
            (Some(kind), Some(data)) if !text.contains(['\n', '\r']) => {
                if Self::KINDS.contains(&kind) {
                    Base64::decode_vec(data)
                        .ok()
                        .and_then(|blob| Self::from_blob(blob).ok())
                        .filter(|key| key.kind == kind)
                        .ok_or(InvalidValue::InvalidKey)
                } else {
                    Err(InvalidValue::UnsupportedKey)
                }
            }
            _ => Err(InvalidValue::InvalidKey),
        }
    }

    /// Reads a public key in its wire form, as a signature carries it.
    ///
    /// # Errors
    ///
    /// As [`SigningKey::parse`].
    pub fn from_blob(blob: Vec<u8>) -> Result<Self, InvalidValue> {
        let (name, well_formed) = match fields(&blob).as_slice() {
            [name @ b"ssh-ed25519", key] => (*name, key.len() == 32),
            [name @ b"sk-ssh-ed25519@openssh.com", key, _application] => (*name, key.len() == 32),
            [name @ b"ecdsa-sha2-nistp256", b"nistp256", point] => (*name, uncompressed(point, 65)),
            [name @ b"ecdsa-sha2-nistp384", b"nistp384", point] => (*name, uncompressed(point, 97)),
            [name, ..] => (*name, false),
            [] => return Err(InvalidValue::InvalidKey),
        };
        let kind = Self::KINDS.into_iter().find(|kind| kind.as_bytes() == name);
        match kind {
            Some(kind) if well_formed => Ok(Self {
                kind,
                fingerprint: KeyFingerprint(format!(
                    "SHA256:{}",
                    Base64Unpadded::encode_string(&Sha256::digest(&blob))
                )),
                blob,
            }),
            Some(_) => Err(InvalidValue::InvalidKey),
            None => Err(InvalidValue::UnsupportedKey),
        }
    }

    /// The key's type, one of [`SigningKey::KINDS`].
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        self.kind
    }

    /// The key in its wire form.
    #[must_use]
    pub fn blob(&self) -> &[u8] {
        &self.blob
    }

    /// The key's fingerprint.
    #[must_use]
    pub const fn fingerprint(&self) -> &KeyFingerprint {
        &self.fingerprint
    }
}

impl fmt::Display for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind, Base64::encode_string(&self.blob))
    }
}

/// Whether `point` is an uncompressed curve point of `length` bytes.
fn uncompressed(point: &[u8], length: usize) -> bool {
    point.len() == length && point.first() == Some(&4)
}

/// The fields of a wire form, each written as its length in four bytes and its bytes; none when
/// it is not a whole number of fields.
fn fields(blob: &[u8]) -> Vec<&[u8]> {
    let mut found = Vec::new();
    let mut rest = blob;
    while !rest.is_empty() {
        let next = rest.split_first_chunk::<4>().and_then(|(length, rest)| {
            let length = usize::try_from(u32::from_be_bytes(*length)).unwrap_or(usize::MAX);
            rest.split_at_checked(length)
        });
        match next {
            Some((field, after)) => {
                found.push(field);
                rest = after;
            }
            None => return Vec::new(),
        }
    }
    found
}
