//! Shared helpers for the adapter's tests: stores in temporary site directories, and store files
//! built by hand from the documented format (data-model.md "Store file").

use std::path::{Path, PathBuf};

use adapter_secrets::{FileSecretsStore, Interruption, STORE_FILE};
use application::secrets::SecretsError;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use domain::secrets::{ProtectionKey, Secrets};
use testkit::conformance::secrets_store::{Change, apply};

/// A temporary site directory and its store.
pub struct Site {
    pub directory: tempfile::TempDir,
    pub store: FileSecretsStore,
}

impl Site {
    /// The store file.
    pub fn store_file(&self) -> PathBuf {
        self.directory.path().join("secrets").join(STORE_FILE)
    }

    /// The site directory.
    pub fn path(&self) -> &Path {
        self.directory.path()
    }
}

/// A new, empty site directory.
pub fn site() -> std::io::Result<Site> {
    let directory = tempfile::tempdir()?;
    let store = FileSecretsStore::new(directory.path());
    Ok(Site { directory, store })
}

/// The key made of `byte` repeated.
pub fn key(byte: u8) -> ProtectionKey {
    ProtectionKey::from_bytes([byte; 32])
}

/// A store of `site` that stops each update at `step`, as a crash there would.
pub fn interrupted(site: &Site, step: Interruption) -> FileSecretsStore {
    FileSecretsStore::interrupted(site.path(), step)
}

/// Sets `name` in `environment` to `value` in `store`, sealed with `key`.
pub fn put(
    store: &FileSecretsStore,
    key: &ProtectionKey,
    environment: &str,
    name: &str,
    value: &[u8],
) -> Result<(), SecretsError> {
    apply(
        store,
        key,
        key,
        Change::Set {
            environment,
            name,
            value,
            seconds: 1_800_000_000,
        },
    )
}

/// The environment, name, and value of every secret in `secrets`.
pub fn contents(secrets: &Secrets) -> Vec<(String, String, Vec<u8>)> {
    secrets
        .entries()
        .map(|(record, value)| {
            (
                record.environment.to_string(),
                record.name.to_string(),
                value.expose().to_vec(),
            )
        })
        .collect()
}

/// A store file of format `version` whose body is `body`, sealed with `key` as the format says. From version 2 on,
/// its ID is `[9; 16]`.
pub fn sealed(body: &[u8], key: &ProtectionKey, version: u16) -> Vec<u8> {
    let nonce = [7_u8; 24];
    let mut file = b"WHISPERSECRETS".to_vec();
    file.extend_from_slice(&version.to_be_bytes());
    if version > 1 {
        file.extend_from_slice(&[9; 16]);
    }
    file.extend_from_slice(key.check().as_bytes());
    file.extend_from_slice(&nonce);
    let cipher = XChaCha20Poly1305::new(&(*key.expose()).into());
    let ciphertext = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: body,
                aad: &file,
            },
        )
        .unwrap_or_default();
    file.extend_from_slice(&ciphertext);
    file
}

/// One body entry: environment, name, seconds, nanoseconds, and value, each length-prefixed.
pub fn entry(
    environment: &str,
    name: &str,
    seconds: i64,
    nanoseconds: u32,
    value: &[u8],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    for text in [environment, name] {
        bytes.extend_from_slice(&u16::try_from(text.len()).unwrap_or(0).to_be_bytes());
        bytes.extend_from_slice(text.as_bytes());
    }
    bytes.extend_from_slice(&seconds.to_be_bytes());
    bytes.extend_from_slice(&nanoseconds.to_be_bytes());
    bytes.extend_from_slice(&u32::try_from(value.len()).unwrap_or(0).to_be_bytes());
    bytes.extend_from_slice(value);
    bytes
}

/// A body of `count` followed by `entries`.
pub fn body(count: u32, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = count.to_be_bytes().to_vec();
    for entry in entries {
        bytes.extend_from_slice(entry);
    }
    bytes
}

/// Writes `bytes` as the store of `site`.
pub fn write_store(site: &Site, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(site.path().join("secrets"))?;
    std::fs::write(site.store_file(), bytes)
}
