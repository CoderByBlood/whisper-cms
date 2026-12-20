//! The in-memory fake of the `CertificateFiles` port.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use application::certificates::{CertificateError, CertificateFiles};
use domain::certificate::{CertificatePair, MAX_CHAIN, MAX_KEY};
use domain::secrets::SecretValue;

/// The text of the two files, or why they cannot be read.
type Held = Result<(String, String), CertificateError>;

/// Two files in memory, at any paths.
#[derive(Debug)]
pub struct FakeCertificateFiles(Mutex<Held>);

impl FakeCertificateFiles {
    /// Files with the texts of `pair`.
    #[must_use]
    pub fn new(pair: &CertificatePair) -> Self {
        Self(Mutex::new(Ok(texts(pair))))
    }

    /// Replaces both files by those of `pair`.
    pub fn replace(&self, pair: &CertificatePair) {
        self.hold(Ok(texts(pair)));
    }

    /// Replaces both files by `chain` and `key`.
    pub fn replace_texts(&self, chain: &str, key: &str) {
        self.hold(Ok((chain.to_owned(), key.to_owned())));
    }

    /// Fails every later read with `error`.
    pub fn fail(&self, error: CertificateError) {
        self.hold(Err(error));
    }

    fn hold(&self, held: Held) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = held;
    }
}

/// The chain and the key of `pair`.
fn texts(pair: &CertificatePair) -> (String, String) {
    let key = String::from_utf8_lossy(pair.key().expose()).into_owned();
    (pair.chain().to_owned(), key)
}

impl CertificateFiles for FakeCertificateFiles {
    fn read(&self, chain: &Path, key: &Path) -> Result<CertificatePair, CertificateError> {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (chain_text, key_text) = held.clone()?;
        for (path, size, most) in [
            (chain, chain_text.len(), MAX_CHAIN),
            (key, key_text.len(), MAX_KEY),
        ] {
            if size > most {
                return Err(CertificateError::TooLarge {
                    path: path.to_path_buf(),
                });
            }
        }
        SecretValue::new(key_text.into_bytes())
            .and_then(|key| CertificatePair::new(chain_text, key))
            .map_err(|error| CertificateError::Unreadable {
                reason: error.to_string(),
            })
    }
}
