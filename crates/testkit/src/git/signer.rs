//! Signing fixture commits as `git commit -S` with an SSH key does, without `ssh-keygen`.

use domain::policy::SigningKey;
use sha2::{Digest as _, Sha256};
use ssh_key::private::Ed25519Keypair;
use ssh_key::public::{KeyData, SkEd25519};
use ssh_key::{Algorithm, HashAlg, LineEnding, PrivateKey, PublicKey, Signature, SshSig};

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
    /// The armored SSH signature of `payload` for use in `namespace`, as a security key that holds
    /// this key would make it, and the public key it verifies with. Security keys sign the purpose
    /// they were made for, a flag that they were touched, and a counter as well.
    ///
    /// # Errors
    ///
    /// A message when `namespace` is empty.
    pub fn sign_as_security_key(
        &self,
        namespace: &str,
        payload: &[u8],
    ) -> Result<(SigningKey, String), String> {
        const APPLICATION: &str = "ssh:";
        const TOUCHED_FIRST_TIME: [u8; 5] = [1, 0, 0, 0, 1];
        let public = self.private.public_key().key_data().ed25519().copied();
        let key = public.map(|public| KeyData::from(SkEd25519::new(public, APPLICATION)));
        key.ok_or(ssh_key::Error::PublicKey)
            .and_then(|key| {
                SshSig::signed_data(namespace, HashAlg::Sha512, payload)
                    .and_then(|message| {
                        let signed = [
                            Sha256::digest(APPLICATION).as_slice(),
                            &TOUCHED_FIRST_TIME,
                            &Sha256::digest(message),
                        ]
                        .concat();
                        raw_signature(&self.private, &signed)
                    })
                    .and_then(|raw| {
                        let data = [raw.as_bytes(), &TOUCHED_FIRST_TIME].concat();
                        Signature::new(Algorithm::SkEd25519, data)
                    })
                    .and_then(|signature| {
                        SshSig::new(key.clone(), namespace, HashAlg::Sha512, signature)
                    })
                    .and_then(|signature| signature.to_pem(LineEnding::LF))
                    .and_then(|text| {
                        let blob = PublicKey::from(key).to_bytes();
                        blob.and_then(|blob| {
                            SigningKey::from_blob(blob).or(Err(ssh_key::Error::PublicKey))
                        })
                        .map(|key| (key, text))
                    })
            })
            .map_err(|error| error.to_string())
    }
}

/// The signature of exactly `message` by `key`.
fn raw_signature(
    key: &impl ssh_key::SigningKey,
    message: &[u8],
) -> Result<Signature, ssh_key::Error> {
    // A method of `SigningKey`'s supertrait, which `ssh-key` does not export by name.
    key.try_sign(message).or(Err(ssh_key::Error::Crypto))
}
