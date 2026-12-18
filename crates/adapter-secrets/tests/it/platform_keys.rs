//! The platform credential store, for real, on the host platform (research R7). Each test uses a
//! service name of its own and removes every entry it creates. The Android module is built by the
//! mobile gate but runs only once device tests arrive with feature 41 (TD-16).

use std::process::Command;

use adapter_secrets::PlatformKeys;
use application::secrets::{KeySource, SecretsError};
use testkit::conformance::key_source;

/// The variable that tells this binary it runs as the second process of a test.
const CHILD: &str = "WHISPER_PLATFORM_KEYS_CHILD";

/// A platform source under a service name unique to this test run.
fn keys(test: &str) -> PlatformKeys {
    let id = std::process::id();
    let site = std::env::temp_dir().join(format!("whisper-platform-{test}"));
    PlatformKeys::new(&site).with_service(&format!("WhisperCMS test {test} {id}"))
}

/// The key check `keys` finds, as hexadecimal text, or the error.
fn found(keys: &PlatformKeys) -> String {
    keys.key().map_or_else(
        |error| format!("error: {error}"),
        |key| {
            key.check()
                .as_bytes()
                .iter()
                .fold(String::new(), |text, byte| text + &format!("{byte:02x}"))
        },
    )
}

#[test]
fn the_platform_store_conforms() {
    let keys = keys("conformance");
    let result = key_source::check_platform(&keys);
    keys.forget().unwrap();
    result.unwrap();
}

/// Run by `a_key_saved_by_one_process_is_found_by_another` in a second process: prints the key
/// check it finds under the service the variable names. Does nothing in a normal test run.
#[test]
fn child_reads_the_key() {
    if let Ok(service) = std::env::var(CHILD) {
        let site = std::env::temp_dir().join("whisper-platform-persist");
        let keys = PlatformKeys::new(&site).with_service(&service);
        println!("found={}", found(&keys));
    }
}

#[test]
fn a_key_saved_by_one_process_is_found_by_another() {
    let keys = keys("persist");
    let created = keys.key_or_create().map(|_| found(&keys));
    let service = format!("WhisperCMS test persist {}", std::process::id());
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "platform_keys::child_reads_the_key",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, &service)
        .output();
    keys.forget().unwrap();
    let output = String::from_utf8(child.unwrap().stdout).unwrap();
    let expected = format!("found={}", created.unwrap());
    assert!(output.contains(&expected), "{output}");
}

#[test]
fn a_missing_key_is_unavailable_and_nothing_is_pending() {
    let keys = keys("missing");
    let missing = keys.key();
    assert!(
        matches!(&missing, Err(SecretsError::KeyUnavailable { reason }) if reason.contains("no protection key is saved")),
        "{missing:?}"
    );
    assert!(matches!(keys.pending(), Ok(None)));
    keys.promote().unwrap();
    keys.forget().unwrap();
}

/// The variable that tells this binary to report the error of an unreachable Secret Service.
#[cfg(all(target_os = "linux", not(target_os = "android")))]
const UNREACHABLE: &str = "WHISPER_PLATFORM_KEYS_UNREACHABLE";

/// Run by `an_unreachable_secret_service_is_unavailable` in a second process, whose session bus
/// address leads nowhere. Does nothing in a normal test run.
#[cfg(all(target_os = "linux", not(target_os = "android")))]
#[test]
fn child_meets_no_secret_service() {
    if std::env::var(UNREACHABLE).is_ok() {
        let error = keys("unreachable").key_or_create().err();
        println!("error={:?}", error.as_ref().map(SecretsError::kind));
        println!("message={}", error.map_or_default(|e| e.to_string()));
    }
}

#[cfg(all(target_os = "linux", not(target_os = "android")))]
#[test]
fn an_unreachable_secret_service_is_unavailable() {
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "platform_keys::child_meets_no_secret_service",
            "--nocapture",
        ])
        .env(UNREACHABLE, "1")
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/nonexistent/whisper-test-bus",
        )
        .output()
        .unwrap();
    let output = String::from_utf8(child.stdout).unwrap();
    assert!(
        output.contains("error=Some(\"key_unavailable\")"),
        "{output}"
    );
    assert!(
        output.contains("message=the protection key is unavailable: the Secret Service:"),
        "{output}"
    );
}

#[cfg(windows)]
#[test]
fn an_account_credential_manager_refuses_is_unavailable() {
    // Credential Manager limits user names to 513 characters.
    let site = std::path::PathBuf::from("a".repeat(600));
    let keys = PlatformKeys::new(&site).with_service("WhisperCMS test refused");
    let refused = keys.key_or_create();
    assert!(
        matches!(&refused, Err(SecretsError::KeyUnavailable { reason }) if reason.starts_with("Windows Credential Manager:")),
        "{refused:?}"
    );
}
