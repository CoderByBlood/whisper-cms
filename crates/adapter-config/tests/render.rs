//! Contract tests of the rendered starter files: each parses and validates back to the same
//! values and explains every setting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use adapter_config::{parse, render_settings, render_site_configuration};
use application::configuration::{
    Overrides, Position, SETTINGS_SCHEMA, SITE_SCHEMA, SourceFile, validate_settings, validate_site,
};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    RepositorySource, SiteConfiguration, SiteDescription, SiteDirectory, SiteTitle, TimeZoneName,
};

fn site(description: Option<&str>) -> Result<SiteConfiguration, InvalidValue> {
    Ok(SiteConfiguration::new(
        SiteTitle::new("Ann's \"notes\" \\ ☕")?,
        description.map(SiteDescription::new).transpose()?,
        BaseAddress::parse("http://localhost:8080/")?,
        TimeZoneName::parse("America/New_York")?,
        Environments::new(BTreeMap::from([
            (
                EnvironmentName::new("production")?,
                BranchName::new("main")?,
            ),
            (
                EnvironmentName::new("preview")?,
                BranchName::new("preview/next")?,
            ),
        ]))?,
    ))
}

fn file(path: &str, text: &str) -> Result<SourceFile, Vec<(Position, String)>> {
    parse(text).map(|root| SourceFile {
        path: PathBuf::from(path),
        root,
    })
}

#[test]
fn the_starter_site_configuration_validates_back_to_the_same_values() {
    for description in [None, Some("Line one\nline \"two\"")] {
        let site = site(description).unwrap();
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert_eq!(read.fingerprint(), site.fingerprint());
    }
}

#[test]
fn the_starter_site_configuration_explains_every_setting_and_shows_examples() {
    let text = render_site_configuration(&site(None).unwrap());
    for field in SITE_SCHEMA {
        assert!(
            text.contains(&format!("# {}\n", field.summary)),
            "{}",
            field.name
        );
    }
    assert!(text.contains("# description = "));
    assert!(text.contains("# staging = \"staging\""));
    assert!(text.contains("docs/configuration.md"));
}

#[test]
fn the_settings_file_validates_back_to_the_same_values() {
    let directory = SiteDirectory::new(std::env::temp_dir().join("site \"q\"")).unwrap();
    let sources = [
        None,
        Some(RepositorySource::parse("git@example.com:me/site.git", Path::new("/")).unwrap()),
        Some(RepositorySource::Local(std::env::temp_dir().join("repo"))),
    ];
    for repository in sources {
        let settings = InstanceSettings::new(directory.clone(), repository);
        let text = render_settings(&settings);
        let path = std::env::temp_dir().join("instance.toml");
        let read = validate_settings(
            Some(&file(&path.to_string_lossy(), &text).unwrap()),
            &Overrides::default(),
        )
        .unwrap();
        assert_eq!(read, settings, "{text}");
        for field in SETTINGS_SCHEMA {
            assert!(
                text.contains(&format!("# {}\n", field.summary)),
                "{}",
                field.name
            );
        }
    }
}
