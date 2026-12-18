//! Opening a store of 1,000 secrets and reading one meet SC-003: under 100 ms to open and under
//! 1 ms to read from the open set. The bounds are SC-003's in builds without debug assertions and
//! ten times them otherwise; feature 10's benchmarks take over measuring.

use crate::support;

use std::time::{Duration, Instant};

use adapter_secrets::EnvironmentKey;
use application::secrets::{SecretsStore, TrustedReader, read_secret};
use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue};
use support::{key, site};
use testkit::fakes::FakeMetrics;

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

#[test]
fn a_thousand_secrets_open_and_read_within_sc_003() {
    let site = site().unwrap();
    let key = key(0xAB);
    let production = EnvironmentName::new("production").unwrap();
    site.store
        .update(&key, &key, |secrets| {
            for i in 0..1000 {
                let name = SecretName::new(format!("service{i:04}.token")).unwrap();
                let value = SecretValue::new(vec![b'v'; 256]).unwrap();
                secrets
                    .set(production.clone(), name, value, jiff::Timestamp::UNIX_EPOCH)
                    .unwrap();
            }
            Ok(())
        })
        .unwrap();
    let wanted = SecretName::new("service0500.token").unwrap();
    let mut open = Duration::MAX;
    let mut read = Duration::MAX;
    // The best of five, so a busy machine does not fail the test.
    for _ in 0..5 {
        let started = Instant::now();
        let secrets = site.store.load(&key).unwrap();
        open = open.min(started.elapsed());
        let started = Instant::now();
        let value = secrets.get(&production, &wanted).map(|v| v.expose().len());
        read = read.min(started.elapsed());
        assert_eq!(value, Some(256));
    }
    assert!(
        open < Duration::from_millis(100) * SLACK,
        "opened in {open:?}"
    );
    assert!(read < Duration::from_millis(1) * SLACK, "read in {read:?}");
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
        whole < Duration::from_millis(100) * SLACK,
        "read_secret in {whole:?}"
    );
}
