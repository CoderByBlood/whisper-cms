//! Contract tests of where a site keeps settings (specs/029-extension-configuration data-model.md
//! `SettingsPlace`, research R2).

use domain::configuration::{EnvironmentName, InvalidValue};
use domain::extension::installed_at;
use domain::policy::ExtensionId;
use domain::repository::RepositoryPath;
use domain::setting::{SETTINGS_DIRECTORY, SettingsPlace};
use proptest::prelude::*;

fn place(extension: &str, environment: Option<&str>) -> Result<SettingsPlace, InvalidValue> {
    Ok(SettingsPlace {
        extension: ExtensionId::parse(extension)?,
        environment: environment.map(EnvironmentName::new).transpose()?,
    })
}

#[test]
fn a_place_follows_from_the_extension_and_the_environment() -> Result<(), InvalidValue> {
    let shared = place("acme/shop", None)?;
    assert_eq!(shared.path(), "settings/acme/shop/settings.toml");
    let staging = place("acme/shop", Some("staging"))?;
    assert_eq!(staging.path(), "settings/acme/shop/settings.staging.toml");
    assert_eq!(SettingsPlace::parse(&shared.path()), Some(shared));
    assert_eq!(SettingsPlace::parse(&staging.path()), Some(staging));
    assert_eq!(SETTINGS_DIRECTORY, "settings");
    Ok(())
}

#[test]
fn no_other_file_is_a_settings_file() {
    for other in [
        "",
        "settings",
        "settings/",
        "settings.toml",
        "settings/settings.toml",
        "settings/acme/settings.toml",
        "settings/acme/shop/more/settings.toml",
        "settings/acme/shop/setings.toml",
        "settings/acme/shop/settings.tml",
        "settings/acme/shop/settingsstaging.toml",
        "settings/acme/shop/settings..toml",
        "settings/acme/shop/settings.Staging.toml",
        "settings/acme/shop/settings.a.b.toml",
        "settings/Acme/shop/settings.toml",
        "settings/acme/shop/.DS_Store",
        "settings/acme/shop/settings.toml/",
        "other/acme/shop/settings.toml",
        "settingsacme/shop/settings.toml",
        "/settings/acme/shop/settings.toml",
    ] {
        assert_eq!(SettingsPlace::parse(other), None, "{other}");
    }
}

fn places() -> impl Strategy<Value = SettingsPlace> {
    // Only what can be installed: `acme.` names no folder on every platform.
    let part = "[a-z][a-z0-9._-]{0,8}";
    let environment = prop::option::of("[a-z][a-z0-9-]{0,8}");
    (part, part, environment).prop_filter_map("a name", |(publisher, name, environment)| {
        place(&format!("{publisher}/{name}"), environment.as_deref())
            .ok()
            .filter(|place| installed_at(&place.extension).is_ok())
    })
}

proptest! {
    /// FR-006: a place is read back as what it was made of, so no two extensions or environments share
    /// one, also where capitals do not count.
    #[test]
    fn a_place_is_read_back_as_what_it_was_made_of(one in places(), other in places()) {
        let path = one.path();
        prop_assert_eq!(SettingsPlace::parse(&path), Some(one.clone()));
        prop_assert_eq!(path.to_lowercase(), path.clone());
        prop_assert!(RepositoryPath::new(path.clone()).is_ok());
        prop_assert_eq!(path == other.path(), one == other);
    }

    /// What is read as a place is written as it was.
    #[test]
    fn a_path_that_is_read_is_written_the_same(
        path in "settings/[a-zA-Z.]{1,3}/[a-z.]{1,3}/settings[.]?[a-zA-Z.-]{0,4}[.]toml"
    ) {
        if let Some(place) = SettingsPlace::parse(&path) {
            prop_assert_eq!(place.path(), path);
        }
    }
}
