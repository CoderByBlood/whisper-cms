//! The signing adapter: implements the `SignatureVerifier` port for Git's SSH signatures, with
//! `RustCrypto`'s `ssh-key` (specs/008-commit-signer-verification, research R1). It runs no program,
//! reads no file, and needs no network or secret.
//!
//! It is pure Rust and builds for every server and admin client platform.

use application::repository::{SignatureError, SignatureVerifier};
use domain::policy::SigningKey;
use ssh_key::{PublicKey, SshSig};

/// What an SSH signature starts with.
const HEADER: &[u8] = b"-----BEGIN SSH SIGNATURE-----";

/// The namespace Git signs in, so a signature made for anything else is not accepted.
const NAMESPACE: &str = "git";

/// Verifies the signatures Git makes with `gpg.format = ssh`, by the key types of
/// [`SigningKey::KINDS`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SshSignatures;

impl SignatureVerifier for SshSignatures {
    fn verify(&self, signature: &[u8], payload: &[u8]) -> Result<SigningKey, SignatureError> {
        let armored = signature.trim_ascii();
        if !armored.starts_with(HEADER) {
            return Err(SignatureError::Unsupported);
        }
        let signature = SshSig::from_pem(armored).or(Err(SignatureError::Bad))?;
        let public = PublicKey::from(signature.public_key().clone());
        let key = public
            .to_bytes()
            .or(Err(SignatureError::Bad))
            .and_then(|blob| SigningKey::from_blob(blob).or(Err(SignatureError::Unsupported)))?;
        public
            .verify(NAMESPACE, payload, &signature)
            .map(|()| key)
            .or(Err(SignatureError::Bad))
    }
}
