//! No value or key reaches telemetry, an error, or the store file in readable form (SC-001,
//! FR-015, FR-019), with the real adapters. In a test binary of its own, so the capture does not
//! race with tests that run without a subscriber (docs/contributing/observability.md).

#[path = "it/support/mod.rs"]
#[expect(dead_code, reason = "this test uses only part of the support module")]
mod support;

use adapter_secrets::{EnvironmentKey, FileKey, StandardKeys};
use application::secrets::{
    KeySource, NewSecret, SecretsError, SiteEnvironments, TrustedReader, list_secrets, read_secret,
    rekey, remove_secret, set_secret,
};
use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use support::site;

const VALUE: &str = "hunter2-correct-horse-battery";
const KEY: &str = "abababababababababababababababababababababababababababababababab";
const NEW_KEY: &str = "1212121212121212121212121212121212121212121212121212121212121212";

/// Asserts `text` holds no value and no key.
fn assert_clean(what: &str, text: &str) {
    for needle in [VALUE, KEY, NEW_KEY] {
        assert!(!text.contains(needle), "{what} contains a secret: {text}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one sweep over every operation and failure, in order"
)]
fn no_value_or_key_reaches_telemetry_errors_or_the_file() {
    let site = site().unwrap();
    let production = EnvironmentName::new("production").unwrap();
    let staging = EnvironmentName::new("staging").unwrap();
    let token = SecretName::new("git.remote.token").unwrap();
    let keys = EnvironmentKey::from_variable(Some(KEY.to_owned()));
    let wrong = EnvironmentKey::from_variable(Some(NEW_KEY.to_owned()));
    let key_file = site
        .path()
        .parent()
        .unwrap()
        .join(format!("redaction-{}.key", std::process::id()));
    let mut own: Vec<String> = Vec::new();
    let (errors, captured) = testkit::telemetry::capture(|metrics| {
        let mut errors: Vec<SecretsError> = Vec::new();
        let value = || SecretValue::new(VALUE.as_bytes().to_vec()).unwrap();
        let new = |environment| NewSecret {
            environment,
            name: token.clone(),
            value: value(),
            now: Timestamp::UNIX_EPOCH,
        };
        let environments = [production.clone()];
        set_secret(
            &site.store,
            &keys,
            metrics,
            SiteEnvironments::Defined(&environments),
            new("production"),
        )
        .unwrap();
        errors.extend(
            set_secret(
                &site.store,
                &keys,
                metrics,
                SiteEnvironments::Defined(&environments),
                new("staging"),
            )
            .err(),
        );
        list_secrets(&site.store, &keys, metrics).unwrap();
        // Keys that are made and changed without the operator, in a place that is warned of.
        let home = support::site().unwrap();
        let made = StandardKeys::new(Some(home.path().join("keys")), home.path());
        let known = SiteEnvironments::Defined(&environments);
        let place = set_secret(&home.store, &made, metrics, known, new("production"));
        let place = place.unwrap().unwrap();
        own.push(std::fs::read_to_string(&place).unwrap());
        rekey(&home.store, &made, metrics, None).unwrap();
        own.push(std::fs::read_to_string(&place).unwrap());
        // On Windows, a key file that others may read is warned about, and so is one of which that cannot be told.
        #[cfg(windows)]
        {
            use adapter_secrets::Privacy;
            let without = Privacy::with_programs(std::path::Path::new(r"C:\absent"));
            let blind = StandardKeys::new(Some(home.path().join("keys")), home.path())
                .with_privacy(without);
            list_secrets(&home.store, &blind, metrics).unwrap();
            let everyone = std::process::Command::new("icacls")
                .arg(&place)
                .args(["/grant", "*S-1-1-0:R"])
                .output();
            assert!(everyone.unwrap().status.success());
            list_secrets(&home.store, &made, metrics).unwrap();
        }
        let read = read_secret(
            &site.store,
            &keys,
            metrics,
            TrustedReader::GitRemote,
            &production,
            &token,
        );
        assert_eq!(
            read.map(|v| v.expose().to_vec()),
            Ok(VALUE.as_bytes().to_vec())
        );
        errors.extend(
            read_secret(
                &site.store,
                &keys,
                metrics,
                TrustedReader::ModelGateway,
                &staging,
                &token,
            )
            .err(),
        );
        errors.extend(list_secrets(&site.store, &wrong, metrics).err());
        errors.extend(
            EnvironmentKey::from_variable(Some(format!("{VALUE}!")))
                .key(None)
                .err(),
        );
        // Re-key with a supplied key, then the old key is wrong.
        std::fs::write(&key_file, format!("{NEW_KEY}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let new_key = FileKey::new(&key_file, site.path()).key(None).unwrap();
        rekey(&site.store, &keys, metrics, Some(new_key)).unwrap();
        errors.extend(remove_secret(&site.store, &keys, metrics, &production, &token).err());
        remove_secret(&site.store, &wrong, metrics, &production, &token).unwrap();
        errors.extend(remove_secret(&site.store, &wrong, metrics, &production, &token).err());
        // A store others may read is warned about, by path only.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(site.store_file(), std::fs::Permissions::from_mode(0o644))
                .unwrap();
            list_secrets(&site.store, &wrong, metrics).unwrap();
        }
        // An altered store.
        let mut bytes = std::fs::read(site.store_file()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(site.store_file(), bytes).unwrap();
        errors.extend(list_secrets(&site.store, &wrong, metrics).err());
        errors
    });
    let _ = std::fs::remove_file(&key_file);
    let everything = format!("{captured:?}{errors:?}");
    for key in own {
        assert!(key.trim().len() == 64 && !everything.contains(key.trim()));
    }
    let kinds: Vec<&str> = errors.iter().map(SecretsError::kind).collect();
    assert_eq!(
        kinds,
        [
            "unknown_environment",
            "missing",
            "wrong_key",
            "key_invalid",
            "wrong_key",
            "missing",
            "damaged"
        ]
    );
    for error in &errors {
        assert_clean("an error", &format!("{error} {error:?}"));
    }
    assert_clean("the telemetry", &format!("{captured:?}"));
    assert_clean(
        "the store",
        &String::from_utf8_lossy(&std::fs::read(site.store_file()).unwrap()),
    );
    let operations: Vec<(String, String)> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.secrets.operation")
        .map(|span| {
            let field = |name: &str| span.fields.get(name).cloned().unwrap_or_default();
            (field("operation"), field("outcome"))
        })
        .collect();
    let mut expected = vec![
        ("set", "success"),
        ("set", "unknown_environment"),
        ("list", "success"),
        ("set", "success"),
        ("rekey", "success"),
        ("read", "success"),
        ("read", "missing"),
        ("list", "wrong_key"),
        ("rekey", "success"),
        ("remove", "wrong_key"),
        ("remove", "success"),
        ("remove", "missing"),
    ];
    if cfg!(windows) {
        expected.splice(5..5, [("list", "success"), ("list", "success")]);
        for warning in [
            "it cannot be told who may read the key file",
            "the key file may be read by others",
        ] {
            let mut events = captured.events.iter();
            assert!(
                events.any(|event| event.message.contains(warning)),
                "{warning}"
            );
        }
    }
    if cfg!(unix) {
        expected.push(("list", "success"));
        let warned = captured.events.iter().any(|event| {
            event
                .message
                .contains("may be read by its group or by others")
        });
        assert!(warned, "{:?}", captured.events);
    }
    expected.push(("list", "damaged"));
    assert_eq!(
        operations,
        expected
            .iter()
            .map(|(o, r)| ((*o).to_owned(), (*r).to_owned()))
            .collect::<Vec<_>>()
    );
}
