//! Contract tests of `check_serving_way` (specs/019-ingress-controller contracts/configuration.md): each
//! reason why a server would not start has its setting and its file.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::{
    LoadedConfiguration, Origin, Overrides, ProblemCode, SettingsLocation, check_serving_way, load,
};
use domain::configuration::{BaseAddress, ServerSettings, SiteConfiguration};
use domain::serving_way::{CertificateSource, HostName, HttpListen};
use testkit::fakes::{FakeConfigurationFiles, FakeMetrics};

use crate::support::{settings, settings_file, site, site_file};

/// A valid configuration with `server` and the base address `base`.
fn loaded(server: ServerSettings, base: &str) -> LoadedConfiguration {
    let files = FakeConfigurationFiles::default()
        .with_file(Path::new(settings()), settings_file().root)
        .with_file(Path::new(site()), site_file().root);
    let location = SettingsLocation {
        path: settings().into(),
        origin: Origin::Option,
    };
    let metrics = FakeMetrics::default();
    let found = load(&files, &metrics, &location, &Overrides::default()).unwrap();
    let site = SiteConfiguration::new(
        found.site.title().clone(),
        None,
        BaseAddress::parse(base).unwrap(),
        found.site.time_zone().clone(),
        found.site.environments().clone(),
    );
    LoadedConfiguration {
        settings: found.settings.with_server(server),
        site,
        ..found
    }
}

/// The file and the setting of each problem of `server` with the base address `base`.
fn problems(server: ServerSettings, base: &str) -> Vec<(String, String)> {
    let invalid = check_serving_way(&loaded(server, base), Path::new("settings.toml")).unwrap_err();
    let all = invalid.files.iter().flat_map(|(file, found)| {
        let file = file.file_name().unwrap().to_string_lossy().into_owned();
        found.iter().map(move |problem| {
            assert_eq!(problem.code, ProblemCode::InvalidValue);
            assert_ne!(problem.message, "");
            (file.clone(), problem.setting.clone().unwrap())
        })
    });
    all.collect()
}

fn one(file: &str, setting: &str) -> Vec<(String, String)> {
    vec![(file.to_owned(), setting.to_owned())]
}

#[test]
fn each_reason_names_the_setting_to_change() {
    let https = "https://example.com/";
    let local = ServerSettings::default;
    let own = || ServerSettings {
        certificate: Some(CertificateSource::Own {
            chain: "/chain.pem".into(),
            key: "/key.pem".into(),
        }),
        ..local()
    };
    let others = ServerSettings {
        listen: "192.0.2.1:8080".parse().unwrap(),
        ..local()
    };
    assert_eq!(
        problems(others, https),
        one("settings.toml", "server.listen")
    );
    let both = ServerSettings {
        behind_proxy: true,
        ..own()
    };
    assert_eq!(
        problems(both, https),
        one("settings.toml", "server.behind_proxy")
    );
    let plain = ServerSettings {
        http_listen: HttpListen::At("127.0.0.1:8081".parse().unwrap()),
        ..local()
    };
    assert_eq!(
        problems(plain, https),
        one("settings.toml", "server.http_listen")
    );
    let same = ServerSettings {
        http_listen: HttpListen::At(own().listen),
        ..own()
    };
    assert_eq!(
        problems(same, https),
        one("settings.toml", "server.http_listen")
    );
    let twice = ServerSettings {
        additional_hosts: vec![HostName::parse("example.com").unwrap()],
        ..own()
    };
    assert_eq!(
        problems(twice, https),
        one("settings.toml", "server.additional_hosts")
    );
    assert_eq!(
        problems(own(), "http://example.com/"),
        one("site.toml", "site.base_address")
    );
}
