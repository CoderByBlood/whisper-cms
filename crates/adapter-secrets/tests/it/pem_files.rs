//! Contract tests of reading a certificate's files (specs/019-ingress-controller FR-030).

use std::path::{Path, PathBuf};

use adapter_secrets::PemFiles;
use application::certificates::{CertificateError, CertificateFiles};
use tempfile::TempDir;

/// Two files in a directory of their own, the key readable by its owner only.
struct Files {
    _directory: TempDir,
    chain: PathBuf,
    key: PathBuf,
}

impl Files {
    fn new() -> std::io::Result<Self> {
        let directory = TempDir::new()?;
        let (chain, key) = (
            directory.path().join("chain.pem"),
            directory.path().join("key.pem"),
        );
        Ok(Self {
            _directory: directory,
            chain,
            key,
        })
    }

    fn write(&self, chain: impl AsRef<[u8]>, key: impl AsRef<[u8]>) -> std::io::Result<()> {
        std::fs::write(&self.chain, chain)
            .and_then(|()| std::fs::write(&self.key, key))
            .and_then(|()| rights(&self.key, 0o600))
    }

    fn read(&self) -> Result<(), CertificateError> {
        PemFiles.read(&self.chain, &self.key).map(drop)
    }
}

/// Gives the file at `path` the rights `mode`, on systems that have them.
#[cfg(unix)]
fn rights(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn rights(path: &Path, _: u32) -> std::io::Result<()> {
    std::fs::metadata(path).map(drop)
}

#[test]
fn files_conform_to_the_port() {
    let files = Files::new().unwrap();
    let write = |chain: &str, key: &str| files.write(chain, key).unwrap();
    let paths = (files.chain.as_path(), files.key.as_path());
    assert_eq!(
        testkit::conformance::certificate_files::check(&PemFiles, paths, write),
        Ok(())
    );
}

#[test]
fn a_file_that_is_missing_or_no_text_is_named() {
    let files = Files::new().unwrap();
    let missing = |error, path: &Path| matches!(error, Err(CertificateError::Io { path: p, .. }) if p == path);
    assert!(missing(files.read(), &files.chain));
    std::fs::write(&files.chain, "CHAIN").unwrap();
    assert!(missing(files.read(), &files.key));
    files.write([0xff, 0xfe], "KEY").unwrap();
    let error = files.read().unwrap_err();
    assert!(matches!(error, CertificateError::Unreadable { .. }));
    assert!(
        error.to_string().contains("chain.pem is no text"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn a_key_that_others_may_read_or_write_is_refused() {
    let files = Files::new().unwrap();
    files.write("CHAIN", "KEY").unwrap();
    for mode in [0o640, 0o620, 0o604, 0o602, 0o610, 0o601] {
        rights(&files.key, mode).unwrap();
        let path = files.key.clone();
        assert_eq!(
            files.read(),
            Err(CertificateError::KeyFileExposed { path }),
            "{mode:o}"
        );
    }
    rights(&files.key, 0o400).unwrap();
    rights(&files.chain, 0o644).unwrap();
    assert_eq!(files.read(), Ok(()));
}
