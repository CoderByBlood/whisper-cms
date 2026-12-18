//! The adapter's key sources against the `KeySource` conformance suites, and the errors of the
//! supplied sources (contracts/library-api.md "adapter-secrets").

use crate::support;

use std::path::Path;

use adapter_secrets::{
    AnyKeySource, EnvironmentKey, FileKey, KEY_VARIABLE, NewKeyError, PlatformKeys, generate_key,
    write_new_key,
};
use application::secrets::{KeySource, SecretsError};
use domain::secrets::{KeyCheck, ProtectionKey};
use testkit::conformance::key_source::{check_platform, check_supplied};

/// The check of `key`.
fn check(key: Result<ProtectionKey, SecretsError>) -> Result<KeyCheck, SecretsError> {
    key.map(|key| key.check())
}

/// Writes `text` to a new file at `path`, readable by its owner only.
fn private_file(path: &Path, text: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// A key file holding `key` in a new temporary directory.
fn key_file(key: &ProtectionKey) -> std::io::Result<(tempfile::TempDir, std::path::PathBuf)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("key");
    private_file(
        &path,
        format!("  {}\n", key.to_hex().expose().as_str()).as_bytes(),
    )?;
    Ok((directory, path))
}

#[test]
fn a_key_file_conforms_and_gives_its_key() {
    let key = support::key(9);
    let (_directory, path) = key_file(&key).unwrap();
    let source = FileKey::new(&path);
    check_supplied(&source).unwrap();
    assert_eq!(check(source.key()), Ok(key.check()));
    let any = AnyKeySource::File(source);
    check_supplied(&any).unwrap();
    assert_eq!(check(any.key_or_create()), Ok(key.check()));
}

#[test]
fn the_environment_key_conforms_and_gives_its_key() {
    let key = support::key(8);
    let text = key.to_hex().expose().to_string();
    let source = EnvironmentKey::from_variable(Some(text.clone()));
    check_supplied(&source).unwrap();
    assert_eq!(check(source.key()), Ok(key.check()));
    assert_eq!(format!("{source:?}"), "EnvironmentKey([redacted])");
    let any = AnyKeySource::Environment(EnvironmentKey::from_variable(Some(text.clone())));
    check_supplied(&any).unwrap();
    assert!(!format!("{any:?}").contains(&text));
}

#[test]
fn any_platform_source_conforms() {
    let site = tempfile::tempdir().unwrap();
    let keys = PlatformKeys::new(site.path())
        .with_service(&format!("WhisperCMS test any {}", std::process::id()));
    let any = AnyKeySource::Platform(keys.clone());
    let result = check_platform(&any);
    keys.forget().unwrap();
    result.unwrap();
}

#[test]
fn a_missing_or_unset_key_is_unavailable() {
    let directory = tempfile::tempdir().unwrap();
    let missing = FileKey::new(&directory.path().join("absent")).key();
    assert!(
        matches!(&missing, Err(SecretsError::KeyUnavailable { reason }) if reason.contains("cannot be read")),
        "{missing:?}"
    );
    let unset = EnvironmentKey::from_variable(None).key();
    assert!(
        matches!(&unset, Err(SecretsError::KeyUnavailable { reason }) if reason.contains(KEY_VARIABLE)),
        "{unset:?}"
    );
}

#[test]
fn a_key_that_is_not_64_hexadecimal_characters_is_invalid_and_names_its_origin() {
    let directory = tempfile::tempdir().unwrap();
    for (case, text) in [("short", &b"abcd"[..]), ("not UTF-8", &[0xFF; 64][..])] {
        let path = directory.path().join(case);
        private_file(&path, text).unwrap();
        let invalid = FileKey::new(&path).key();
        assert_eq!(
            invalid.map(|_| ()),
            Err(SecretsError::KeyInvalid {
                origin: path.display().to_string()
            }),
            "{case}"
        );
    }
    let invalid = EnvironmentKey::from_variable(Some("xyz".to_owned())).key();
    assert_eq!(
        invalid.map(|_| ()),
        Err(SecretsError::KeyInvalid {
            origin: KEY_VARIABLE.to_owned()
        })
    );
}

#[cfg(unix)]
#[test]
fn a_key_file_others_may_read_or_write_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let key = support::key(9);
    let (_directory, path) = key_file(&key).unwrap();
    for mode in [0o640, 0o604, 0o620, 0o602] {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(
            FileKey::new(&path).key().map(|_| ()),
            Err(SecretsError::KeyFileExposed { path: path.clone() }),
            "{mode:o}"
        );
    }
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
    assert_eq!(check(FileKey::new(&path).key()), Ok(key.check()));
}

#[test]
fn a_new_key_file_holds_a_new_key_and_is_never_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("site.key");
    let key = write_new_key(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, format!("{}\n", key.to_hex().expose().as_str()));
    assert_eq!(check(FileKey::new(&path).key()), Ok(key.check()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let again = write_new_key(&path);
    assert!(
        matches!(&again, Err(NewKeyError::Exists { path: p }) if *p == path),
        "{again:?}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    let message = again.err().map_or_default(|e| e.to_string());
    assert!(message.contains("never replaced"), "{message}");
}

#[test]
fn a_new_key_file_that_cannot_be_written_fails() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("absent").join("site.key");
    let failed = write_new_key(&path);
    assert!(
        matches!(&failed, Err(NewKeyError::Io { path: p, .. }) if *p == path),
        "{failed:?}"
    );
    let message = failed.err().map_or_default(|e| e.to_string());
    assert!(message.contains("cannot be written"), "{message}");
}

#[test]
fn generated_keys_differ() {
    assert_ne!(generate_key().check(), generate_key().check());
}
