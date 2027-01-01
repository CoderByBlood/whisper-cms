//! Contract tests for `domain::secrets` (specs/006-secrets-store/contracts/library-api.md;
//! data-model.md "Domain types").

use domain::REDACTED;
use domain::configuration::{EnvironmentName, InvalidValue};
use domain::policy::ExtensionId;
use domain::proof::SecretLabel;
use domain::secrets::{
    KeyCheck, ProtectionKey, SecretName, SecretRecord, SecretValue, Secrets, StoreId,
};
use std::fmt::Write as _;

use jiff::Timestamp;
use proptest::prelude::*;

type TestResult = Result<(), InvalidValue>;

/// Asserts that `error`'s message does not contain `value`.
fn assert_not_echoed(error: &InvalidValue, value: &str) {
    let message = error.to_string();
    assert!(!message.contains(value), "{message:?} echoes {value:?}");
}

fn environment(name: &str) -> Result<EnvironmentName, InvalidValue> {
    EnvironmentName::new(name)
}

fn value(text: &str) -> Result<SecretValue, InvalidValue> {
    SecretValue::new(text.as_bytes().to_vec())
}

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(seconds).unwrap_or(Timestamp::UNIX_EPOCH)
}

const HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

#[test]
fn secret_names_follow_their_rule() -> TestResult {
    for good in [
        "a",
        "git.remote.token",
        "model.openai-key_2",
        &"a".repeat(128),
    ] {
        let name = SecretName::new(good)?;
        assert_eq!(name.as_str(), good);
        assert_eq!(name.to_string(), good);
    }
    assert_eq!(SecretName::new(""), Err(InvalidValue::Empty));
    assert_eq!(
        SecretName::new("a".repeat(129)),
        Err(InvalidValue::TooLong {
            max: 128,
            found: 129
        })
    );
    for bad in [
        "1token", ".token", "Token", "to ken", "tök", "token/x", "-x", "_x",
    ] {
        let error = SecretName::new(bad).err();
        assert!(
            matches!(error, Some(InvalidValue::Malformed { .. })),
            "{bad:?} gave {error:?}"
        );
        if let Some(error) = error {
            assert_not_echoed(&error, bad);
        }
    }
    Ok(())
}

#[test]
fn a_secret_of_a_plugin_has_a_name_that_no_other_plugin_shares() -> TestResult {
    let label = SecretLabel::new("signing-key")?;
    let name = |id: &str| -> Result<String, InvalidValue> {
        SecretName::of_plugin(&ExtensionId::parse(id)?, &label).map(|name| name.to_string())
    };
    assert_eq!(name("acme/shop")?, "plugin.acme.shop.signing-key");
    assert_eq!(name("1a.b/c_d")?, "plugin.1a_.b.c__d.signing-key");
    let long = format!("{}/{}", "a".repeat(64), "b".repeat(44));
    assert_eq!(name(&long)?.len(), 128);
    let too_long = InvalidValue::TooLong {
        max: 128,
        found: 129,
    };
    assert_eq!(name(&format!("{long}b")), Err(too_long));
    Ok(())
}

proptest! {
    #[test]
    fn different_plugins_and_labels_give_different_names(
        one in ("[ab][ab._]{0,4}/[ab][ab._]{0,4}", "[ab]{1,2}"),
        another in ("[ab][ab._]{0,4}/[ab][ab._]{0,4}", "[ab]{1,2}"),
    ) {
        let name = |(id, label): &(String, String)| {
            SecretName::of_plugin(&ExtensionId::parse(id).unwrap(), &SecretLabel::new(label).unwrap())
        };
        prop_assert_eq!(name(&one) == name(&another), one == another);
    }
}

#[test]
fn secret_names_order_by_text() -> TestResult {
    assert!(SecretName::new("a.b")? < SecretName::new("b")?);
    Ok(())
}

#[test]
fn secret_values_are_one_byte_to_64_kib() -> TestResult {
    assert_eq!(value("x")?.expose(), b"x");
    assert_eq!(SecretValue::new(vec![7; 65_536])?.expose().len(), 65_536);
    assert_eq!(
        SecretValue::new(Vec::new()).err(),
        Some(InvalidValue::SecretValueSize)
    );
    let error = SecretValue::new(vec![b'z'; 65_537]).err();
    assert_eq!(error, Some(InvalidValue::SecretValueSize));
    if let Some(error) = error {
        assert_not_echoed(&error, "zzzz");
        assert!(!error.to_string().contains("65537"), "{error}");
    }
    Ok(())
}

#[test]
fn every_text_form_of_a_value_is_redacted() -> TestResult {
    let secret = value("hunter2")?;
    for text in [
        format!("{secret}"),
        format!("{secret:?}"),
        format!("{secret:#?}"),
        format!("{secret:>20}"),
    ] {
        assert_eq!(text, REDACTED);
    }
    Ok(())
}

#[test]
fn protection_keys_parse_from_64_hexadecimal_characters() -> TestResult {
    let lower = ProtectionKey::parse_hex(HEX)?;
    let upper = ProtectionKey::parse_hex(&HEX.to_uppercase())?;
    let padded = ProtectionKey::parse_hex(&format!("  {HEX}\n"))?;
    let expected: Vec<u8> = (0..32).collect();
    for key in [&lower, &upper, &padded] {
        assert_eq!(key.expose().to_vec(), expected);
    }
    assert_eq!(lower.to_hex().expose().as_str(), HEX);
    let round = ProtectionKey::parse_hex(lower.to_hex().expose())?;
    assert_eq!(round.expose(), lower.expose());
    Ok(())
}

#[test]
fn malformed_key_text_is_refused_without_echo() {
    let secretish = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef012345678";
    for (case, bad) in [
        ("empty", String::new()),
        ("63 characters", secretish.to_owned()),
        ("65 characters", format!("{secretish}90")),
        ("not hexadecimal", format!("{}g", &HEX[..63])),
        ("62 characters and a space", format!("{} ", &HEX[..62])),
        ("not ASCII", "é".repeat(32)),
    ] {
        let error = ProtectionKey::parse_hex(&bad).err();
        assert_eq!(error, Some(InvalidValue::ProtectionKeyText), "{case}");
        if let Some(error) = error {
            assert_not_echoed(&error, "abcdef");
        }
    }
}

#[test]
fn every_text_form_of_a_key_is_redacted() -> TestResult {
    let key = ProtectionKey::parse_hex(HEX)?;
    assert_eq!(format!("{key} {key:?}"), format!("{REDACTED} {REDACTED}"));
    assert_eq!(format!("{}", key.to_hex()), REDACTED);
    Ok(())
}

#[test]
fn the_key_check_identifies_the_key() -> TestResult {
    let key = ProtectionKey::from_bytes([1; 32]);
    let same = ProtectionKey::from_bytes([1; 32]);
    let other = ProtectionKey::from_bytes([2; 32]);
    let check = key.check();
    assert_eq!(check, same.check());
    assert_ne!(check, other.check());
    assert!(check.matches(&same));
    assert!(!check.matches(&other));
    assert_eq!(KeyCheck::from_bytes(*check.as_bytes()), check);
    // The check is not the key, so it may be stored beside the encrypted store.
    assert_ne!(check.as_bytes(), key.expose());
    // SHA-256 of the context string and the key (research R1): fixed, so stores stay openable.
    let zero = ProtectionKey::parse_hex(&"0".repeat(64))?.check();
    assert_eq!(hex(zero.as_bytes()), zero_key_check());
    Ok(())
}

/// The key check of the all-zero key, computed independently of the code under test.
/// `bytes` as lowercase hexadecimal.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, b| {
        let _ = write!(text, "{b:02x}");
        text
    })
}

fn zero_key_check() -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::new()
        .chain_update(b"WhisperCMS secrets key check v1")
        .chain_update([0_u8; 32])
        .finalize();
    hex(&digest)
}

#[test]
fn a_set_holds_one_value_per_environment_and_name() -> TestResult {
    let production = environment("production")?;
    let staging = environment("staging")?;
    let token = SecretName::new("git.remote.token")?;
    let mut secrets = Secrets::default();
    assert!(secrets.is_empty());
    secrets.set(production.clone(), token.clone(), value("prod")?, at(10))?;
    secrets.set(staging.clone(), token.clone(), value("stage")?, at(20))?;
    assert_eq!(secrets.len(), 2);
    assert_eq!(
        secrets.get(&production, &token).map(SecretValue::expose),
        Some(&b"prod"[..])
    );
    assert_eq!(
        secrets.get(&staging, &token).map(SecretValue::expose),
        Some(&b"stage"[..])
    );
    // Replacing a value replaces its time too.
    secrets.set(production.clone(), token.clone(), value("prod2")?, at(30))?;
    assert_eq!(secrets.len(), 2);
    assert_eq!(
        secrets.get(&production, &token).map(SecretValue::expose),
        Some(&b"prod2"[..])
    );
    assert_eq!(secrets.records().first().map(|r| r.changed), Some(at(30)));
    assert!(secrets.remove(&staging, &token));
    assert!(!secrets.remove(&staging, &token));
    assert!(secrets.get(&staging, &token).is_none());
    assert_eq!(secrets.len(), 1);
    Ok(())
}

#[test]
fn reads_never_fall_back_to_another_environment() -> TestResult {
    let production = environment("production")?;
    let staging = environment("staging")?;
    let key = SecretName::new("model.key")?;
    let mut secrets = Secrets::default();
    secrets.set(production, key.clone(), value("p")?, at(1))?;
    assert!(secrets.get(&staging, &key).is_none());
    Ok(())
}

#[test]
fn records_are_sorted_by_name_then_environment_and_hold_no_value() -> TestResult {
    let mut secrets = Secrets::default();
    for (env, name, seconds) in [
        ("staging", "b", 1),
        ("production", "b", 2),
        ("staging", "a", 3),
        ("production", "c", 4),
    ] {
        secrets.set(
            environment(env)?,
            SecretName::new(name)?,
            value("v")?,
            at(seconds),
        )?;
    }
    let records = secrets.records();
    let order: Vec<(String, String, Timestamp)> = records
        .iter()
        .map(|r| (r.name.to_string(), r.environment.to_string(), r.changed))
        .collect();
    assert_eq!(
        order,
        vec![
            ("a".to_owned(), "staging".to_owned(), at(3)),
            ("b".to_owned(), "production".to_owned(), at(2)),
            ("b".to_owned(), "staging".to_owned(), at(1)),
            ("c".to_owned(), "production".to_owned(), at(4)),
        ]
    );
    let first: Option<&SecretRecord> = records.first();
    assert_eq!(first.map(|r| r.name.as_str()), Some("a"));
    Ok(())
}

#[test]
fn entries_give_every_value_in_record_order() -> TestResult {
    let mut secrets = Secrets::default();
    secrets.set(
        environment("staging")?,
        SecretName::new("b")?,
        value("2")?,
        at(2),
    )?;
    secrets.set(
        environment("production")?,
        SecretName::new("a")?,
        value("1")?,
        at(1),
    )?;
    let entries: Vec<(String, String, Vec<u8>, Timestamp)> = secrets
        .entries()
        .map(|(record, value)| {
            (
                record.environment.to_string(),
                record.name.to_string(),
                value.expose().to_vec(),
                record.changed,
            )
        })
        .collect();
    assert_eq!(
        entries,
        vec![
            (
                "production".to_owned(),
                "a".to_owned(),
                b"1".to_vec(),
                at(1)
            ),
            ("staging".to_owned(), "b".to_owned(), b"2".to_vec(), at(2)),
        ]
    );
    Ok(())
}

#[test]
fn a_set_holds_at_most_1024_secrets() -> TestResult {
    let production = environment("production")?;
    let mut secrets = Secrets::default();
    for i in 0..Secrets::MAX {
        secrets.set(
            production.clone(),
            SecretName::new(format!("s{i}"))?,
            value("v")?,
            at(1),
        )?;
    }
    assert_eq!(secrets.len(), 1024);
    assert_eq!(
        secrets.set(
            production.clone(),
            SecretName::new("one.more")?,
            value("v")?,
            at(1)
        ),
        Err(InvalidValue::TooMany { max: 1024 })
    );
    // Replacing an existing secret is still allowed when the set is full.
    secrets.set(production, SecretName::new("s0")?, value("w")?, at(2))?;
    assert_eq!(secrets.len(), 1024);
    Ok(())
}

#[test]
fn a_set_prints_no_value() -> TestResult {
    let mut secrets = Secrets::default();
    secrets.set(
        environment("production")?,
        SecretName::new("a")?,
        value("hunter2")?,
        at(1),
    )?;
    let text = format!("{secrets:?}");
    assert!(!text.contains("hunter2"), "the set prints a value");
    Ok(())
}

#[test]
fn take_moves_one_value_out_of_the_set() -> TestResult {
    let production = environment("production")?;
    let staging = environment("staging")?;
    let name = SecretName::new("a")?;
    let mut secrets = Secrets::default();
    secrets.set(production.clone(), name.clone(), value("p")?, at(1))?;
    let mut copy = Secrets::default();
    copy.set(production.clone(), name.clone(), value("p")?, at(1))?;
    assert_eq!(
        secrets
            .take(&production, &name)
            .map(|v| v.expose().to_vec()),
        Some(b"p".to_vec())
    );
    assert!(copy.take(&staging, &name).is_none());
    Ok(())
}

#[test]
fn a_key_file_must_be_absolute_and_outside_the_site_directory() -> TestResult {
    use domain::configuration::{InstanceSettings, KeySourceSettings, SiteDirectory};
    use std::path::PathBuf;
    let root = std::env::temp_dir();
    let site = SiteDirectory::new(root.join("site"))?;
    let outside = root.join("keys").join("whisper.key");
    assert_eq!(
        KeySourceSettings::file(outside.clone(), &site),
        Ok(KeySourceSettings::File(outside.clone()))
    );
    assert_eq!(
        KeySourceSettings::file(PathBuf::from("whisper.key"), &site),
        Err(InvalidValue::NotAbsolute)
    );
    assert!(matches!(
        KeySourceSettings::file(root.join("site").join("secrets").join("key"), &site),
        Err(InvalidValue::Malformed { .. })
    ));
    // A sibling whose name merely starts with the site directory's is outside it.
    assert!(KeySourceSettings::file(root.join("site-keys").join("k"), &site).is_ok());
    let settings = InstanceSettings::new(site.clone(), None);
    assert_eq!(settings.secrets(), &KeySourceSettings::Standard);
    assert_eq!(KeySourceSettings::default(), KeySourceSettings::Standard);
    let settings = settings.with_secrets(KeySourceSettings::Environment);
    assert_eq!(settings.secrets(), &KeySourceSettings::Environment);
    assert_eq!(settings.site_directory(), &site);
    Ok(())
}

#[test]
fn the_git_remote_token_has_a_well_known_valid_name() -> TestResult {
    assert_eq!(
        SecretName::git_remote_token(),
        SecretName::new("git.remote.token")?
    );
    Ok(())
}

#[test]
fn a_store_id_is_shown_as_32_hexadecimal_characters() {
    let bytes = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 0xFF];
    let id = StoreId::from_bytes(bytes);
    assert_eq!(id.as_bytes(), &bytes);
    assert_eq!(id.to_string(), "000102030405060708090a0b0c0d0eff");
    assert!(StoreId::from_bytes([0; 16]) < id);
}
