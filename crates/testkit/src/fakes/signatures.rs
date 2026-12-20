//! The fake of the `SignatureVerifier` port.

use application::repository::{SignatureError, SignatureVerifier, SignedContent};
use domain::configuration::Fingerprint;
use domain::policy::SigningKey;

/// What every fake signature starts with.
const HEADER: &str = "fake signature by ";

/// What the fake signature of a package has next.
const PACKAGE: &str = "for a package by ";

/// Accepts the signatures [`FakeSignatures::sign`] and [`FakeSignatures::sign_package`] make, which
/// name the key and repeat the content or its digest, so they prove nothing.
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

    /// The signature of the list of a package's files `payload` by `key`.
    #[must_use]
    pub fn sign_package(key: &SigningKey, payload: &[u8]) -> Vec<u8> {
        format!("{HEADER}{PACKAGE}{key}\n{}", Fingerprint::of(payload)).into_bytes()
    }
}

impl SignatureVerifier for FakeSignatures {
    fn verify(
        &self,
        content: SignedContent,
        signature: &[u8],
        payload: &[u8],
    ) -> Result<SigningKey, SignatureError> {
        let rest = signature
            .strip_prefix(HEADER.as_bytes())
            .ok_or(SignatureError::Unsupported)?;
        std::str::from_utf8(rest)
            .ok()
            .and_then(|rest| rest.split_once('\n'))
            .and_then(|(key, signed)| match content {
                SignedContent::Commit => (signed.as_bytes() == payload).then_some(key),
                SignedContent::ExtensionPackage => key
                    .strip_prefix(PACKAGE)
                    .filter(|_| signed == Fingerprint::of(payload).to_string()),
            })
            .and_then(|key| SigningKey::parse(key).ok())
            .ok_or(SignatureError::Bad)
    }
}
