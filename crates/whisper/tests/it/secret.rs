//! Process tests of `whisper secret` (specs/006-secrets-store/contracts/whisper-cli.md; FR-002,
//! FR-009, FR-014, FR-020, SC-001, SC-004).

use crate::process;
use crate::terminal::Terminal;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use adapter_config::{Platform, standard_keys_folder};
use adapter_secrets::{EnvironmentKey, FileSecretsStore};
use application::secrets::{SecretsStore, TrustedReader, read_secret};
use domain::configuration::EnvironmentName;
use domain::secrets::{ProtectionKey, SecretName, SecretValue, Secrets};
use process::{command, text};
use testkit::collector::TestCollector;
use testkit::fakes::FakeMetrics;

/// The protection key the tests give in `WHISPER_SECRETS_KEY`.
const KEY: &str = "abababababababababababababababababababababababababababababababab";

/// Another key, which does not open stores sealed with [`KEY`].
const OTHER_KEY: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";

/// A value no output may ever contain.
const VALUE: &str = "hunter2-correct-horse-battery";

/// A site made by `whisper init` in a temporary directory, with its settings in `settings.toml`.
struct Instance {
    _temporary: tempfile::TempDir,
    work: PathBuf,
    settings: PathBuf,
    site: PathBuf,
}

impl Instance {
    /// A new site whose key comes from `secrets` (the `[secrets]` table of the settings).
    fn new(secrets: &str) -> Result<Self, String> {
        let temporary = tempfile::tempdir().map_err(|e| e.to_string())?;
        let work = if cfg!(windows) {
            temporary.path().to_path_buf()
        } else {
            fs::canonicalize(temporary.path()).map_err(|e| e.to_string())?
        };
        let home = work.join("home");
        fs::create_dir(&home).map_err(|e| e.to_string())?;
        let instance = Self {
            settings: work.join("settings.toml"),
            site: work.join("site"),
            work,
            _temporary: temporary,
        };
        let output = instance.run(
            &[
                "init",
                "--admin",
                "ana",
                "--no-theme",
                "--settings",
                "settings.toml",
                "site",
            ],
            &[],
            None,
        )?;
        if output.status.code() != Some(0) {
            return Err(text(&output.stderr));
        }
        // `init` writes `key = "file"` in the `[secrets]` table; the test's lines replace it.
        let settings = fs::read_to_string(&instance.settings).map_err(|e| e.to_string())?;
        let line = "\nkey = \"file\"\n";
        if !settings.contains(line) {
            return Err(format!("no line of the key in the settings:\n{settings}"));
        }
        let settings = settings.replace(line, &format!("\n{secrets}\n"));
        fs::write(&instance.settings, settings).map_err(|e| e.to_string())?;
        Ok(instance)
    }

    /// A site whose key WhisperCMS makes, in the standard place in the folder `home`.
    fn with_standard_key() -> Result<Self, String> {
        Self::new("key = \"file\"")
    }

    /// The folder of the keys that WhisperCMS makes for the user of `home`.
    fn keys(&self, home: &str) -> PathBuf {
        let home = self.work.join(home).into_os_string();
        let var = |name: &str| {
            ["HOME", "LOCALAPPDATA"]
                .contains(&name)
                .then(|| home.clone())
        };
        standard_keys_folder(Platform::current(), var).unwrap_or_default()
    }

    /// The key files in that folder.
    fn key_files(&self) -> Vec<PathBuf> {
        fs::read_dir(self.keys("home"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect()
    }

    /// A site whose key is in `WHISPER_SECRETS_KEY`.
    fn with_environment_key() -> Result<Self, String> {
        Self::new("key = \"environment\"")
    }

    /// Runs `whisper args` in the working directory with `env` and `input` on standard input.
    fn run(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> Result<Output, String> {
        let home = self.work.join("home").display().to_string();
        let mut all = vec![
            ("HOME", home.as_str()),
            ("LOCALAPPDATA", home.as_str()),
            ("GIT_CONFIG_GLOBAL", ""),
        ];
        all.extend(env.iter().copied());
        let mut child = command(args, &all)
            .current_dir(&self.work)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        // A command that refuses its arguments may exit before reading its input: the pipe is then
        // closed, which is not a failure of the test.
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin
                .write_all(input)
                .or_else(|error| match error.kind() {
                    std::io::ErrorKind::BrokenPipe => Ok(()),
                    _ => Err(error),
                })
                .map_err(|e| e.to_string())?;
        }
        child.wait_with_output().map_err(|e| e.to_string())
    }

    /// Runs `whisper secret args --settings settings.toml` with the key in `WHISPER_SECRETS_KEY`.
    fn secret(&self, args: &[&str], input: Option<&[u8]>) -> Result<Output, String> {
        self.secret_with(args, &[("WHISPER_SECRETS_KEY", KEY)], input)
    }

    /// Runs `whisper secret args --settings settings.toml` with `env`.
    fn secret_with(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> Result<Output, String> {
        let mut all = vec!["secret"];
        all.extend(args);
        all.extend(["--settings", "settings.toml"]);
        self.run(&all, env, input)
    }

    /// The store of this site.
    fn store(&self) -> FileSecretsStore {
        FileSecretsStore::new(&self.site)
    }

    /// The store file.
    fn store_file(&self) -> PathBuf {
        self.site.join("secrets").join("store")
    }

    /// The value of `name` in `environment`, read through the library with [`KEY`].
    fn read(&self, environment: &str, name: &str) -> Result<Vec<u8>, String> {
        read_secret(
            &self.store(),
            &EnvironmentKey::from_variable(Some(KEY.to_owned())),
            &FakeMetrics::default(),
            TrustedReader::GitRemote,
            &EnvironmentName::new(environment).map_err(|e| e.to_string())?,
            &SecretName::new(name).map_err(|e| e.to_string())?,
        )
        .map(|value| value.expose().to_vec())
        .map_err(|e| e.to_string())
    }

    /// Adds `staging` (branch `staging`) to the site's environments.
    fn add_staging(&self) -> Result<(), String> {
        let site_toml = self.site.join("repository").join("site.toml");
        let text = fs::read_to_string(&site_toml).map_err(|e| e.to_string())?;
        let text = text.replace(
            "[environments]\n",
            "[environments]\nstaging = \"staging\"\n",
        );
        fs::write(&site_toml, text).map_err(|e| e.to_string())
    }
}

/// Every file under `root` and its contents.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).unwrap_or_default());
            }
        }
    }
    files
}

/// Asserts `output` exited with `status`, showing its standard error otherwise.
fn assert_status(output: &Output, status: i32) {
    assert_eq!(
        output.status.code(),
        Some(status),
        "stdout: {}\nstderr: {}",
        text(&output.stdout),
        text(&output.stderr)
    );
}

/// Asserts neither stream of `output` contains [`VALUE`] or a key.
fn assert_quiet(output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let stream = text(stream);
        for needle in [VALUE, KEY, OTHER_KEY] {
            assert!(
                !stream.contains(needle),
                "output contains a secret: {stream}"
            );
        }
    }
}

#[test]
fn set_stores_the_value_from_standard_input_outside_the_repository() {
    let instance = Instance::with_environment_key().unwrap();
    let repository = snapshot(&instance.site.join("repository"));
    let settings = fs::read(&instance.settings).unwrap();
    let output = instance
        .secret(
            &["set", "git.remote.token"],
            Some(format!("{VALUE}\n").as_bytes()),
        )
        .unwrap();
    assert_status(&output, 0);
    assert_eq!(
        text(&output.stdout),
        "stored git.remote.token for production\n"
    );
    assert_quiet(&output);
    assert_eq!(
        instance.read("production", "git.remote.token"),
        Ok(VALUE.as_bytes().to_vec())
    );
    // FR-002: the store is beside the repository, which is unchanged, as is the settings file.
    assert!(instance.store_file().is_file());
    assert_eq!(snapshot(&instance.site.join("repository")), repository);
    assert_eq!(fs::read(&instance.settings).unwrap(), settings);
    let stored = fs::read(instance.store_file()).unwrap();
    assert!(!stored.windows(VALUE.len()).any(|w| w == VALUE.as_bytes()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&instance.site.join("secrets")), 0o700);
        assert_eq!(mode(&instance.store_file()), 0o600);
    }
}

#[test]
fn set_removes_one_final_line_ending_and_keeps_everything_else() {
    let instance = Instance::with_environment_key().unwrap();
    for (name, input, stored) in [
        ("crlf", &b"a b\r\n"[..], &b"a b"[..]),
        ("none", b"a b", b"a b"),
        ("two", b"a b\n\n", b"a b\n"),
        ("binary", b"\x00\xFF\n", b"\x00\xFF"),
    ] {
        let output = instance.secret(&["set", name], Some(input)).unwrap();
        assert_status(&output, 0);
        assert_eq!(
            instance.read("production", name),
            Ok(stored.to_vec()),
            "{name}"
        );
    }
}

#[test]
fn set_replaces_a_value_and_values_of_every_size_are_kept() {
    let instance = Instance::with_environment_key().unwrap();
    instance.secret(&["set", "token"], Some(b"old")).unwrap();
    let largest = vec![b'x'; SecretValue::MAX];
    let output = instance.secret(&["set", "token"], Some(&largest)).unwrap();
    assert_status(&output, 0);
    assert_eq!(instance.read("production", "token"), Ok(largest));
}

#[test]
fn an_empty_or_oversized_value_or_a_bad_name_is_refused_before_anything_is_stored() {
    let instance = Instance::with_environment_key().unwrap();
    let oversized = vec![b'x'; SecretValue::MAX + 1];
    for (args, input, message) in [
        (&["set", "token"][..], &b"\n"[..], "the value was refused"),
        (&["set", "token"], &oversized, "the value was refused"),
        (
            &["set", "Token"],
            b"v",
            "`Token` is not a valid secret name",
        ),
        (
            &["remove", "Token"],
            b"",
            "`Token` is not a valid secret name",
        ),
    ] {
        let output = instance.secret(args, Some(input)).unwrap();
        assert_status(&output, 2);
        assert!(
            text(&output.stderr).contains(message),
            "{}",
            text(&output.stderr)
        );
    }
    assert!(!instance.store_file().exists());
}

#[test]
fn no_option_or_argument_takes_a_value() {
    let instance = Instance::with_environment_key().unwrap();
    for args in [
        &["set", "token", VALUE][..],
        &["set", "token", "--value", VALUE],
    ] {
        let output = instance.secret(args, Some(b"v")).unwrap();
        assert_status(&output, 2);
    }
    assert!(!instance.store_file().exists());
    let help = instance
        .run(&["secret", "set", "--help"], &[], None)
        .unwrap();
    assert!(
        !text(&help.stdout).contains("--value"),
        "{}",
        text(&help.stdout)
    );
}

#[test]
fn a_site_with_several_environments_needs_one_chosen() {
    let instance = Instance::with_environment_key().unwrap();
    instance.add_staging().unwrap();
    let output = instance.secret(&["set", "token"], Some(b"v")).unwrap();
    assert_status(&output, 2);
    assert!(
        text(&output.stderr).contains("several environments (production, staging)"),
        "{}",
        text(&output.stderr)
    );
    let output = instance
        .secret(&["set", "token", "--environment", "nowhere"], Some(b"v"))
        .unwrap();
    assert_status(&output, 2);
    assert!(
        text(&output.stderr).contains("no environment `nowhere`"),
        "{}",
        text(&output.stderr)
    );
    for (environment, value) in [("staging", "s"), ("production", "p")] {
        let output = instance
            .secret(
                &["set", "token", "--environment", environment],
                Some(value.as_bytes()),
            )
            .unwrap();
        assert_status(&output, 0);
        assert_eq!(
            text(&output.stdout),
            format!("stored token for {environment}\n")
        );
    }
    // FR-009: each environment keeps its own value; removing one leaves the other.
    assert_eq!(instance.read("staging", "token"), Ok(b"s".to_vec()));
    let output = instance
        .secret(&["remove", "token", "--environment", "staging"], None)
        .unwrap();
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout), "removed token from staging\n");
    assert!(instance.read("staging", "token").is_err());
    assert_eq!(instance.read("production", "token"), Ok(b"p".to_vec()));
}

#[test]
fn before_a_repository_exists_any_named_environment_is_accepted() {
    // FR-016b, amended: the token for the first clone is stored before `site.toml` exists.
    let instance = Instance::with_environment_key().unwrap();
    fs::remove_dir_all(instance.site.join("repository")).unwrap();
    let output = instance
        .secret(&["set", "git.remote.token"], Some(b"v"))
        .unwrap();
    assert_status(&output, 2);
    assert!(
        text(&output.stderr).contains("no repository yet"),
        "{}",
        text(&output.stderr)
    );
    let output = instance
        .secret(&["set", "token", "--environment", "Not Valid"], Some(b"v"))
        .unwrap();
    assert_status(&output, 2);
    assert!(
        text(&output.stderr).contains("not a valid environment name"),
        "{}",
        text(&output.stderr)
    );
    let output = instance
        .secret(
            &["set", "git.remote.token", "--environment", "anywhere"],
            Some(b"t"),
        )
        .unwrap();
    assert_status(&output, 0);
    assert_eq!(
        instance.read("anywhere", "git.remote.token"),
        Ok(b"t".to_vec())
    );
    let output = instance.secret(&["list"], None).unwrap();
    assert_status(&output, 0);
    assert!(text(&output.stdout).contains("anywhere"));
    let output = instance
        .secret(
            &["remove", "git.remote.token", "--environment", "anywhere"],
            None,
        )
        .unwrap();
    assert_status(&output, 0);
    let output = instance
        .secret(&["remove", "git.remote.token"], None)
        .unwrap();
    assert_status(&output, 2);
}

#[test]
fn a_repository_without_a_valid_site_configuration_is_invalid_configuration() {
    let instance = Instance::with_environment_key().unwrap();
    fs::remove_file(instance.site.join("repository").join("site.toml")).unwrap();
    let output = instance.secret(&["list"], None).unwrap();
    assert_status(&output, 78);
}

#[test]
fn list_shows_names_environments_and_times_but_never_values() {
    let instance = Instance::with_environment_key().unwrap();
    let output = instance.secret(&["list"], None).unwrap();
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout), "no secrets\n");
    instance.add_staging().unwrap();
    for (name, environment) in [
        ("git.remote.token", "staging"),
        ("git.remote.token", "production"),
        ("a", "staging"),
    ] {
        let output = instance
            .secret(
                &["set", name, "--environment", environment],
                Some(VALUE.as_bytes()),
            )
            .unwrap();
        assert_status(&output, 0);
    }
    let output = instance.secret(&["list"], None).unwrap();
    assert_status(&output, 0);
    assert_quiet(&output);
    let stdout = text(&output.stdout);
    let rows: Vec<Vec<&str>> = stdout
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert_eq!(rows[0], ["ENVIRONMENT", "NAME", "CHANGED"]);
    let names: Vec<(&str, &str)> = rows[1..].iter().map(|r| (r[0], r[1])).collect();
    assert_eq!(
        names,
        [
            ("staging", "a"),
            ("production", "git.remote.token"),
            ("staging", "git.remote.token")
        ]
    );
    assert!(
        stdout
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("staging      a  "),
        "{stdout}"
    );
    for row in &rows[1..] {
        assert!(row[2].parse::<jiff::Timestamp>().is_ok(), "{row:?}");
        assert!(row[2].ends_with('Z') && row[2].len() == 20, "{row:?}");
    }
    let output = instance
        .secret(&["list", "--format", "json"], None)
        .unwrap();
    assert_status(&output, 0);
    assert_quiet(&output);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["format"], 1);
    assert_eq!(json["secrets"][0]["environment"], "staging");
    assert_eq!(json["secrets"][0]["name"], "a");
    assert_eq!(json["secrets"].as_array().map(Vec::len), Some(3));
    assert_eq!(
        json["secrets"][1].as_object().map(serde_json::Map::len),
        Some(3)
    );
}

#[test]
fn removing_a_secret_that_is_not_stored_names_it() {
    let instance = Instance::with_environment_key().unwrap();
    // No store yet.
    let output = instance.secret(&["remove", "token"], None).unwrap();
    assert_status(&output, 65);
    assert_eq!(
        text(&output.stderr),
        "error: no secret `token` is stored for environment `production`\n"
    );
    instance.secret(&["set", "token"], Some(b"v")).unwrap();
    assert_status(&instance.secret(&["remove", "token"], None).unwrap(), 0);
    assert_status(&instance.secret(&["remove", "token"], None).unwrap(), 65);
}

#[test]
fn key_failures_have_their_exit_statuses_and_never_show_the_key() {
    let instance = Instance::with_environment_key().unwrap();
    instance
        .secret(&["set", "token"], Some(VALUE.as_bytes()))
        .unwrap();
    for (env, status, message) in [
        (&[][..], 69, "WHISPER_SECRETS_KEY is not set"),
        (
            &[("WHISPER_SECRETS_KEY", "")][..],
            69,
            "WHISPER_SECRETS_KEY is not set",
        ),
        (
            &[("WHISPER_SECRETS_KEY", "abc")][..],
            78,
            "must be 64 hexadecimal characters",
        ),
        (
            &[("WHISPER_SECRETS_KEY", OTHER_KEY)][..],
            77,
            "it is the wrong key",
        ),
    ] {
        let output = instance.secret_with(&["list"], env, None).unwrap();
        assert_status(&output, status);
        assert!(
            text(&output.stderr).contains(message),
            "{}",
            text(&output.stderr)
        );
        assert_quiet(&output);
    }
}

#[test]
fn a_damaged_or_newer_store_is_refused() {
    let instance = Instance::with_environment_key().unwrap();
    instance
        .secret(&["set", "token"], Some(VALUE.as_bytes()))
        .unwrap();
    let mut altered = fs::read(instance.store_file()).unwrap();
    let last = altered.len() - 1;
    altered[last] ^= 1;
    fs::write(instance.store_file(), &altered).unwrap();
    let output = instance.secret(&["list"], None).unwrap();
    assert_status(&output, 65);
    assert!(
        text(&output.stderr).contains("altered or damaged"),
        "{}",
        text(&output.stderr)
    );
    let mut newer = b"WHISPERSECRETS\x00\x03".to_vec();
    newer.extend([0; 32 + 24 + 16]);
    fs::write(instance.store_file(), &newer).unwrap();
    let output = instance.secret(&["set", "token"], Some(b"v")).unwrap();
    assert_status(&output, 65);
    assert!(
        text(&output.stderr).contains("format version 3"),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(fs::read(instance.store_file()).unwrap(), newer);
}

#[test]
fn a_full_store_or_one_that_cannot_be_written_is_reported() {
    let instance = Instance::with_environment_key().unwrap();
    let key = ProtectionKey::parse_hex(KEY).unwrap();
    let production = EnvironmentName::new("production").unwrap();
    let mut full = Secrets::default();
    for i in 0..Secrets::MAX {
        let name = SecretName::new(format!("s{i}")).unwrap();
        let value = SecretValue::new(b"v".to_vec()).unwrap();
        full.set(production.clone(), name, value, jiff::Timestamp::UNIX_EPOCH)
            .unwrap();
    }
    let store = instance.store();
    let lock = store.lock().unwrap();
    store.save(&lock, store.new_id(), &key, &full).unwrap();
    drop(lock);
    let output = instance.secret(&["set", "one.more"], Some(b"v")).unwrap();
    assert_status(&output, 73);
    assert!(
        text(&output.stderr).contains("already holds 1024 secrets"),
        "{}",
        text(&output.stderr)
    );

    let blocked = Instance::with_environment_key().unwrap();
    fs::write(blocked.site.join("secrets"), b"not a directory").unwrap();
    let output = blocked.secret(&["set", "token"], Some(b"v")).unwrap();
    assert_status(&output, 1);
    assert!(
        text(&output.stderr).contains("cannot be read or written"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn invalid_settings_or_no_settings_location_stop_before_the_store() {
    let instance = Instance::new("key = \"vault\"").unwrap();
    let output = instance.secret(&["list"], None).unwrap();
    assert_status(&output, 78);
    assert!(
        text(&output.stderr).contains("secrets.key"),
        "{}",
        text(&output.stderr)
    );

    // No --settings, no WHISPER_SETTINGS, and no home: the settings cannot be found.
    let output = command(&["secret", "list"], &[]).output().unwrap();
    assert_status(&output, 2);
    assert!(text(&output.stderr).contains("default settings location is unknown"));
}

#[test]
fn a_key_file_protects_the_store() {
    let temporary = tempfile::tempdir().unwrap();
    let key_file = temporary.path().join("site.key");
    fs::write(&key_file, KEY).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&key_file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let instance = Instance::new(&format!(
        "key = \"file\"\nkey_file = {:?}",
        key_file.display().to_string()
    ))
    .unwrap();
    let output = instance.secret(&["set", "token"], Some(b"v")).unwrap();
    assert_status(&output, 0);
    assert_eq!(instance.read("production", "token"), Ok(b"v".to_vec()));

    // Standard input that cannot be read is a failure: a directory on Unix, and on Windows a file
    // opened only for writing.
    let unreadable = if cfg!(windows) {
        fs::OpenOptions::new().write(true).open(&key_file).unwrap()
    } else {
        fs::File::open(temporary.path()).unwrap()
    };
    let output = command(
        &["secret", "set", "token", "--settings", "settings.toml"],
        &[],
    )
    .current_dir(&instance.work)
    .stdin(unreadable)
    .output()
    .unwrap();
    assert_status(&output, 1);
    assert!(text(&output.stderr).contains("could not be read from standard input"));
}

#[cfg(unix)]
#[test]
fn a_key_file_others_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let temporary = tempfile::tempdir().unwrap();
    let key_file = temporary.path().join("site.key");
    fs::write(&key_file, KEY).unwrap();
    fs::set_permissions(&key_file, fs::Permissions::from_mode(0o644)).unwrap();
    let instance = Instance::new(&format!(
        "key = \"file\"\nkey_file = {:?}",
        key_file.display().to_string()
    ))
    .unwrap();
    let output = instance.secret(&["set", "token"], Some(b"v")).unwrap();
    assert_status(&output, 78);
    assert!(
        text(&output.stderr).contains("chmod 600"),
        "{}",
        text(&output.stderr)
    );
    assert!(!instance.store_file().exists());
}

#[test]
fn rekey_with_a_new_key_file_reseals_and_the_old_key_stops_working() {
    let instance = Instance::with_environment_key().unwrap();
    instance
        .secret(&["set", "token"], Some(VALUE.as_bytes()))
        .unwrap();
    let output = instance
        .run(&["secret", "new-key", "new.key"], &[], None)
        .unwrap();
    assert_status(&output, 0);
    let new_file = instance.work.join("new.key");
    assert_eq!(
        text(&output.stdout),
        format!("created key {}\n", new_file.display())
    );
    assert_quiet(&output);
    let again = instance
        .run(&["secret", "new-key", "new.key"], &[], None)
        .unwrap();
    assert_status(&again, 73);
    assert!(
        text(&again.stderr).contains("never replaced"),
        "{}",
        text(&again.stderr)
    );
    let output = instance
        .secret(&["rekey", "--new-key-file", "new.key"], None)
        .unwrap();
    assert_status(&output, 0);
    assert_eq!(
        text(&output.stdout),
        format!(
            "re-sealed {} with the key in {}\nnext: set secrets.key_file (or WHISPER_SECRETS_KEY) \
             to the new key; the old key no longer opens the store\n",
            instance.store_file().display(),
            new_file.display()
        )
    );
    assert_status(&instance.secret(&["list"], None).unwrap(), 77);
    let new_key = fs::read_to_string(&new_file).unwrap();
    let output = instance
        .secret_with(&["list"], &[("WHISPER_SECRETS_KEY", new_key.trim())], None)
        .unwrap();
    assert_status(&output, 0);
    assert!(text(&output.stdout).contains("token"));
    assert_quiet(&output);
    // Without a new key file, a key the operator supplies cannot be replaced.
    let output = instance
        .secret_with(&["rekey"], &[("WHISPER_SECRETS_KEY", new_key.trim())], None)
        .unwrap();
    assert_status(&output, 2);
    let missing = instance
        .secret(&["rekey", "--new-key-file", "absent.key"], None)
        .unwrap();
    assert_status(&missing, 69);
}

/// Stores a secret named `name` with the key in the standard place.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn store_one(instance: &Instance, name: &str) -> Output {
    let output = instance.secret_with(&["set", name], &[], Some(VALUE.as_bytes()));
    let output = output.unwrap();
    assert_status(&output, 0);
    assert_quiet(&output);
    output
}

#[test]
fn the_first_secret_makes_a_key_file_and_says_where() {
    let instance = Instance::with_standard_key().unwrap();
    let output = instance.secret_with(&["list"], &[], None).unwrap();
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout), "no secrets\n");
    assert_eq!(instance.key_files(), Vec::<PathBuf>::new());
    let output = store_one(&instance, "token");
    let files = instance.key_files();
    assert_eq!(files.len(), 1);
    let key = fs::read_to_string(&files[0]).unwrap();
    assert_eq!(key.trim().len(), 64);
    assert!(!files[0].starts_with(&instance.site));
    assert_eq!(
        text(&output.stderr),
        format!(
            "made the protection key {}; nothing opens this site's secrets without it, so back it up, apart \
             from the secrets\n",
            files[0].display()
        )
    );
    assert_eq!(text(&output.stdout), "stored token for production\n");
    assert!(!text(&output.stderr).contains(key.trim()));
    // The second one says nothing of it.
    assert_eq!(text(&store_one(&instance, "other").stderr), "");
    assert_eq!(instance.key_files(), files);
}

#[test]
fn a_missing_key_is_named_with_its_place() {
    let instance = Instance::with_standard_key().unwrap();
    store_one(&instance, "token");
    let file = instance.key_files().remove(0);
    fs::rename(&file, instance.work.join("away")).unwrap();
    for args in [&["list"][..], &["set", "other"], &["rekey"]] {
        let output = instance.secret_with(args, &[], Some(b"v")).unwrap();
        assert_status(&output, 69);
        let told = text(&output.stderr);
        assert!(told.contains(&file.display().to_string()), "{told}");
        assert!(told.contains("backup"), "{told}");
    }
    assert_eq!(instance.key_files(), Vec::<PathBuf>::new());
}

#[test]
fn a_user_without_a_home_is_told_of_the_two_other_ways() {
    let instance = Instance::with_standard_key().unwrap();
    let nowhere = [("HOME", ""), ("LOCALAPPDATA", "")];
    let output = instance
        .secret_with(&["set", "token"], &nowhere, Some(b"v"))
        .unwrap();
    assert_status(&output, 69);
    for words in ["secrets.key_file", "WHISPER_SECRETS_KEY"] {
        assert!(
            text(&output.stderr).contains(words),
            "{}",
            text(&output.stderr)
        );
    }
    assert!(!instance.store_file().exists());
}

/// SC-002: a folder that was moved, and another site in its old place.
#[test]
fn a_site_keeps_its_secrets_when_its_folder_moves() {
    let mut instance = Instance::with_standard_key().unwrap();
    store_one(&instance, "token");
    let moved = instance.work.join("moved");
    fs::rename(&instance.site, &moved).unwrap();
    let settings = fs::read_to_string(&instance.settings).unwrap();
    // Another site, in the old place.
    let again = [
        "init",
        "--admin",
        "ana",
        "--no-theme",
        "--settings",
        "again.toml",
        "site",
    ];
    assert_status(&instance.run(&again, &[], None).unwrap(), 0);
    store_one(&instance, "other");
    assert_eq!(instance.key_files().len(), 2);
    let listed = |instance: &Instance| {
        let output = instance.secret_with(&["list"], &[], None).unwrap();
        assert_status(&output, 0);
        text(&output.stdout)
    };
    assert!(!listed(&instance).contains("token"));
    let (old, new) = (instance.site.clone(), moved.clone());
    let to = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(settings.contains(&to(&old)));
    fs::write(
        &instance.settings,
        settings.replace(&format!("{}\"", to(&old)), &format!("{}\"", to(&new))),
    )
    .unwrap();
    instance.site = moved;
    assert!(listed(&instance).contains("token"));
    // Store and key brought to another user.
    let other = instance.work.join("other").display().to_string();
    fs::create_dir_all(instance.keys("other")).unwrap();
    for file in instance.key_files() {
        let to = instance.keys("other").join(file.file_name().unwrap());
        fs::rename(file, to).unwrap();
    }
    let elsewhere = [("HOME", other.as_str()), ("LOCALAPPDATA", other.as_str())];
    let output = instance.secret_with(&["list"], &elsewhere, None).unwrap();
    assert_status(&output, 0);
}

#[test]
fn a_re_key_replaces_the_key_file_and_a_copy_of_the_folder_no_longer_opens() {
    let instance = Instance::with_standard_key().unwrap();
    store_one(&instance, "token");
    let before = fs::read(instance.store_file()).unwrap();
    let file = instance.key_files().remove(0);
    let old_key = fs::read_to_string(&file).unwrap();
    let output = instance.secret_with(&["rekey"], &[], None).unwrap();
    assert_status(&output, 0);
    assert_eq!(
        text(&output.stdout),
        format!(
            "re-sealed {} with a new key in {}; the old key is gone, and a copy of this site's folder that \
             uses it no longer opens\n",
            instance.store_file().display(),
            file.display()
        )
    );
    let after = fs::read(instance.store_file()).unwrap();
    assert_eq!(before[..32], after[..32], "the head or the ID changed");
    assert_ne!(
        before[32..64],
        after[32..64],
        "the key check did not change"
    );
    assert_eq!(instance.key_files(), std::slice::from_ref(&file));
    assert_ne!(fs::read_to_string(&file).unwrap(), old_key);
    let output = instance.secret_with(&["list"], &[], None).unwrap();
    assert!(text(&output.stdout).contains("token"));
    // The old store, as in a copy of the folder.
    fs::write(instance.store_file(), &before).unwrap();
    let output = instance.secret_with(&["list"], &[], None).unwrap();
    assert_status(&output, 77);
    fs::write(instance.store_file(), &after).unwrap();
    // From the standard place to a key of the operator.
    let made = instance.run(&["secret", "new-key", "own.key"], &[], None);
    assert_status(&made.unwrap(), 0);
    let output = instance
        .secret_with(&["rekey", "--new-key-file", "own.key"], &[], None)
        .unwrap();
    assert_status(&output, 0);
    assert!(text(&output.stdout).contains("secrets.key_file"));
    let output = instance.secret_with(&["list"], &[], None).unwrap();
    assert_status(&output, 77);
}

/// FR-011: the first ten secrets at the same moment.
#[test]
fn ten_first_commands_at_once_make_one_key() {
    let instance = Instance::with_standard_key().unwrap();
    let told = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..10)
            .map(|i| {
                let instance = &instance;
                scope.spawn(move || text(&store_one(instance, &format!("s{i}")).stderr))
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect::<String>()
    });
    assert_eq!(told.matches("made the protection key").count(), 1, "{told}");
    assert_eq!(instance.key_files().len(), 1);
    let output = instance.secret_with(&["list"], &[], None).unwrap();
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout).matches("production").count(), 10);
}

#[test]
fn the_key_store_of_the_system_is_refused_with_its_line_and_what_to_do() {
    let instance = Instance::new("key = \"platform\"").unwrap();
    let settings = fs::read_to_string(&instance.settings).unwrap();
    let line = settings
        .lines()
        .position(|line| line == "key = \"platform\"");
    let output = instance.secret_with(&["list"], &[], None).unwrap();
    assert_status(&output, 78);
    let told = text(&output.stderr);
    for words in [
        &format!(":{}:", line.unwrap() + 1),
        "remove this line",
        "secrets/store",
    ] {
        assert!(told.contains(words), "{told}");
    }
}

/// A store of the version before the keys were files (the fixture of `adapter-secrets`, sealed with [`KEY`]).
#[test]
fn an_early_store_opens_with_the_operators_key_only() {
    let early = include_bytes!("../../../adapter-secrets/tests/fixtures/version-1.store");
    let place = |instance: &Instance| {
        fs::create_dir(instance.site.join("secrets")).unwrap();
        fs::write(instance.store_file(), early).unwrap();
    };
    let instance = Instance::with_standard_key().unwrap();
    place(&instance);
    for args in [&["list"][..], &["set", "other"]] {
        let output = instance.secret_with(args, &[], Some(b"v")).unwrap();
        assert_status(&output, 69);
        for words in ["Keychain", "Secret Service", "enter the secrets again"] {
            assert!(
                text(&output.stderr).contains(words),
                "{}",
                text(&output.stderr)
            );
        }
    }
    let by_file = Instance::new("key_file = \"own.key\"").unwrap();
    fs::write(by_file.work.join("own.key"), KEY).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let private = fs::Permissions::from_mode(0o600);
        fs::set_permissions(by_file.work.join("own.key"), private).unwrap();
    }
    for instance in [by_file, Instance::with_environment_key().unwrap()] {
        place(&instance);
        let output = instance.secret(&["list"], None).unwrap();
        assert_status(&output, 0);
        assert!(text(&output.stdout).contains("git.remote.token"));
        let output = instance.secret(&["set", "other"], Some(b"v")).unwrap();
        assert_status(&output, 0);
        let store = fs::read(instance.store_file()).unwrap();
        assert!(store.starts_with(b"WHISPERSECRETS\x00\x02"));
        assert_eq!(
            instance.read("production", "service.key").unwrap(),
            b"second value"
        );
    }
}

/// FR-010: a key that is in the site's folder after all, by a link.
#[cfg(unix)]
#[test]
fn a_key_in_the_sites_folder_is_warned_of() {
    let instance = Instance::new("key_file = \"linked.key\"").unwrap();
    let inside = instance.site.join("own.key").display().to_string();
    let made = instance.run(&["secret", "new-key", &inside], &[], None);
    assert_status(&made.unwrap(), 0);
    std::os::unix::fs::symlink(&inside, instance.work.join("linked.key")).unwrap();
    let output = store_one(&instance, "token");
    assert!(
        text(&output.stderr).contains("every copy of that directory"),
        "{}",
        text(&output.stderr)
    );
    // The standard place, for a user whose home is the site's folder.
    let instance = Instance::with_standard_key().unwrap();
    let site = instance.site.display().to_string();
    let output = instance
        .secret_with(&["set", "token"], &[("HOME", &site)], Some(b"v"))
        .unwrap();
    assert_status(&output, 0);
    assert!(text(&output.stderr).contains("every copy of that directory"));
}

/// One run of the sweep: arguments, variables, standard input, and the expected status.
type Run<'a> = (
    &'a [&'a str],
    &'a [(&'a str, &'a str)],
    Option<&'a [u8]>,
    i32,
);

#[test]
fn no_value_reaches_any_output_or_exported_telemetry() {
    let instance = Instance::with_environment_key().unwrap();
    instance.add_staging().unwrap();
    let collector = TestCollector::start().unwrap();
    let endpoint = collector.endpoint();
    let traced = [
        ("WHISPER_SECRETS_KEY", KEY),
        ("WHISPER_LOG", "trace"),
        ("WHISPER_OTLP_ENDPOINT", endpoint.as_str()),
        ("WHISPER_OTLP_SPANS", "true"),
    ];
    let wrong = [("WHISPER_SECRETS_KEY", OTHER_KEY), ("WHISPER_LOG", "trace")];
    let runs: [Run<'_>; 8] = [
        (
            &["set", "token", "--environment", "staging"],
            &traced,
            Some(VALUE.as_bytes()),
            0,
        ),
        (
            &["set", "token", "--environment", "production"],
            &traced,
            Some(VALUE.as_bytes()),
            0,
        ),
        (&["list"], &traced, None, 0),
        (&["list", "--format", "json"], &traced, None, 0),
        (
            &["remove", "token", "--environment", "staging"],
            &traced,
            None,
            0,
        ),
        (
            &["remove", "token", "--environment", "staging"],
            &traced,
            None,
            65,
        ),
        (&["list"], &wrong, None, 77),
        (
            &["set", "token", "--environment", "production"],
            &wrong,
            Some(VALUE.as_bytes()),
            77,
        ),
    ];
    for (args, env, input, status) in runs {
        let output = instance.secret_with(args, env, input).unwrap();
        assert_status(&output, status);
        assert_quiet(&output);
    }
    // A new key, and a re-key with it: neither key appears either.
    let output = instance
        .run(
            &["secret", "new-key", "new.key", "--log", "trace"],
            &traced,
            None,
        )
        .unwrap();
    assert_status(&output, 0);
    let new_key = fs::read_to_string(instance.work.join("new.key")).unwrap();
    let new_key = new_key.trim();
    let output = instance
        .secret_with(&["rekey", "--new-key-file", "new.key"], &traced, None)
        .unwrap();
    assert_status(&output, 0);
    assert_quiet(&output);
    for stream in [&output.stdout, &output.stderr] {
        assert!(!text(stream).contains(new_key));
    }
    let received = format!("{:?}", collector.received());
    assert!(received.contains("whisper.secrets.operation"), "{received}");
    assert!(
        received.contains("whisper.secrets.operations"),
        "{received}"
    );
    assert!(received.contains("secret-new-key"), "{received}");
    for needle in [VALUE, KEY, OTHER_KEY, new_key] {
        assert!(
            !received.contains(needle),
            "exported telemetry contains a secret"
        );
    }
}

/// `set` from a terminal prompts on standard error, does not echo what is typed, and stores it
/// (SC-004). A pseudo-terminal gives the command its terminal: a pty on Unix, and a pseudo-console
/// (`ConPTY`) on Windows.
#[test]
fn set_prompts_without_echo_on_a_terminal() {
    let instance = Instance::with_environment_key().unwrap();
    let mut terminal = Terminal::run(
        &instance.work,
        &["secret", "set", "token", "--settings", "settings.toml"],
        &[("WHISPER_SECRETS_KEY", KEY)],
    );
    terminal.wait_for("value for token (production): ");
    // Type once the prompt is shown and echo is off: the prompt comes just before echo is turned
    // off, so wait a moment after it too, as a person typing would.
    std::thread::sleep(std::time::Duration::from_millis(500));
    terminal.type_keys(&format!("{VALUE}\r"));
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown:?}");
    assert!(shown.contains("stored token for production"), "{shown:?}");
    assert!(!shown.contains(VALUE), "the value was echoed: {shown:?}");
    assert_eq!(
        instance.read("production", "token"),
        Ok(VALUE.as_bytes().to_vec())
    );
}
