//! The key files that WhisperCMS makes by itself (specs/088-one-key-file; FR-001 to FR-005, FR-010, FR-012).

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use adapter_secrets::{AnyKeySource, FileSecretsStore, KEY_VARIABLE, StandardKeys};
use application::secrets::{
    KeySource, NewSecret, SecretsError, SecretsStore, SiteEnvironments, list_secrets, rekey,
    set_secret,
};
use domain::secrets::{ProtectionKey, SecretName, SecretValue, StoreId};
use support::key;
use testkit::conformance::key_source::check_making;
use testkit::fakes::FakeMetrics;

/// A site and the folder of its user's keys, which is not there yet.
struct Place {
    folder: tempfile::TempDir,
}

impl Place {
    fn new() -> std::io::Result<Self> {
        let folder = tempfile::tempdir()?;
        fs::create_dir(folder.path().join("site"))?;
        Ok(Self { folder })
    }

    fn site(&self) -> PathBuf {
        self.folder.path().join("site")
    }

    fn folder(&self) -> PathBuf {
        self.folder.path().join("data").join("keys")
    }

    fn keys(&self) -> StandardKeys {
        StandardKeys::new(Some(self.folder()), &self.site())
    }

    fn store(&self) -> FileSecretsStore {
        FileSecretsStore::new(&self.site())
    }

    /// The names of the files in the folder of the keys, in order.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.folder())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Stores a secret named `name`.
    fn set(&self, name: &str) -> Result<Option<String>, SecretsError> {
        set(&self.store(), &self.keys(), name)
    }

    /// How many secrets there are.
    fn count(&self) -> Result<usize, SecretsError> {
        let records = list_secrets(&self.store(), &self.keys(), &FakeMetrics::default());
        records.map(|records| records.len())
    }
}

fn set(
    store: &FileSecretsStore,
    keys: &StandardKeys,
    name: &str,
) -> Result<Option<String>, SecretsError> {
    let secret = NewSecret {
        environment: "production",
        name: SecretName::new(name).map_err(|_| SecretsError::WrongKey)?,
        value: SecretValue::new(vec![1]).map_err(|_| SecretsError::WrongKey)?,
        now: jiff::Timestamp::UNIX_EPOCH,
    };
    let metrics = FakeMetrics::default();
    set_secret(store, keys, &metrics, SiteEnvironments::Unknown, secret)
}

const ID: StoreId = StoreId::from_bytes([0xAB; 16]);

/// Why `result` failed, for people.
fn reason<T>(result: Result<T, SecretsError>) -> String {
    result.err().map_or_default(|error| error.to_string())
}

#[test]
fn key_files_conform() {
    check_making(&Place::new().unwrap().keys()).unwrap();
    check_making(&AnyKeySource::Standard(Place::new().unwrap().keys())).unwrap();
}

#[test]
fn a_key_file_is_its_owners_alone_named_after_its_store_and_holds_one_key() {
    let place = Place::new().unwrap();
    let made = place.keys().create(ID).unwrap();
    let file = place.folder().join(format!("{}.key", "ab".repeat(16)));
    assert_eq!(made.place, Some(file.display().to_string()));
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text, format!("{}\n", made.key.to_hex().expose().as_str()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let rights = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(rights(&file), 0o600);
        assert_eq!(rights(&place.folder()), 0o700);
    }
    #[cfg(windows)]
    assert_eq!(
        adapter_secrets::Privacy::default().rights(&file),
        adapter_secrets::Rights::Private
    );
    // A second key is never made in its place.
    assert!(reason(place.keys().create(ID)).contains("cannot be written"));
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn a_file_in_the_keys_place_that_is_no_key_is_an_error_and_stays() {
    let place = Place::new().unwrap();
    place.set("a").unwrap();
    let name = place.files().remove(0);
    let file = place.folder().join(name);
    fs::write(&file, "my notes").unwrap();
    let refused = place.set("b");
    assert!(
        matches!(refused, Err(SecretsError::KeyInvalid { .. })),
        "{refused:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "my notes");
}

#[test]
fn without_a_home_directory_there_is_no_key_and_two_ways_are_named() {
    let site = tempfile::tempdir().unwrap();
    let keys = StandardKeys::new(None, site.path());
    for reason in [
        reason(keys.key(Some(ID))),
        reason(keys.create(ID)),
        reason(keys.stage(ID)),
        reason(keys.pending(ID)),
        reason(keys.promote(ID)),
    ] {
        assert!(reason.contains("secrets.key_file"), "{reason}");
        assert!(reason.contains(KEY_VARIABLE), "{reason}");
    }
}

#[test]
fn a_missing_key_names_its_place_and_an_early_store_says_where_its_key_may_be() {
    let place = Place::new().unwrap();
    let missing = reason(place.keys().key(Some(ID)));
    let file = place.folder().join(format!("{ID}.key"));
    assert!(missing.contains(&file.display().to_string()), "{missing}");
    assert!(missing.contains("user"), "{missing}");
    let early = reason(place.keys().key(None));
    for words in [
        "Keychain",
        "Credential Manager",
        "Secret Service",
        "enter the secrets again",
    ] {
        assert!(early.contains(words), "{early}");
    }
}

#[test]
fn a_folder_that_cannot_be_written_or_read_stops_before_a_store_is_made() {
    let place = Place::new().unwrap();
    // A file is where the folder should be.
    fs::write(place.folder.path().join("data"), "a file").unwrap();
    assert!(reason(place.set("a")).contains("cannot be written"));
    assert_eq!(place.store().head(), Ok(None));
    // A folder is where a pending key should be.
    let place = Place::new().unwrap();
    place.set("a").unwrap();
    let id = place.store().head().unwrap().unwrap().id.unwrap();
    let pending = place.folder().join(format!("{id}.pending"));
    fs::create_dir(&pending).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&pending, fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert!(reason(place.keys().pending(id)).contains("cannot be read"));
    assert!(reason(place.keys().stage(id)).contains("cannot be written"));
    // And where the current one should be, when the pending one takes its place.
    let other = StoreId::from_bytes([3; 16]);
    place.keys().stage(other).unwrap();
    let current = place.folder().join(format!("{other}.key"));
    fs::create_dir(&current).unwrap();
    fs::write(current.join("full"), "").unwrap();
    assert!(reason(place.keys().promote(other)).contains("cannot be written"));
}

#[test]
fn a_pending_key_that_is_none_is_refused() {
    let place = Place::new().unwrap();
    place.keys().stage(ID).unwrap();
    fs::write(place.folder().join(format!("{ID}.pending")), "half a k").unwrap();
    let refused = place.keys().pending(ID).map(|key| key.is_some());
    assert!(
        matches!(refused, Err(SecretsError::KeyInvalid { .. })),
        "{refused:?}"
    );
}

#[test]
fn a_moved_site_keeps_its_key_and_a_new_one_in_its_place_gets_another() {
    let place = Place::new().unwrap();
    place.set("a").unwrap();
    let moved = place.folder.path().join("moved");
    fs::rename(place.site(), &moved).unwrap();
    fs::create_dir(place.site()).unwrap();
    let keys = StandardKeys::new(Some(place.folder()), &moved);
    let store = FileSecretsStore::new(&moved);
    let metrics = FakeMetrics::default();
    assert_eq!(
        list_secrets(&store, &keys, &metrics).map(|all| all.len()),
        Ok(1)
    );
    assert!(place.set("b").unwrap().is_some());
    assert_eq!(place.files().len(), 2);
    assert_eq!(
        list_secrets(&store, &keys, &metrics).map(|all| all.len()),
        Ok(1)
    );
    assert_eq!(place.count(), Ok(1));
}

/// The steps of a change, each done for real, and then nothing more (research R4).
#[test]
fn a_change_that_stopped_after_any_step_is_finished_by_the_next_use() {
    for step in 0..=3 {
        let place = Place::new().unwrap();
        place.set("a").unwrap();
        let (store, keys) = (place.store(), place.keys());
        let id = store.head().unwrap().unwrap().id.unwrap();
        let old = keys.key(Some(id)).unwrap();
        if step > 0 {
            let new = keys.stage(id).unwrap().key;
            if step > 1 {
                let lock = store.lock().unwrap();
                let secrets = store.load(&old).unwrap();
                store.save(&lock, id, &new, &secrets).unwrap();
            }
            if step > 2 {
                fs::remove_file(place.folder().join(format!("{id}.key"))).unwrap();
            }
        }
        assert_eq!(place.count(), Ok(1), "{step}");
        place.set("b").unwrap();
        assert!(
            rekey(&store, &keys, &FakeMetrics::default(), None)
                .unwrap()
                .is_some()
        );
        assert_eq!(place.count(), Ok(2), "{step}");
        assert_eq!(place.files(), [format!("{id}.key")], "{step}");
        assert_eq!(store.load(&old).map(drop), Err(SecretsError::WrongKey));
    }
}

/// The variable that tells this binary it runs as a process that changes keys until it is ended.
const CHANGER: &str = "WHISPER_KEY_CHANGER";

#[test]
fn changes_its_key_until_it_is_ended() {
    if let Ok(folder) = std::env::var(CHANGER) {
        let folder = Path::new(&folder);
        let keys = StandardKeys::new(Some(folder.join("data").join("keys")), &folder.join("site"));
        let store = FileSecretsStore::new(&folder.join("site"));
        println!("begins");
        loop {
            rekey(&store, &keys, &FakeMetrics::default(), None).unwrap();
        }
    }
}

#[test]
fn a_process_that_is_ended_while_it_changes_the_key_loses_nothing() {
    use std::io::{BufRead, BufReader};
    let place = Place::new().unwrap();
    place.set("a").unwrap();
    for turn in 0..20 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "standard_keys::changes_its_key_until_it_is_ended",
                "--nocapture",
            ])
            .env(CHANGER, place.folder.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let begun = lines
            .map_while(Result::ok)
            .any(|line| line.contains("begins"));
        assert!(begun);
        std::thread::sleep(std::time::Duration::from_millis(turn * 3));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(place.count(), Ok(1), "{turn}");
    }
}

/// SC-004: ten first secrets at the same moment, a hundred times.
#[test]
fn ten_first_secrets_at_once_make_one_key() {
    for turn in 0..100 {
        let place = Place::new().unwrap();
        let made: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..10)
                .map(|i| {
                    let place = &place;
                    scope.spawn(move || place.set(&format!("s{i}")))
                })
                .collect();
            threads
                .into_iter()
                .map(|thread| thread.join().unwrap().unwrap())
                .collect()
        });
        assert_eq!(made.iter().flatten().count(), 1, "{turn}");
        assert_eq!(place.files().len(), 1, "{turn}");
        assert_eq!(place.count(), Ok(10), "{turn}");
    }
}

#[test]
fn a_key_that_another_process_made_is_found() {
    let place = Place::new().unwrap();
    let made = place.keys().create(ID).unwrap().key;
    let again = StandardKeys::new(Some(place.folder()), &place.site());
    let found: ProtectionKey = again.key(Some(ID)).unwrap();
    assert_eq!(found.check(), made.check());
    assert_ne!(found.check(), key(1).check());
}
