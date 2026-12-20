//! Reading a certificate of the operator's own, and its key (specs/019-ingress-controller
//! research R17).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use application::certificates::{CertificateError, CertificateFiles};
use domain::certificate::{CertificatePair, MAX_CHAIN, MAX_KEY};
use domain::secrets::SecretValue;
use zeroize::Zeroizing;

use crate::keys::exposed;

/// Certificates in PEM files. On Unix the file of a key must be accessible to its owner only, as the
/// key file of the secrets store.
#[derive(Clone, Copy, Debug, Default)]
pub struct PemFiles;

impl CertificateFiles for PemFiles {
    fn read(&self, chain: &Path, key: &Path) -> Result<CertificatePair, CertificateError> {
        let (chain_text, _) = read(chain, MAX_CHAIN)?;
        let (key_text, exposed) = read(key, MAX_KEY)?;
        (!exposed)
            .then_some(())
            .ok_or(CertificateError::KeyFileExposed {
                path: key.to_path_buf(),
            })
            .and_then(|()| {
                std::str::from_utf8(&chain_text).map_err(|_| unreadable(chain, "no text"))
            })
            .and_then(|chain_text| {
                SecretValue::new(key_text.to_vec())
                    .map_err(|_| unreadable(key, "empty"))
                    .map(|key| (chain_text.to_owned(), key))
            })
            .and_then(|(chain_text, key)| {
                CertificatePair::new(chain_text, key).map_err(|_| unreadable(chain, "empty"))
            })
    }
}

/// The content of the file at `path`, at most `most` bytes, and whether others may read it.
fn read(path: &Path, most: usize) -> Result<(Zeroizing<Vec<u8>>, bool), CertificateError> {
    let limit = u64::try_from(most).map_or(u64::MAX, |most| most.saturating_add(1));
    let mut content = Zeroizing::new(Vec::new());
    File::open(path)
        .and_then(|file| {
            let exposed = exposed(&file);
            file.take(limit).read_to_end(&mut content).map(|_| exposed)
        })
        .map_err(|error| CertificateError::Io {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })
        .and_then(|exposed| {
            if content.len() > most {
                Err(CertificateError::TooLarge {
                    path: path.to_path_buf(),
                })
            } else {
                Ok((content, exposed))
            }
        })
}

/// The error for a file at `path` that is `what`.
fn unreadable(path: &Path, what: &str) -> CertificateError {
    CertificateError::Unreadable {
        reason: format!("{} is {what}", path.display()),
    }
}
