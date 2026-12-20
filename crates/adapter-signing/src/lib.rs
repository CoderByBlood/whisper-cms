//! The signing adapter: implements the `SignatureVerifier` port for SSH signatures of commits and
//! extension packages, with `RustCrypto`'s `ssh-key` (specs/008-commit-signer-verification, research
//! R1; specs/020-extension-packages, research R3). It runs no program,
//! reads no file, and needs no network or secret.
//!
//! It is pure Rust and builds for every server and admin client platform.

use application::repository::{SignatureError, SignatureVerifier, SignedContent};
use domain::policy::SigningKey;
use ssh_key::{LineEnding, PublicKey, SshSig};

/// What an SSH signature starts with.
const HEADER: &[u8] = b"-----BEGIN SSH SIGNATURE-----";

/// The namespace in which `content` is signed, so a signature made for anything else is not
/// accepted. `ssh-keygen -Y sign` takes it after `-n`.
#[must_use]
pub const fn namespace(content: SignedContent) -> &'static str {
    match content {
        SignedContent::Commit => "git",
        SignedContent::ExtensionPackage => "whispercms-extension",
    }
}

/// Verifies the signatures that Git makes with `gpg.format = ssh` and `ssh-keygen -Y sign` makes, by
/// the key types of [`SigningKey::KINDS`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SshSignatures;

impl SignatureVerifier for SshSignatures {
    fn verify(
        &self,
        content: SignedContent,
        signature: &[u8],
        payload: &[u8],
    ) -> Result<SigningKey, SignatureError> {
        let written = signature;
        let armored = signature.trim_ascii();
        if !armored.starts_with(HEADER) {
            return Err(SignatureError::Unsupported);
        }
        let signature = SshSig::from_pem(armored)
            .ok()
            .filter(|signature| content == SignedContent::Commit || exact(signature, written))
            .ok_or(SignatureError::Bad)?;
        let public = PublicKey::from(signature.public_key().clone());
        let key = public
            .to_bytes()
            .or(Err(SignatureError::Bad))
            .and_then(|blob| SigningKey::from_blob(blob).or(Err(SignatureError::Unsupported)))?;
        public
            .verify(namespace(content), payload, &signature)
            .map(|()| key)
            .or(Err(SignatureError::Bad))
    }
}

/// Whether `written` is the one text that `ssh-keygen` writes for `signature`. The version is checked
/// by itself, since the key does not sign it and `ssh-key` also reads versions that never existed.
fn exact(signature: &SshSig, written: &[u8]) -> bool {
    signature.version() == SshSig::VERSION
        && signature
            .to_pem(LineEnding::LF)
            .is_ok_and(|text| text.as_bytes() == written)
}
