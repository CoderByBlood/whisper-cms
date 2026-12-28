//! Contract tests of the secrets use cases with the testkit fakes (specs/006-secrets-store
//! contracts/library-api.md; FR-005, FR-009 to FR-014, FR-018 to FR-020).

use std::path::PathBuf;

use application::secrets::{
    KeySource, NewSecret, SecretsError, SecretsStore, SiteEnvironments, TrustedReader,
    list_secrets, notice_key, read_secret, rekey, remove_secret, set_secret, site_environment,
};
use domain::configuration::{EnvironmentName, InvalidValue};
use domain::notice::NoticeSender;
use domain::secrets::{ProtectionKey, SecretName, SecretValue, Secrets};
use jiff::Timestamp;
use testkit::conformance::secrets_store::{Change, apply};
use testkit::fakes::{FakeKeySource, FakeMetrics, FakeSecretsStore};

/// Why a test failed: any error the tests propagate with `?`.
#[derive(Debug)]
#[expect(
    dead_code,
    reason = "the fields are read through `Debug` when a test fails"
)]
enum Failure {
    Invalid(InvalidValue),
    Secrets(SecretsError),
    Other(String),
}

impl From<InvalidValue> for Failure {
    fn from(error: InvalidValue) -> Self {
        Self::Invalid(error)
    }
}

impl From<SecretsError> for Failure {
    fn from(error: SecretsError) -> Self {
        Self::Secrets(error)
    }
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}

impl From<&str> for Failure {
    fn from(error: &str) -> Self {
        Self::Other(error.to_owned())
    }
}

type TestResult = Result<(), Failure>;

fn environments() -> Result<Vec<EnvironmentName>, InvalidValue> {
    ["production", "staging"]
        .into_iter()
        .map(EnvironmentName::new)
        .collect()
}

fn env(name: &str) -> Result<EnvironmentName, InvalidValue> {
    EnvironmentName::new(name)
}

fn name(text: &str) -> Result<SecretName, InvalidValue> {
    SecretName::new(text)
}

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(seconds).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// Sets `secret` to `value` in `environment` at `seconds`.
fn set(
    store: &FakeSecretsStore,
    keys: &FakeKeySource,
    environment: &str,
    secret: &str,
    value: &str,
    seconds: i64,
) -> Result<(), SecretsError> {
    let new = NewSecret {
        environment,
        name: SecretName::new(secret).map_err(|_| SecretsError::WrongKey)?,
        value: SecretValue::new(value.as_bytes().to_vec()).map_err(|_| SecretsError::WrongKey)?,
        now: at(seconds),
    };
    let environments = environments().map_err(|_| SecretsError::WrongKey)?;
    set_secret(
        store,
        keys,
        &FakeMetrics::default(),
        SiteEnvironments::Defined(&environments),
        new,
    )
}

/// Reads `secret` in `environment` as text.
fn read(
    store: &FakeSecretsStore,
    keys: &FakeKeySource,
    environment: &str,
    secret: &str,
) -> Result<String, SecretsError> {
    let environment = env(environment).map_err(|_| SecretsError::WrongKey)?;
    let secret = name(secret).map_err(|_| SecretsError::WrongKey)?;
    read_secret(
        store,
        keys,
        &FakeMetrics::default(),
        TrustedReader::GitRemote,
        &environment,
        &secret,
    )
    .map(|value| String::from_utf8_lossy(value.expose()).into_owned())
}

/// What `list_secrets` shows, as `(name, environment, seconds)`.
fn listed(
    store: &FakeSecretsStore,
    keys: &FakeKeySource,
) -> Result<Vec<(String, String, i64)>, SecretsError> {
    list_secrets(store, keys, &FakeMetrics::default()).map(|records| {
        records
            .into_iter()
            .map(|r| {
                (
                    r.name.to_string(),
                    r.environment.to_string(),
                    r.changed.as_second(),
                )
            })
            .collect()
    })
}

#[test]
fn a_stored_secret_is_read_back_by_a_trusted_reader() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "git.remote.token", "t0ken", 1)?;
    assert_eq!(
        read(&store, &keys, "production", "git.remote.token")?,
        "t0ken"
    );
    for reader in [
        TrustedReader::GitRemote,
        TrustedReader::CommitSigner,
        TrustedReader::ModelGateway,
    ] {
        let value = read_secret(
            &store,
            &keys,
            &FakeMetrics::default(),
            reader,
            &env("production")?,
            &name("git.remote.token")?,
        )?;
        assert_eq!(value.expose(), b"t0ken");
    }
    Ok(())
}

/// The secret of notices opens the server to whoever guesses it (specs/039-live-content-updates
/// contracts/configuration.md).
#[test]
fn a_secret_of_notices_that_could_be_guessed_is_neither_stored_nor_used() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    let production = env("production")?;
    let key = |sender| notice_key(&store, &keys, &FakeMetrics::default(), &production, sender);
    let notice = SecretName::notice();
    assert_eq!(notice.as_str(), "repository.notice");
    let missing = SecretsError::Missing {
        environment: production.clone(),
        name: notice.clone(),
    };
    assert_eq!(key(NoticeSender::Github).err(), Some(missing));
    let short = SecretsError::Unfit {
        name: notice.clone(),
        reason: InvalidValue::Malformed {
            reason: "must have at least 32 characters",
        },
    };
    let set = |value| set(&store, &keys, "production", notice.as_str(), value, 1);
    assert_eq!(set("my-secret-token"), Err(short.clone()));
    assert_eq!(listed(&store, &keys)?, []);
    set("0123456789abcdef0123456789abcdef")?;
    let headers = key(NoticeSender::Forgejo)?.sign(b"", "", at(0));
    let names: Vec<&str> = headers.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["x-forgejo-signature"]);
    // One that came into the store in another way.
    let sealed = keys.key()?;
    let weak = SecretValue::new(b"weak".to_vec())?;
    let changed = store.update(&sealed, &sealed, |secrets| {
        let changed = secrets.set(production.clone(), notice.clone(), weak, at(2));
        changed.map_err(|_| SecretsError::WrongKey)
    });
    changed?;
    assert_eq!(key(NoticeSender::Github).err(), Some(short));
    Ok(())
}

#[test]
fn the_first_secret_creates_the_platform_key() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    assert_eq!(keys.current(), None);
    set(&store, &keys, "production", "a", "1", 1)?;
    assert_eq!(keys.current(), Some([1; 32]));
    set(&store, &keys, "production", "b", "2", 2)?;
    assert_eq!(keys.current(), Some([1; 32]));
    Ok(())
}

#[test]
fn a_supplied_key_is_used_and_never_replaced() -> TestResult {
    let (store, keys) = (
        FakeSecretsStore::default(),
        FakeKeySource::supplied([9; 32]),
    );
    set(&store, &keys, "production", "a", "1", 1)?;
    assert!(store.check_key(&ProtectionKey::from_bytes([9; 32]))?);
    assert_eq!(keys.current(), Some([9; 32]));
    Ok(())
}

#[test]
fn reading_a_missing_secret_names_only_it_and_its_environment() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    let absent = read(&store, &keys, "production", "nothing");
    assert_eq!(
        absent,
        Err(SecretsError::Missing {
            environment: env("production")?,
            name: name("nothing")?
        })
    );
    set(&store, &keys, "production", "a", "secret-value", 1)?;
    let error = read(&store, &keys, "staging", "a").unwrap_err();
    assert_eq!(
        error.to_string(),
        "no secret `a` is stored for environment `staging`"
    );
    Ok(())
}

#[test]
fn environments_are_kept_apart() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "model.key", "prod", 1)?;
    set(&store, &keys, "staging", "model.key", "stage", 2)?;
    set(&store, &keys, "production", "only.prod", "p", 3)?;
    assert_eq!(read(&store, &keys, "production", "model.key")?, "prod");
    assert_eq!(read(&store, &keys, "staging", "model.key")?, "stage");
    assert!(matches!(
        read(&store, &keys, "staging", "only.prod"),
        Err(SecretsError::Missing { .. })
    ));
    Ok(())
}

#[test]
fn an_environment_the_site_does_not_define_is_refused_when_added() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    let refused = set(&store, &keys, "qa", "a", "1", 1).unwrap_err();
    assert_eq!(
        refused,
        SecretsError::UnknownEnvironment {
            environment: "qa".to_owned(),
            defined: environments()?
        }
    );
    assert_eq!(
        refused.to_string(),
        "the site has no environment `qa`; its environments are `production`, `staging`"
    );
    assert!(!store.exists()?);
    assert_eq!(keys.current(), None);
    assert_eq!(
        site_environment(SiteEnvironments::Defined(&environments()?), "staging")?,
        env("staging")?
    );
    assert!(site_environment(SiteEnvironments::Defined(&environments()?), "Staging").is_err());
    Ok(())
}

#[test]
fn a_full_store_refuses_a_new_secret_and_keeps_its_contents() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    let key = keys.key_or_create()?;
    for i in 0..Secrets::MAX {
        apply(
            &store,
            &key,
            &key,
            Change::Set {
                environment: "production",
                name: &format!("s{i}"),
                value: b"v",
                seconds: 1,
            },
        )?;
    }
    let writes = store.writes();
    assert_eq!(
        set(&store, &keys, "production", "one.more", "v", 2),
        Err(SecretsError::Full { max: 1024 })
    );
    assert_eq!(store.writes(), writes);
    // Replacing one is still allowed.
    set(&store, &keys, "production", "s0", "w", 3)?;
    assert_eq!(read(&store, &keys, "production", "s0")?, "w");
    Ok(())
}

#[test]
fn listing_shows_names_environments_and_times_sorted() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "staging", "b", "1", 1)?;
    set(&store, &keys, "production", "b", "2", 2)?;
    set(&store, &keys, "production", "a", "3", 3)?;
    assert_eq!(
        listed(&store, &keys)?,
        vec![
            ("a".to_owned(), "production".to_owned(), 3),
            ("b".to_owned(), "production".to_owned(), 2),
            ("b".to_owned(), "staging".to_owned(), 1),
        ]
    );
    Ok(())
}

#[test]
fn listing_with_no_store_is_empty_even_without_a_key() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    keys.set_unavailable(true);
    assert_eq!(listed(&store, &keys)?, vec![]);
    Ok(())
}

#[test]
fn replacing_a_value_replaces_its_time_and_the_old_value_is_gone() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "a", "old", 1)?;
    set(&store, &keys, "production", "a", "new", 5)?;
    assert_eq!(read(&store, &keys, "production", "a")?, "new");
    assert_eq!(
        listed(&store, &keys)?,
        vec![("a".to_owned(), "production".to_owned(), 5)]
    );
    Ok(())
}

#[test]
fn removing_a_secret_and_a_missing_one() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    let metrics = FakeMetrics::default();
    let (production, a) = (env("production")?, name("a")?);
    assert_eq!(
        remove_secret(&store, &keys, &metrics, &production, &a),
        Err(SecretsError::Missing {
            environment: production.clone(),
            name: a.clone()
        })
    );
    set(&store, &keys, "production", "a", "1", 1)?;
    set(&store, &keys, "staging", "a", "2", 1)?;
    remove_secret(&store, &keys, &metrics, &production, &a)?;
    assert!(matches!(
        remove_secret(&store, &keys, &metrics, &production, &a),
        Err(SecretsError::Missing { .. })
    ));
    assert_eq!(
        listed(&store, &keys)?,
        vec![("a".to_owned(), "staging".to_owned(), 1)]
    );
    Ok(())
}

#[test]
fn a_failed_write_leaves_the_store_unchanged() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "a", "1", 1)?;
    store.set_fail_writes(true);
    assert!(matches!(
        set(&store, &keys, "production", "b", "2", 2),
        Err(SecretsError::Io { .. })
    ));
    assert!(matches!(
        remove_secret(
            &store,
            &keys,
            &FakeMetrics::default(),
            &env("production")?,
            &name("a")?
        ),
        Err(SecretsError::Io { .. })
    ));
    store.set_fail_writes(false);
    assert_eq!(
        listed(&store, &keys)?,
        vec![("a".to_owned(), "production".to_owned(), 1)]
    );
    Ok(())
}

#[test]
fn a_wrong_or_unavailable_key_stops_every_operation() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "a", "1", 1)?;
    keys.set_current(Some([7; 32]));
    assert_eq!(listed(&store, &keys), Err(SecretsError::WrongKey));
    assert_eq!(
        read(&store, &keys, "production", "a"),
        Err(SecretsError::WrongKey)
    );
    assert_eq!(
        set(&store, &keys, "production", "b", "2", 2),
        Err(SecretsError::WrongKey)
    );
    assert_eq!(
        remove_secret(
            &store,
            &keys,
            &FakeMetrics::default(),
            &env("production")?,
            &name("a")?
        ),
        Err(SecretsError::WrongKey)
    );
    // A pending key that does not open the store either changes nothing.
    keys.set_pending(Some([8; 32]));
    assert_eq!(listed(&store, &keys), Err(SecretsError::WrongKey));
    assert_eq!(keys.current(), Some([7; 32]));
    keys.set_current(None);
    assert!(matches!(
        listed(&store, &keys),
        Err(SecretsError::KeyUnavailable { .. })
    ));
    keys.set_current(Some([1; 32]));
    keys.set_unavailable(true);
    assert!(matches!(
        read(&store, &keys, "production", "a"),
        Err(SecretsError::KeyUnavailable { .. })
    ));
    Ok(())
}

#[test]
fn an_interrupted_re_key_is_finished_by_the_next_open() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "a", "1", 1)?;
    let old = keys.key()?;
    // Staged and re-sealed, then the process stopped before promoting.
    let new = keys.stage_new()?;
    apply(&store, &old, &new, Change::Nothing)?;
    assert_eq!(keys.current(), Some([1; 32]));
    assert_eq!(read(&store, &keys, "production", "a")?, "1");
    assert_eq!(keys.current(), Some([2; 32]));
    assert_eq!(keys.pending_bytes(), None);
    Ok(())
}

#[test]
fn re_keying_with_a_supplied_key_makes_the_old_key_wrong() -> TestResult {
    let (store, keys) = (
        FakeSecretsStore::default(),
        FakeKeySource::supplied([1; 32]),
    );
    let metrics = FakeMetrics::default();
    set(&store, &keys, "production", "a", "1", 1)?;
    rekey(
        &store,
        &keys,
        &metrics,
        Some(ProtectionKey::from_bytes([2; 32])),
    )?;
    assert_eq!(listed(&store, &keys), Err(SecretsError::WrongKey));
    keys.set_current(Some([2; 32]));
    assert_eq!(read(&store, &keys, "production", "a")?, "1");
    Ok(())
}

#[test]
fn re_keying_a_platform_key_stages_reseals_and_promotes() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "a", "1", 1)?;
    rekey(&store, &keys, &FakeMetrics::default(), None)?;
    assert_eq!(keys.current(), Some([2; 32]));
    assert_eq!(keys.pending_bytes(), None);
    assert!(!store.check_key(&ProtectionKey::from_bytes([1; 32]))?);
    assert_eq!(read(&store, &keys, "production", "a")?, "1");
    Ok(())
}

#[test]
fn a_supplied_key_cannot_be_re_keyed_without_a_new_key() -> TestResult {
    let (store, keys) = (
        FakeSecretsStore::default(),
        FakeKeySource::supplied([1; 32]),
    );
    set(&store, &keys, "production", "a", "1", 1)?;
    let writes = store.writes();
    assert_eq!(
        rekey(&store, &keys, &FakeMetrics::default(), None),
        Err(SecretsError::KeyNotReplaceable)
    );
    assert_eq!(store.writes(), writes);
    Ok(())
}

#[test]
fn re_keying_with_no_store_seals_an_empty_one() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    rekey(&store, &keys, &FakeMetrics::default(), None)?;
    assert!(store.exists()?);
    assert_eq!(keys.current(), Some([1; 32]));
    assert_eq!(listed(&store, &keys)?, vec![]);
    Ok(())
}

#[test]
fn a_failed_re_seal_keeps_the_old_key() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    set(&store, &keys, "production", "a", "1", 1)?;
    store.set_fail_writes(true);
    assert!(matches!(
        rekey(&store, &keys, &FakeMetrics::default(), None),
        Err(SecretsError::Io { .. })
    ));
    store.set_fail_writes(false);
    assert_eq!(keys.current(), Some([1; 32]));
    assert_eq!(read(&store, &keys, "production", "a")?, "1");
    Ok(())
}

#[test]
fn every_operation_is_counted_by_kind_and_outcome() -> TestResult {
    let (store, keys) = (FakeSecretsStore::default(), FakeKeySource::platform());
    let metrics = FakeMetrics::default();
    let new = NewSecret {
        environment: "production",
        name: name("a")?,
        value: SecretValue::new(b"v".to_vec())?,
        now: at(1),
    };
    set_secret(
        &store,
        &keys,
        &metrics,
        SiteEnvironments::Defined(&environments()?),
        new,
    )?;
    list_secrets(&store, &keys, &metrics)?;
    let missing = read_secret(
        &store,
        &keys,
        &metrics,
        TrustedReader::ModelGateway,
        &env("staging")?,
        &name("a")?,
    );
    assert!(missing.is_err());
    let labels: Vec<Vec<(&str, &str)>> = metrics
        .recorded()
        .into_iter()
        .filter(|r| r.name == "whisper.secrets.operations")
        .map(|r| r.labels)
        .collect();
    assert_eq!(
        labels,
        vec![
            vec![("operation", "set"), ("outcome", "success")],
            vec![("operation", "list"), ("outcome", "success")],
            vec![("operation", "read"), ("outcome", "missing")],
        ]
    );
    Ok(())
}

#[test]
fn trusted_readers_have_telemetry_names() {
    assert_eq!(TrustedReader::GitRemote.as_str(), "git_remote");
    assert_eq!(TrustedReader::CommitSigner.as_str(), "commit_signer");
    assert_eq!(TrustedReader::ModelGateway.as_str(), "model_gateway");
    assert_eq!(TrustedReader::EndpointProofs.as_str(), "endpoint_proofs");
    assert_eq!(TrustedReader::ServiceKeys.as_str(), "service_keys");
    assert_eq!(TrustedReader::OutboundProxy.as_str(), "outbound_proxy");
    assert_eq!(TrustedReader::Notices.as_str(), "notices");
}

#[test]
fn every_error_has_a_kind_and_a_message_without_secrets() -> TestResult {
    let cases = [
        (
            SecretsError::KeyUnavailable {
                reason: "no entry".to_owned(),
            },
            "key_unavailable",
            "the protection key is unavailable: no entry",
        ),
        (
            SecretsError::KeyInvalid {
                origin: "WHISPER_SECRETS_KEY".to_owned(),
            },
            "key_invalid",
            "the protection key in WHISPER_SECRETS_KEY must be 64 hexadecimal characters",
        ),
        (
            SecretsError::KeyFileExposed {
                path: PathBuf::from("k"),
            },
            "key_file_exposed",
            "the key file k may be read or written by its group or by others",
        ),
        (SecretsError::WrongKey, "wrong_key", "it is the wrong key"),
        (
            SecretsError::Damaged {
                path: PathBuf::from("store"),
                reason: "the authentication tag does not match".to_owned(),
            },
            "damaged",
            "the secrets store store is altered or damaged",
        ),
        (
            SecretsError::UnsupportedVersion { version: 9 },
            "unsupported_version",
            "format version 9",
        ),
        (
            SecretsError::Missing {
                environment: env("production")?,
                name: name("a")?,
            },
            "missing",
            "no secret `a`",
        ),
        (
            SecretsError::Unfit {
                name: SecretName::notice(),
                reason: InvalidValue::Malformed {
                    reason: "must have at least 32 characters",
                },
            },
            "unfit",
            "the value of `repository.notice` must have at least 32 characters",
        ),
        (
            SecretsError::UnknownEnvironment {
                environment: "qa".to_owned(),
                defined: vec![],
            },
            "unknown_environment",
            "no environment `qa`",
        ),
        (
            SecretsError::Full { max: 1024 },
            "full",
            "already holds 1024 secrets",
        ),
        (
            SecretsError::KeyNotReplaceable,
            "key_not_replaceable",
            "--new-key-file",
        ),
        (
            SecretsError::Io {
                path: PathBuf::from("store"),
                reason: "disk full".to_owned(),
            },
            "io",
            "cannot be read or written: disk full",
        ),
    ];
    for (error, kind, text) in cases {
        assert_eq!(error.kind(), kind);
        assert!(error.to_string().contains(text), "{error}");
    }
    Ok(())
}

#[test]
fn before_a_repository_exists_any_valid_environment_is_accepted() -> TestResult {
    assert_eq!(
        site_environment(SiteEnvironments::Unknown, "anywhere")?,
        env("anywhere")?
    );
    assert!(matches!(
        site_environment(SiteEnvironments::Unknown, "Not Valid"),
        Err(SecretsError::InvalidEnvironment { .. })
    ));
    assert_eq!(SiteEnvironments::Unknown.only(), None);
    let one = [env("production")?];
    assert_eq!(SiteEnvironments::Defined(&one).only(), Some(&one[0]));
    assert_eq!(SiteEnvironments::Defined(&environments()?).only(), None);
    let store = FakeSecretsStore::default();
    let keys = FakeKeySource::platform();
    let new = NewSecret {
        environment: "anywhere",
        name: name("git.remote.token")?,
        value: SecretValue::new(b"t".to_vec()).map_err(|_| SecretsError::WrongKey)?,
        now: at(0),
    };
    set_secret(
        &store,
        &keys,
        &FakeMetrics::default(),
        SiteEnvironments::Unknown,
        new,
    )?;
    assert_eq!(
        SecretsError::InvalidEnvironment {
            environment: "x".to_owned(),
            reason: domain::configuration::InvalidValue::Empty
        }
        .kind(),
        "invalid_environment"
    );
    Ok(())
}
