//! Signing fixture commits as `git commit -S` with an SSH key does, without `ssh-keygen`.

use domain::policy::SigningKey;
use ssh_key::private::Ed25519Keypair;
use ssh_key::{HashAlg, LineEnding, PrivateKey};

/// An Ed25519 key that signs fixture commits. The same seed always gives the same key.
#[derive(Clone, Debug)]
pub struct Signer {
    private: PrivateKey,
    public: SigningKey,
}

impl Signer {
    /// The key made from `seed`.
    ///
    /// # Errors
    ///
    /// A message when the key cannot be made, which does not happen in practice.
    pub fn new(seed: u8) -> Result<Self, String> {
        let private = PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]));
        private
            .public_key()
            .to_bytes()
            .ok()
            .and_then(|blob| SigningKey::from_blob(blob).ok())
            .map(|public| Self { private, public })
            .ok_or("the key cannot be encoded")
            .map_err(str::to_owned)
    }

    /// The public key.
    #[must_use]
    pub const fn key(&self) -> &SigningKey {
        &self.public
    }

    /// The armored SSH signature of `payload` for use in `namespace`, which is `git` for
    /// commits.
    ///
    /// # Errors
    ///
    /// A message when `namespace` is empty.
    pub fn sign(&self, namespace: &str, payload: &[u8]) -> Result<String, String> {
        self.private
            .sign(namespace, HashAlg::Sha512, payload)
            .and_then(|signature| signature.to_pem(LineEnding::LF))
            .map_err(|error| error.to_string())
    }
}
