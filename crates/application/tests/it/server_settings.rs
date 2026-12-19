//! Contract tests of the `[server]` local settings (specs/018-server-runtime
//! contracts/whisper-cli.md, FR-007).

use crate::support;

use application::configuration::{
    Invalid, Key, Node, Overrides, ProblemCode, Value, validate_settings,
};
use domain::configuration::{InstanceSettings, ServerSettings};
use support::{abs, entry, file, settings, table, text};

/// A settings file whose `server` table holds `entries`, read with `overrides`.
fn with_server(
    entries: Vec<(Key, Node)>,
    overrides: &Overrides,
) -> Result<InstanceSettings, Invalid> {
    let entries = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site_directory", text(abs("/site"))),
        entry(3, "server", table(entries)),
    ];
    validate_settings(Some(&file(settings(), entries)), overrides)
}

/// The setting, code, message, and help of each problem.
fn problems(invalid: &Invalid) -> Vec<(String, ProblemCode, String, String)> {
    let all = invalid.files.iter().flat_map(|(_, found)| found.iter());
    all.map(|p| {
        (
            p.setting.clone().unwrap_or_default(),
            p.code,
            p.message.clone(),
            p.help.clone().unwrap_or_default(),
        )
    })
    .collect()
}

#[test]
fn without_settings_the_server_is_reachable_from_this_machine_only() {
    let loaded = with_server(vec![], &Overrides::default()).unwrap();
    assert_eq!(loaded.server(), &ServerSettings::default());
}

#[test]
fn the_file_gives_the_address_and_the_environment_and_an_override_wins() {
    let entries = || {
        vec![
            entry(4, "listen", text("0.0.0.0:80")),
            entry(5, "environment", text("production")),
        ]
    };
    let shown = |overrides: &Overrides| {
        let loaded = with_server(entries(), overrides).unwrap();
        let server = loaded.server().clone();
        let environment = server.environment.map(|name| name.to_string());
        (server.listen.to_string(), environment)
    };
    let environment = |name: &str| Some(name.to_owned());
    assert_eq!(
        shown(&Overrides::default()),
        ("0.0.0.0:80".to_owned(), environment("production"))
    );
    let overrides = Overrides {
        listen: Some("[::1]:0".to_owned()),
        environment: Some("staging".to_owned()),
        ..Overrides::default()
    };
    assert_eq!(
        shown(&overrides),
        ("[::1]:0".to_owned(), environment("staging"))
    );
}

#[test]
fn every_refused_value_is_reported_where_it_was_given() {
    let invalid = with_server(
        vec![
            entry(4, "listen", text("localhost:80")),
            entry(5, "environment", text("Production")),
        ],
        &Overrides::default(),
    )
    .unwrap_err();
    let found = problems(&invalid);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "server.listen");
    assert_eq!(found[0].1, ProblemCode::InvalidValue);
    assert!(found[0].2.contains("an IP address and a port"), "{found:?}");
    assert_eq!(found[1].0, "server.environment");

    let wrong = with_server(
        vec![entry(4, "listen", Value::Integer(80))],
        &Overrides::default(),
    );
    assert_eq!(problems(&wrong.unwrap_err())[0].1, ProblemCode::WrongType);

    let overrides = Overrides {
        listen: Some("8080".to_owned()),
        environment: Some(String::new()),
        ..Overrides::default()
    };
    let found = problems(&with_server(vec![], &overrides).unwrap_err());
    assert_eq!(found[0].0, "server.listen");
    assert!(found[0].3.contains("WHISPER_LISTEN"), "{found:?}");
    assert!(found[1].3.contains("--environment"), "{found:?}");
}
