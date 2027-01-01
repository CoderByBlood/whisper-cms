//! The default settings location for every platform (research R7).

use std::ffi::OsString;
use std::path::PathBuf;

use adapter_config::{Platform, default_settings_path, standard_keys_folder};

fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| OsString::from(v))
    }
}

#[test]
fn macos_uses_application_support() {
    assert_eq!(
        default_settings_path(Platform::MacOs, vars(&[("HOME", "/Users/ana")])),
        Some(PathBuf::from(
            "/Users/ana/Library/Application Support/WhisperCMS/instance.toml"
        ))
    );
    assert_eq!(default_settings_path(Platform::MacOs, vars(&[])), None);
}

#[test]
fn windows_uses_appdata() {
    assert_eq!(
        default_settings_path(
            Platform::Windows,
            vars(&[("APPDATA", "C:/Users/ana/AppData")])
        ),
        Some(
            PathBuf::from("C:/Users/ana/AppData")
                .join("WhisperCMS")
                .join("instance.toml")
        )
    );
    assert_eq!(
        default_settings_path(Platform::Windows, vars(&[("APPDATA", "")])),
        None
    );
}

#[test]
fn other_platforms_use_xdg_config_home_then_home() {
    assert_eq!(
        default_settings_path(
            Platform::Other,
            vars(&[("XDG_CONFIG_HOME", "/cfg"), ("HOME", "/home/ana")])
        ),
        Some(PathBuf::from("/cfg/whispercms/instance.toml"))
    );
    for xdg in ["", "relative"] {
        assert_eq!(
            default_settings_path(
                Platform::Other,
                vars(&[("XDG_CONFIG_HOME", xdg), ("HOME", "/home/ana")])
            ),
            Some(PathBuf::from("/home/ana/.config/whispercms/instance.toml"))
        );
    }
    assert_eq!(default_settings_path(Platform::Other, vars(&[])), None);
}

#[test]
fn the_current_platform_matches_the_build_target() {
    let expected = if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Other
    };
    assert_eq!(Platform::current(), expected);
}

#[test]
fn each_system_has_one_folder_for_the_keys_of_a_user() {
    let folder = |platform, pairs: &[(&str, &str)]| standard_keys_folder(platform, vars(pairs));
    for (platform, pairs, expected) in [
        (
            Platform::MacOs,
            &[("HOME", "/Users/ana"), ("XDG_DATA_HOME", "/data")][..],
            Some("/Users/ana/Library/Application Support/WhisperCMS/keys"),
        ),
        (
            Platform::Windows,
            &[("LOCALAPPDATA", "/Users/ana/Local"), ("HOME", "/home/ana")],
            Some("/Users/ana/Local/WhisperCMS/keys"),
        ),
        (
            Platform::Other,
            &[("XDG_DATA_HOME", "/data"), ("HOME", "/home/ana")],
            Some("/data/whispercms/keys"),
        ),
        (
            Platform::Other,
            &[("XDG_DATA_HOME", "relative"), ("HOME", "/home/ana")],
            Some("/home/ana/.local/share/whispercms/keys"),
        ),
        (
            Platform::Other,
            &[("XDG_DATA_HOME", ""), ("HOME", "/home/ana")],
            Some("/home/ana/.local/share/whispercms/keys"),
        ),
        // A relative path would be another folder from each place that a command is run in.
        (Platform::MacOs, &[("HOME", "ana")], None),
        (Platform::Windows, &[("LOCALAPPDATA", "Local")], None),
        (Platform::Other, &[("HOME", "ana")], None),
        (Platform::MacOs, &[("HOME", "")], None),
        (Platform::MacOs, &[], None),
        (Platform::Windows, &[("HOME", "/home/ana")], None),
        (Platform::Other, &[], None),
    ] {
        let found = folder(platform, pairs);
        assert_eq!(found, expected.map(PathBuf::from), "{platform:?} {pairs:?}");
    }
}
