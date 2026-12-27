//! What random settings files give an extension (specs/029-extension-configuration SC-003).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use adapter_config::TomlFiles;
use application::extensions::{SettingsFiles, SiteSettings, check_settings, parse_manifest};
use domain::configuration::{BaseAddress, BranchName, EnvironmentName, Environments};
use domain::setting::FileValues;
use testkit::fakes::FakePackageFiles;
use testkit::packages::Package;
use testkit::random_settings::{DECLARED, file, problem};

/// Reads the `count` files from `first` on as a server does: each is refused, or gives values that keep
/// every rule. How many gave values.
pub fn read(first: u64, count: u64) -> u64 {
    let package = Package::plugin("acme/shop", "1.0.0").stating(&format!(
        "[capabilities.read-settings]\nneed = \"required\"\n{DECLARED}"
    ));
    let text = package.text("extension.toml");
    let manifest = parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes());
    let manifest = manifest.unwrap();
    let name = EnvironmentName::new("production").unwrap();
    let branch = BranchName::new("main").unwrap();
    let environments = Environments::new([(name.clone(), branch)].into()).unwrap();
    let site = SiteSettings {
        folder: Path::new("/site/settings"),
        environments: &environments,
        serving: Some(&name),
        theme: None,
        base: &BaseAddress::parse("https://example.org/blog/").unwrap(),
        library: domain::media::Library::NONE,
    };
    let path = site.folder.join("acme/shop/settings.toml");
    let mut given = 0;
    for seed in first..first + count {
        let files = FakePackageFiles::default().with_file(&path, file(seed));
        let found = SettingsFiles::find(&files, &site);
        let checked = check_settings(
            (&files, &TomlFiles),
            &manifest,
            &found,
            &site,
            &FileValues::default(),
        );
        let settings = checked.settings(&name);
        assert_eq!(settings.is_none(), !checked.problems.is_empty(), "{seed}");
        if let Some(settings) = settings {
            assert_eq!(problem(&settings.json()), None, "{seed}");
            given += 1;
        }
    }
    given
}

#[test]
fn a_random_file_is_refused_or_keeps_every_rule() {
    let given = read(0, 2_000);
    // Neither is an exception.
    assert!((400..1_800).contains(&given), "{given}");
}
