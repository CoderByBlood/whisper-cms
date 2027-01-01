//! Any change to the store file is detected before a secret is used (SC-002, FR-012), and each
//! kind of refusal is its own error.

use crate::support;

use adapter_secrets::{HEADER, MAX_FILE};
use application::secrets::{SecretsError, SecretsStore};
use support::{key, put, site, write_store};

/// The kind of the error `load` gives for the store file `bytes`.
fn refusal(bytes: &[u8]) -> Result<&'static str, String> {
    let site = site().map_err(|e| e.to_string())?;
    write_store(&site, bytes).map_err(|e| e.to_string())?;
    Ok(site
        .store
        .load(&key(1))
        .map_or_else(|error| error.kind(), |_| "opened"))
}

/// A store holding one secret, sealed with `key(1)`.
fn small_store() -> Result<Vec<u8>, String> {
    let site = site().map_err(|e| e.to_string())?;
    put(&site.store, &key(1), "production", "token", b"value").map_err(|e| e.to_string())?;
    std::fs::read(site.store_file()).map_err(|e| e.to_string())
}

#[test]
fn changing_any_byte_is_refused_by_the_part_it_is_in() {
    let original = small_store().unwrap();
    let version = 14..16;
    let check = 32..64;
    for index in 0..original.len() {
        for bit in [0x01, 0x80] {
            let mut bytes = original.clone();
            bytes[index] ^= bit;
            let kind = refusal(&bytes).unwrap();
            let expected: &[&str] = if version.contains(&index) {
                &["unsupported_version", "damaged"]
            } else if check.contains(&index) {
                &["wrong_key"]
            } else {
                &["damaged"]
            };
            assert!(
                expected.contains(&kind),
                "byte {index} bit {bit:#x}: {kind}, expected {expected:?}"
            );
        }
    }
}

#[test]
fn a_wrong_key_is_refused_before_decryption() {
    let site = site().unwrap();
    put(&site.store, &key(1), "production", "token", b"value").unwrap();
    assert_eq!(
        site.store.load(&key(2)).map(|_| ()),
        Err(SecretsError::WrongKey)
    );
    let check = site.store.head().unwrap().unwrap().check;
    assert!(check.matches(&key(1)) && !check.matches(&key(2)));
}

#[test]
fn a_newer_version_is_refused_with_its_number() {
    let mut bytes = small_store().unwrap();
    bytes[14..16].copy_from_slice(&7_u16.to_be_bytes());
    let site = site().unwrap();
    write_store(&site, &bytes).unwrap();
    let expected = Err(SecretsError::UnsupportedVersion { version: 7 });
    assert_eq!(site.store.load(&key(1)).map(|_| ()), expected);
    assert_eq!(site.store.head().map(drop), expected);
    let refused = put(&site.store, &key(1), "production", "other", b"v");
    assert_eq!(refused, expected);
    assert_eq!(std::fs::read(site.store_file()).unwrap(), bytes);
}

#[test]
fn a_truncated_extended_or_oversized_file_is_damaged() {
    let original = small_store().unwrap();
    for length in 0..original.len() {
        assert_eq!(
            refusal(&original[..length]).unwrap(),
            "damaged",
            "{length} bytes"
        );
    }
    let mut extended = original.clone();
    extended.push(0);
    assert_eq!(refusal(&extended).unwrap(), "damaged");
    // Larger than any store may be: only the first bytes past the limit are read.
    let large = site().unwrap();
    write_store(&large, &original).unwrap();
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(large.store_file())
        .unwrap();
    file.set_len(MAX_FILE + 4096).unwrap();
    let damaged = large.store.load(&key(1)).map(|secrets| secrets.len());
    assert!(
        matches!(&damaged, Err(SecretsError::Damaged { reason, .. }) if reason.contains("authentication tag")),
        "{damaged:?}"
    );
    // Not a store at all.
    let damaged = refusal(&[b'x'; HEADER + 64]).unwrap();
    assert_eq!(damaged, "damaged");
    let other = site().unwrap();
    write_store(&other, b"not a store").unwrap();
    let checked = other.store.head();
    assert!(
        matches!(&checked, Err(SecretsError::Damaged { reason, .. }) if reason.contains("not a WhisperCMS secrets store")),
        "{checked:?}"
    );
}

/// A version that there never was, and heads that end early, also in the file of version 1.
#[test]
fn a_head_that_is_no_head_is_damaged() {
    let site = site().unwrap();
    let mut zero = small_store().unwrap();
    zero[14..16].copy_from_slice(&[0, 0]);
    let old = include_bytes!("../fixtures/version-1.store");
    let cases = [&zero[..], &old[..14], &old[..40], &old[..72], &old[..87]];
    for bytes in cases {
        write_store(&site, bytes).unwrap();
        let head = site.store.head();
        assert!(
            matches!(head, Err(SecretsError::Damaged { .. })),
            "{head:?}"
        );
    }
}

/// Another store's ID in the head leads to no other contents, even with the right key.
#[test]
fn the_id_of_another_store_is_refused() {
    let site = site().unwrap();
    let mut bytes = small_store().unwrap();
    bytes[16..32].copy_from_slice(&[7; 16]);
    write_store(&site, &bytes).unwrap();
    assert!(site.store.head().is_ok());
    let loaded = site.store.load(&key(1)).map(|secrets| secrets.len());
    assert!(
        matches!(loaded, Err(SecretsError::Damaged { .. })),
        "{loaded:?}"
    );
}
