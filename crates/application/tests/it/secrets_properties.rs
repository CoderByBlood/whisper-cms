//! Reads never cross environments (SC-005, FR-009), for any site environments and any secrets.

use std::collections::BTreeSet;

use application::secrets::{
    NewSecret, SecretsError, SiteEnvironments, TrustedReader, read_secret, set_secret,
};
use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use proptest::prelude::*;
use testkit::fakes::{FakeKeySource, FakeMetrics, FakeSecretsStore};

/// Up to five environment names and up to six secrets, each stored in some of them.
fn site() -> impl Strategy<Value = (Vec<String>, Vec<(String, BTreeSet<usize>)>)> {
    let environments = proptest::collection::btree_set("[a-z][a-z0-9-]{0,7}", 1..=5);
    environments.prop_flat_map(|environments| {
        let count = environments.len();
        let stored = proptest::collection::btree_set(0..count, 0..=count);
        let secrets = proptest::collection::btree_map("[a-z][a-z0-9._-]{0,11}", stored, 0..=6);
        (
            Just(environments.into_iter().collect::<Vec<_>>()),
            secrets.prop_map(|secrets| secrets.into_iter().collect::<Vec<_>>()),
        )
    })
}

/// The value stored for `name` in `environment`: different in every environment.
fn value(environment: &str, name: &str) -> Vec<u8> {
    format!("{environment}/{name}").into_bytes()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn each_environment_reads_only_its_own_value((names, secrets) in site()) {
        let store = FakeSecretsStore::default();
        let keys = FakeKeySource::platform();
        let metrics = FakeMetrics::default();
        let environments: Vec<EnvironmentName> =
            names.iter().map(|n| EnvironmentName::new(n.as_str()).unwrap()).collect();
        for (name, stored) in &secrets {
            for &index in stored {
                let new = NewSecret {
                    environment: &names[index],
                    name: SecretName::new(name.as_str()).unwrap(),
                    value: SecretValue::new(value(&names[index], name)).unwrap(),
                    now: Timestamp::UNIX_EPOCH,
                };
                set_secret(&store, &keys, &metrics, SiteEnvironments::Defined(&environments), new).unwrap();
            }
        }
        for (name, stored) in &secrets {
            let secret = SecretName::new(name.as_str()).unwrap();
            for (index, environment) in environments.iter().enumerate() {
                let read = read_secret(
                    &store, &keys, &metrics, TrustedReader::GitRemote, environment, &secret,
                )
                .map(|value| value.expose().to_vec());
                if stored.contains(&index) {
                    prop_assert_eq!(read, Ok(value(&names[index], name)));
                } else {
                    prop_assert_eq!(
                        read,
                        Err(SecretsError::Missing {
                            environment: environment.clone(),
                            name: secret.clone(),
                        })
                    );
                }
            }
        }
    }
}
