//! The store file under concurrent writers, and its permissions (research R3, R4; FR-005, FR-008).
//! The warning for a store others may read is asserted in `redaction.rs`, which captures events
//! in a test binary of its own.

use crate::support;

use std::path::PathBuf;
use std::process::Command;

use adapter_secrets::FileSecretsStore;
use application::secrets::SecretsStore;
use support::{key, put, site};

/// The variable that tells this binary it runs as a writer process of a test.
const WRITER: &str = "WHISPER_STORE_WRITER";

/// How many secrets each writer adds.
const EACH: usize = 10;

#[test]
fn concurrent_writers_in_threads_all_land() {
    let site = site().unwrap();
    let directory = site.path().to_path_buf();
    let writers: Vec<_> = (0..4)
        .map(|writer| {
            let directory = directory.clone();
            std::thread::spawn(move || {
                let store = FileSecretsStore::new(&directory);
                (0..EACH)
                    .map(|i| {
                        put(
                            &store,
                            &key(1),
                            "production",
                            &format!("t{writer}.{i}"),
                            b"v",
                        )
                    })
                    .collect::<Result<Vec<()>, _>>()
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap().unwrap();
    }
    assert_eq!(site.store.load(&key(1)).unwrap().len(), 4 * EACH);
}

/// Run by `concurrent_writers_in_processes_all_land` as a writer process: adds its secrets to the
/// store of the site the variable names. Does nothing in a normal test run.
#[test]
fn writer_adds_its_secrets() {
    if let Ok(task) = std::env::var(WRITER) {
        let (writer, directory) = task.split_once(':').unwrap();
        let store = FileSecretsStore::new(&PathBuf::from(directory));
        for i in 0..EACH {
            put(
                &store,
                &key(1),
                "production",
                &format!("p{writer}.{i}"),
                b"v",
            )
            .unwrap();
        }
    }
}

#[test]
fn concurrent_writers_in_processes_all_land() {
    let site = site().unwrap();
    let children: Vec<_> = (0..4)
        .map(|writer| {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "store::writer_adds_its_secrets",
                    "--test-threads=1",
                ])
                .env(WRITER, format!("{writer}:{}", site.path().display()))
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    assert_eq!(site.store.load(&key(1)).unwrap().len(), 4 * EACH);
}

#[cfg(unix)]
#[test]
fn the_store_and_its_directory_are_private_to_their_owner() {
    use std::os::unix::fs::PermissionsExt;
    let site = site().unwrap();
    put(&site.store, &key(1), "production", "a", b"v").unwrap();
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&site.path().join("secrets")), 0o700);
    assert_eq!(mode(&site.store_file()), 0o600);
    assert_eq!(mode(&site.path().join("secrets").join("lock")), 0o600);
    // A store made readable by others is still read (the key protects it) and rewritten private.
    std::fs::set_permissions(site.store_file(), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(site.store.load(&key(1)).unwrap().len(), 1);
    put(&site.store, &key(1), "production", "b", b"v").unwrap();
    assert_eq!(mode(&site.store_file()), 0o600);
}

#[test]
fn a_store_in_a_directory_that_cannot_be_created_is_an_io_error() {
    let site = site().unwrap();
    std::fs::write(site.path().join("secrets"), b"a file").unwrap();
    let failed = put(&site.store, &key(1), "production", "a", b"v");
    assert!(
        matches!(&failed, Err(application::secrets::SecretsError::Io { .. })),
        "{failed:?}"
    );
    // On Unix a path through a file is an error; Windows reports such a path as missing.
    if cfg!(unix) {
        let exists = site.store.exists();
        assert!(
            matches!(&exists, Err(application::secrets::SecretsError::Io { .. })),
            "{exists:?}"
        );
        let loaded = site.store.load(&key(1)).map(|secrets| secrets.len());
        assert!(
            matches!(&loaded, Err(application::secrets::SecretsError::Io { .. })),
            "{loaded:?}"
        );
    }
}

#[test]
fn a_store_that_cannot_be_read_is_an_io_error() {
    let site = site().unwrap();
    std::fs::create_dir_all(site.store_file()).unwrap();
    let loaded = site.store.load(&key(1)).map(|secrets| secrets.len());
    assert!(
        matches!(&loaded, Err(application::secrets::SecretsError::Io { .. })),
        "{loaded:?}"
    );
}

/// A site path the platform refuses (here, one holding a NUL byte, which no platform accepts) is
/// an I/O error wherever the store is used, including when the `set` use case asks whether a
/// store exists yet.
#[test]
fn a_store_at_a_path_the_platform_refuses_is_an_io_error() {
    use application::secrets::{NewSecret, SecretsError, SiteEnvironments, set_secret};
    let site = tempfile::tempdir().unwrap();
    let store = FileSecretsStore::new(&site.path().join("bad\0name"));
    let exists = store.exists();
    assert!(
        matches!(&exists, Err(SecretsError::Io { .. })),
        "{exists:?}"
    );
    let loaded = store.load(&key(1)).map(|secrets| secrets.len());
    assert!(
        matches!(&loaded, Err(SecretsError::Io { .. })),
        "{loaded:?}"
    );
    let environments = [domain::configuration::EnvironmentName::new("production").unwrap()];
    let set = set_secret(
        &store,
        &adapter_secrets::EnvironmentKey::from_variable(Some("ab".repeat(32))),
        &testkit::fakes::FakeMetrics::default(),
        SiteEnvironments::Defined(&environments),
        NewSecret {
            environment: "production",
            name: domain::secrets::SecretName::new("token").unwrap(),
            value: domain::secrets::SecretValue::new(b"v".to_vec()).unwrap(),
            now: jiff::Timestamp::UNIX_EPOCH,
        },
    );
    assert!(
        matches!(set, Err(SecretsError::Io { .. })),
        "setting a secret there is not an I/O error"
    );
}
