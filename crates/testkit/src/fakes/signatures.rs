//! The fake of the `SignatureVerifier` port.

use application::repository::{SignatureError, SignatureVerifier};
use domain::policy::SigningKey;

/// What every fake signature starts with.
const HEADER: &str = "fake signature by ";

/// Accepts the signatures [`FakeSignatures::sign`] makes, which name the key and repeat the
/// content, so they prove nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeSignatures;

impl FakeSignatures {
    /// The signature of `payload` by `key`.
    #[must_use]
    pub fn sign(key: &SigningKey, payload: &[u8]) -> Vec<u8> {
        let mut signature = format!("{HEADER}{key}\n").into_bytes();
        signature.extend_from_slice(payload);
        signature
    }
}

impl SignatureVerifier for FakeSignatures {
    fn verify(&self, signature: &[u8], payload: &[u8]) -> Result<SigningKey, SignatureError> {
        let rest = signature
            .strip_prefix(HEADER.as_bytes())
            .ok_or(SignatureError::Unsupported)?;
        std::str::from_utf8(rest)
            .ok()
            .and_then(|rest| rest.split_once('\n'))
            .filter(|(_, signed)| signed.as_bytes() == payload)
            .and_then(|(key, _)| SigningKey::parse(key).ok())
            .ok_or(SignatureError::Bad)
    }
}
