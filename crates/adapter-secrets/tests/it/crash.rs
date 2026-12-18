//! A crash at any step of writing leaves a store that opens with the old or the new contents
//! (SC-006, FR-005), and a copied store opens elsewhere with the same key (Principle IV, research
//! R12).

use crate::support;

use adapter_secrets::{FileSecretsStore, Interruption};
use application::secrets::{SecretsError, SecretsStore};
use support::{contents, interrupted, key, put, site};

#[test]
fn an_update_stopped_at_any_step_leaves_the_old_or_the_new_store() {
    for (step, survives) in [
        (Interruption::AfterWrite, &b"old"[..]),
        (Interruption::AfterSync, b"old"),
        (Interruption::AfterRename, b"new"),
    ] {
        let site = site().unwrap();
        put(&site.store, &key(1), "production", "token", b"old").unwrap();
        let stopped = put(
            &interrupted(&site, step),
            &key(1),
            "production",
            "token",
            b"new",
        );
        assert!(
            matches!(&stopped, Err(SecretsError::Io { reason, .. }) if reason.contains("interrupted")),
            "{step:?}: {stopped:?}"
        );
        let reopened = FileSecretsStore::new(site.path()).load(&key(1)).unwrap();
        assert_eq!(
            contents(&reopened),
            vec![(
                "production".to_owned(),
                "token".to_owned(),
                survives.to_vec()
            )],
            "{step:?}"
        );
        // The next update works, and nothing but the store and its lock is left behind.
        put(&site.store, &key(1), "production", "token", b"next").unwrap();
        let mut left: Vec<String> = std::fs::read_dir(site.path().join("secrets"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["lock", "store"], "{step:?}");
    }
}

#[test]
fn the_first_update_stopped_before_the_rename_leaves_no_store() {
    let site = site().unwrap();
    let stopped = put(
        &interrupted(&site, Interruption::AfterSync),
        &key(1),
        "production",
        "token",
        b"v",
    );
    assert!(stopped.is_err());
    assert_eq!(site.store.exists(), Ok(false));
    assert_eq!(site.store.load(&key(1)).map(|s| s.len()), Ok(0));
}

#[test]
fn a_copied_store_opens_elsewhere_with_the_same_key() {
    let original = site().unwrap();
    put(&original.store, &key(1), "production", "token", b"value").unwrap();
    let restored = site().unwrap();
    std::fs::create_dir(restored.path().join("secrets")).unwrap();
    std::fs::copy(original.store_file(), restored.store_file()).unwrap();
    assert_eq!(
        contents(&restored.store.load(&key(1)).unwrap()),
        vec![(
            "production".to_owned(),
            "token".to_owned(),
            b"value".to_vec()
        )]
    );
    assert_eq!(
        restored.store.load(&key(2)).map(|_| ()),
        Err(SecretsError::WrongKey)
    );
}
