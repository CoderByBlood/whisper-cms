//! Contract tests for the workspace settings (contracts/xtask-lib.md "Workspace settings",
//! data-model.md "Workspace settings").

use xtask::{XtaskSettings, parse_settings, toolchain_targets};

#[test]
fn a_manifest_without_the_table_takes_the_defaults() {
    assert_eq!(
        parse_settings("[workspace]\nmembers = []\n"),
        Ok(XtaskSettings::default())
    );
}

#[test]
fn both_keys_are_read() {
    let manifest = "[workspace.metadata.xtask]\nadmin-client-crates = [\"domain\", \"application\"]\n\
                    miri-toolchain = \"nightly-2026-12-14\"\n";
    assert_eq!(
        parse_settings(manifest),
        Ok(XtaskSettings {
            admin_client_crates: vec!["domain".into(), "application".into()],
            miri_toolchain: Some("nightly-2026-12-14".into()),
        })
    );
}

#[test]
fn malformed_values_are_errors_naming_the_key() {
    for (manifest, key) in [
        (
            "[workspace.metadata.xtask]\nadmin-client-crates = \"domain\"\n",
            "admin-client-crates",
        ),
        (
            "[workspace.metadata.xtask]\nadmin-client-crates = [1]\n",
            "admin-client-crates",
        ),
        (
            "[workspace.metadata.xtask]\nmiri-toolchain = 7\n",
            "miri-toolchain",
        ),
    ] {
        let error = parse_settings(manifest).err().unwrap_or_default();
        assert!(error.contains(key), "{manifest}: {error}");
    }
}

#[test]
fn a_manifest_that_is_not_toml_is_an_error() {
    assert!(parse_settings("[workspace").is_err());
}

#[test]
fn toolchain_targets_are_read_when_present_and_empty_when_absent() {
    assert_eq!(
        toolchain_targets(
            "[toolchain]\nchannel = \"1.100.1\"\ntargets = [\"aarch64-apple-ios\"]\n"
        ),
        Ok(vec!["aarch64-apple-ios".to_owned()])
    );
    assert_eq!(
        toolchain_targets("[toolchain]\nchannel = \"1.100.1\"\n"),
        Ok(Vec::new())
    );
}

#[test]
fn malformed_toolchain_targets_are_errors() {
    for text in [
        "[toolchain]\ntargets = \"x\"\n",
        "[toolchain]\ntargets = [1]\n",
        "[toolchain",
    ] {
        assert!(toolchain_targets(text).is_err(), "{text}");
    }
}
