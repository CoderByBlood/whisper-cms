//! Opening a store of 1,000 secrets and reading one meet SC-003: under 100 ms to open and under 1 ms to read from
//! the open set.

use std::time::{Duration, Instant};

use adapter_secrets::EnvironmentKey;
use application::secrets::{SecretsStore, TrustedReader, read_secret};
use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue, Secrets};
use support::{key, site};
use testkit::fakes::FakeMetrics;

use crate::support;

#[test]
fn a_thousand_secrets_open_and_read_within_sc_003() {
    let site = site().unwrap();
    let key = key(0xAB);
    let production = EnvironmentName::new("production").unwrap();
    let mut many = Secrets::default();
    for i in 0..1000 {
        let name = SecretName::new(format!("service{i:04}.token")).unwrap();
        let value = SecretValue::new(vec![b'v'; 256]).unwrap();
        many.set(production.clone(), name, value, jiff::Timestamp::UNIX_EPOCH)
            .unwrap();
    }
    let lock = site.store.lock().unwrap();
    site.store
        .save(&lock, site.store.new_id(), &key, &many)
        .unwrap();
    drop(lock);
    let wanted = SecretName::new("service0500.token").unwrap();
    let started = Instant::now();
    let secrets = site.store.load(&key).unwrap();
    let open = started.elapsed();
    let started = Instant::now();
    let value = secrets.get(&production, &wanted).map(|v| v.expose().len());
    let read = started.elapsed();
    assert_eq!(value, Some(256));
    assert!(open < Duration::from_millis(100), "opened in {open:?}");
    assert!(read < Duration::from_millis(1), "read in {read:?}");
    // Through the use case, which opens the store for each read.
    let keys = EnvironmentKey::from_variable(Some(
        "abababababababababababababababababababababababababababababababab".to_owned(),
    ));
    let started = Instant::now();
    let value = read_secret(
        &site.store,
        &keys,
        &FakeMetrics::default(),
        TrustedReader::GitRemote,
        &production,
        &wanted,
    )
    .unwrap();
    let whole = started.elapsed();
    assert_eq!(value.expose().len(), 256);
    assert!(
        whole < Duration::from_millis(100),
        "read_secret in {whole:?}"
    );
}
