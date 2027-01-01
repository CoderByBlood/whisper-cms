//! The store file format, through the public store (data-model.md "Store file"; research R1, R2).

use crate::support;

use adapter_secrets::{FileSecretsStore, HEADER, VERSION};
use application::secrets::{SecretsError, SecretsStore};
use domain::secrets::StoreId;
use support::{body, contents, entry, key, put, sealed, site, write_store};
use testkit::conformance::secrets_store::{Change, apply};

#[test]
fn the_conformance_suite_holds_for_the_file_store() {
    let site = site().unwrap();
    testkit::conformance::secrets_store::check(&site.store).unwrap();
}

#[test]
fn stores_of_every_size_round_trip() {
    let site = site().unwrap();
    let key = key(1);
    // An empty store.
    apply(&site.store, &key, &key, Change::Nothing).unwrap();
    assert_eq!(contents(&site.store.load(&key).unwrap()), vec![]);
    // One-byte and 64 KiB values.
    put(&site.store, &key, "production", "a", b"x").unwrap();
    let large = vec![0xA5; 64 * 1024];
    put(&site.store, &key, "staging", "b", &large).unwrap();
    assert_eq!(
        contents(&site.store.load(&key).unwrap()),
        vec![
            ("production".to_owned(), "a".to_owned(), b"x".to_vec()),
            ("staging".to_owned(), "b".to_owned(), large),
        ]
    );
    assert_eq!(
        site.store.load(&key).unwrap().records()[0]
            .changed
            .as_second(),
        1_800_000_000
    );
}

#[test]
fn a_full_store_round_trips() {
    // 1,023 secrets written by hand, then the 1,024th through the store, which reseals them all.
    let site = site().unwrap();
    let key = key(1);
    let entries: Vec<Vec<u8>> = (0..1023)
        .map(|i| entry("production", &format!("s{i:04}"), 1, 0, b"v"))
        .collect();
    write_store(&site, &sealed(&body(1023, &entries), &key, 1)).unwrap();
    put(&site.store, &key, "production", "z", b"last").unwrap();
    let again = FileSecretsStore::new(site.path());
    let secrets = again.load(&key).unwrap();
    assert_eq!(secrets.len(), 1024);
    assert_eq!(
        contents(&secrets).last(),
        Some(&("production".to_owned(), "z".to_owned(), b"last".to_vec()))
    );
}

#[test]
fn the_file_holds_no_name_or_value_in_readable_form() {
    let site = site().unwrap();
    let key = key(1);
    put(
        &site.store,
        &key,
        "production",
        "git.remote.token",
        b"hunter2-s3cr3t",
    )
    .unwrap();
    let bytes = std::fs::read(site.store_file()).unwrap();
    for needle in [&b"hunter2"[..], b"git.remote.token", b"production"] {
        assert!(
            !bytes.windows(needle.len()).any(|w| w == needle),
            "the store contains {:?}",
            String::from_utf8_lossy(needle)
        );
    }
    assert!(bytes.starts_with(b"WHISPERSECRETS\x00\x02"));
    assert_eq!(VERSION, 2);
}

#[test]
fn every_write_uses_a_new_nonce() {
    let site = site().unwrap();
    let key = key(1);
    put(&site.store, &key, "production", "a", b"same").unwrap();
    let first = std::fs::read(site.store_file()).unwrap();
    apply(&site.store, &key, &key, Change::Nothing).unwrap();
    let second = std::fs::read(site.store_file()).unwrap();
    assert_eq!(first.len(), second.len());
    assert_ne!(first[HEADER - 24..HEADER], second[HEADER - 24..HEADER]);
    assert_ne!(first[HEADER..], second[HEADER..]);
}

#[test]
fn a_hand_built_store_of_the_documented_format_opens() {
    let site = site().unwrap();
    let key = key(3);
    let file = sealed(
        &body(
            2,
            &[
                entry("production", "a", 1_700_000_000, 5, b"one"),
                entry("staging", "b", -10, 999_999_999, b"two"),
            ],
        ),
        &key,
        2,
    );
    write_store(&site, &file).unwrap();
    let head = site.store.head().unwrap().unwrap();
    assert_eq!(head.id, Some(StoreId::from_bytes([9; 16])));
    assert!(head.check.matches(&key));
    let secrets = site.store.load(&key).unwrap();
    assert_eq!(
        contents(&secrets),
        vec![
            ("production".to_owned(), "a".to_owned(), b"one".to_vec()),
            ("staging".to_owned(), "b".to_owned(), b"two".to_vec()),
        ]
    );
    let times = |secrets: &domain::secrets::Secrets| -> Vec<i128> {
        secrets
            .records()
            .iter()
            .map(|r| r.changed.as_nanosecond())
            .collect()
    };
    let expected = vec![1_700_000_000_000_000_005, -9_000_000_001];
    assert_eq!(times(&secrets), expected);
    // Resealed by the store, times before 1970 with a fraction of a second keep their value.
    apply(&site.store, &key, &key, Change::Nothing).unwrap();
    assert_eq!(times(&site.store.load(&key).unwrap()), expected);
}

#[test]
fn an_authentic_body_that_is_not_a_valid_set_is_damaged() {
    let key = key(3);
    let good = entry("production", "a", 1, 0, b"v");
    let too_many: Vec<Vec<u8>> = (0..1025)
        .map(|i| entry("production", &format!("s{i}"), 1, 0, b"v"))
        .collect();
    let mut truncated_value = entry("production", "a", 1, 0, b"value");
    truncated_value.truncate(truncated_value.len() - 2);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("no count", vec![0, 0]),
        (
            "fewer entries than counted",
            body(2, std::slice::from_ref(&good)),
        ),
        ("bytes after the entries", {
            let mut bytes = body(1, std::slice::from_ref(&good));
            bytes.push(0);
            bytes
        }),
        ("a truncated environment", body(1, &[vec![0, 10, b'p']])),
        (
            "a truncated name",
            body(1, &[[&[0_u8, 1, b'p'][..], &[0, 9, b'a']].concat()]),
        ),
        (
            "no seconds",
            body(
                1,
                &[[&[0_u8, 1, b'p'][..], &[0, 1, b'a'], &[0; 4]].concat()],
            ),
        ),
        (
            "no nanoseconds",
            body(
                1,
                &[[&[0_u8, 1, b'p'][..], &[0, 1, b'a'], &[0; 8], &[0; 2]].concat()],
            ),
        ),
        (
            "no value length",
            body(
                1,
                &[[&[0_u8, 1, b'p'][..], &[0, 1, b'a'], &[0; 12], &[0; 2]].concat()],
            ),
        ),
        ("a truncated value", body(1, &[truncated_value])),
        (
            "a bad environment",
            body(1, &[entry("Production", "a", 1, 0, b"v")]),
        ),
        (
            "a bad name",
            body(1, &[entry("production", "A", 1, 0, b"v")]),
        ),
        (
            "an empty value",
            body(1, &[entry("production", "a", 1, 0, b"")]),
        ),
        (
            "nanoseconds out of range",
            body(1, &[entry("production", "a", 1, 1_000_000_000, b"v")]),
        ),
        (
            "nanoseconds beyond i32",
            body(1, &[entry("production", "a", 1, u32::MAX, b"v")]),
        ),
        (
            "a time out of range",
            body(1, &[entry("production", "a", i64::MAX, 0, b"v")]),
        ),
        (
            "text that is not UTF-8",
            body(
                1,
                &[[
                    &[0_u8, 1, 0xFF][..],
                    &[0, 1, b'a'],
                    &[0; 12],
                    &[0, 0, 0, 1, 1],
                ]
                .concat()],
            ),
        ),
        ("more than 1,024 secrets", body(1025, &too_many)),
    ];
    for (case, bytes) in cases {
        let site = site().unwrap();
        write_store(&site, &sealed(&bytes, &key, 1)).unwrap();
        let opened = site.store.load(&key).map(|secrets| secrets.len());
        assert!(
            matches!(&opened, Err(SecretsError::Damaged { reason, .. }) if reason.contains("authentic but")),
            "{case}: {opened:?}"
        );
    }
}

/// Made by the program of 2026-12-31, whose format had no ID: `first value` and `second value` for production,
/// sealed with the key of 32 bytes `0xAB`.
const VERSION_1: &[u8] = include_bytes!("../fixtures/version-1.store");

#[test]
fn a_store_of_version_1_opens_and_gets_an_id_with_its_next_change() {
    let site = site().unwrap();
    let key = key(0xAB);
    write_store(&site, VERSION_1).unwrap();
    let head = site.store.head().unwrap().unwrap();
    assert_eq!(head.id, None);
    assert!(head.check.matches(&key));
    let expected = vec![
        (
            "production".to_owned(),
            "git.remote.token".to_owned(),
            b"first value".to_vec(),
        ),
        (
            "production".to_owned(),
            "service.key".to_owned(),
            b"second value".to_vec(),
        ),
    ];
    assert_eq!(contents(&site.store.load(&key).unwrap()), expected);
    apply(&site.store, &key, &key, Change::Nothing).unwrap();
    let id = site.store.head().unwrap().unwrap().id;
    assert!(id.is_some());
    assert_eq!(contents(&site.store.load(&key).unwrap()), expected);
    apply(&site.store, &key, &key, Change::Nothing).unwrap();
    assert_eq!(site.store.head().unwrap().unwrap().id, id);
}
