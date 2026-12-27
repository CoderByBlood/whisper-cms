//! Contract tests of `validate_site` and `validate_settings` with hand-built files
//! (data-model.md; research R2, R3; FR-006 to FR-010).

use crate::support;

use std::path::PathBuf;

use application::configuration::{
    COMMAND_LINE, Invalid, Key, Node, Overrides, Position, Problem, ProblemCode, SourceFile, Value,
    validate_settings, validate_site,
};
use domain::configuration::{RepositorySource, SiteDirectory};
use support::{
    abs, entry, file, replace, settings, settings_file, site, site_entries, site_file, site_table,
    table, text,
};

fn problems(invalid: &Invalid) -> Vec<&Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .collect()
}

fn codes(invalid: &Invalid) -> Vec<(ProblemCode, Option<String>)> {
    problems(invalid)
        .into_iter()
        .map(|p| (p.code, p.setting.clone()))
        .collect()
}

/// The site file with `edit` applied to its top-level entries.
fn site_with(edit: impl FnOnce(&mut Vec<(Key, Node)>)) -> SourceFile {
    let mut entries = site_entries();
    edit(&mut entries);
    file(site(), entries)
}

/// The site file with `site` holding `entries`.
fn site_table_with(entries: Vec<(Key, Node)>) -> SourceFile {
    site_with(|top| replace(top, "site", entry(2, "site", table(entries))))
}

/// The site file with one `site` setting replaced, or removed when `value` is `None`.
fn site_setting(name: &str, value: Option<Value>) -> SourceFile {
    let mut entries: Vec<(Key, Node)> = site_table()
        .into_iter()
        .filter(|(key, _)| key.name != name)
        .collect();
    entries.extend(value.map(|value| entry(9, name, value)));
    site_table_with(entries)
}

fn environments(pairs: &[(&str, Value)]) -> SourceFile {
    let entries = pairs
        .iter()
        .zip(7..)
        .map(|((name, value), line)| entry(line, name, value.clone()))
        .collect();
    site_with(|top| {
        replace(
            top,
            "environments",
            entry(6, "environments", table(entries)),
        );
    })
}

fn one_problem(result: Result<impl std::fmt::Debug, Invalid>) -> Option<Problem> {
    result.err().and_then(|invalid| {
        let all: Vec<Problem> = problems(&invalid).into_iter().cloned().collect();
        assert_eq!(all.len(), 1, "{all:#?}");
        all.into_iter().next()
    })
}

#[test]
fn a_valid_site_configuration_builds_its_values() {
    let site = validate_site(&site_file()).unwrap();
    assert_eq!(site.title().as_str(), "Example");
    assert_eq!(site.description(), None);
    assert_eq!(site.base_address().as_str(), "https://example.com/");
    assert_eq!(site.time_zone().as_str(), "Europe/London");
    assert_eq!(
        site.environments()
            .branch("production")
            .map(domain::configuration::BranchName::as_str),
        Some("main")
    );
    assert_eq!(site.schema(), 1);
}

#[test]
fn the_time_zone_defaults_to_utc_and_the_description_is_optional() {
    let site = validate_site(&site_setting("time_zone", None)).unwrap();
    assert_eq!(site.time_zone().as_str(), "UTC");
    let described = validate_site(&site_setting(
        "description",
        Some(text("Line one\nline two")),
    ))
    .unwrap();
    assert_eq!(
        described
            .description()
            .map(domain::configuration::SiteDescription::as_str),
        Some("Line one\nline two")
    );
}

#[test]
fn each_required_site_setting_is_reported_missing() {
    for name in ["title", "base_address"] {
        let problem = one_problem(validate_site(&site_setting(name, None))).unwrap();
        assert_eq!(problem.code, ProblemCode::MissingSetting);
        assert_eq!(problem.setting.as_deref(), Some(&*format!("site.{name}")));
        assert_eq!(
            problem.position,
            Some(Position::new(2, 1)),
            "at the [site] table"
        );
        assert_eq!(problem.expected.as_deref(), Some("a string"));
    }
    for (index, name) in [(0, "schema"), (2, "environments")] {
        let problem = one_problem(validate_site(&site_with(|top| {
            top.remove(index);
        })))
        .unwrap();
        assert_eq!(problem.code, ProblemCode::MissingSetting);
        assert_eq!(problem.setting.as_deref(), Some(name));
        assert_eq!(problem.position, None);
    }
    let no_site = validate_site(&site_with(|top| {
        top.remove(1);
    }))
    .unwrap_err();
    assert_eq!(
        codes(&no_site),
        vec![
            (ProblemCode::MissingSetting, Some("site.title".to_owned())),
            (
                ProblemCode::MissingSetting,
                Some("site.base_address".to_owned())
            ),
        ]
    );
}

#[test]
fn values_of_the_wrong_kind_are_reported_with_both_kinds() {
    let problem = one_problem(validate_site(&site_setting(
        "title",
        Some(Value::Integer(3)),
    )))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
    assert_eq!(
        problem.message,
        "`site.title` must be a string, but is an integer"
    );
    assert_eq!(problem.position, Some(Position::new(9, 9)));

    let problem = one_problem(validate_site(&site_with(|top| {
        top[0] = entry(1, "schema", text("1"));
    })))
    .unwrap();
    assert_eq!(
        (problem.code, problem.setting.as_deref()),
        (ProblemCode::WrongType, Some("schema"))
    );

    let problem = one_problem(validate_site(&site_with(|top| {
        top[1] = entry(2, "site", text("Example"));
    })))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
    assert_eq!(problem.message, "`site` must be a table, but is a string");

    let problem = one_problem(validate_site(&site_with(|top| {
        top[2] = entry(6, "environments", Value::Array(Vec::new()));
    })))
    .unwrap();
    assert_eq!(
        (problem.code, problem.expected.as_deref()),
        (ProblemCode::WrongType, Some("a table of strings"))
    );

    let problem = one_problem(validate_site(&environments(&[(
        "production",
        Value::Boolean(true),
    )])))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
    assert_eq!(problem.setting.as_deref(), Some("environments.production"));

    let not_a_table = SourceFile {
        path: PathBuf::from(site()),
        root: Node {
            position: Position::new(1, 1),
            value: Value::Array(Vec::new()),
        },
    };
    let invalid = validate_site(&not_a_table).unwrap_err();
    assert_eq!(problems(&invalid)[0].code, ProblemCode::WrongType);
}

#[test]
fn unknown_settings_suggest_the_closest_name_when_it_is_close() {
    // `titel` is both unknown and leaves `title` missing.
    let invalid = validate_site(&site_table_with(
        site_table()
            .into_iter()
            .map(|(key, node)| {
                if key.name == "title" {
                    entry(3, "titel", node.value)
                } else {
                    (key, node)
                }
            })
            .collect(),
    ))
    .unwrap_err();
    let unknown = problems(&invalid)
        .into_iter()
        .find(|p| p.code == ProblemCode::UnknownSetting)
        .unwrap();
    assert_eq!(unknown.setting.as_deref(), Some("site.titel"));
    assert_eq!(unknown.help.as_deref(), Some("did you mean `site.title`?"));
    assert_eq!(unknown.position, Some(Position::new(3, 1)));
    assert_eq!(
        unknown.expected.as_deref(),
        Some(
            "one of `title`, `description`, `base_address`, `time_zone`, `language`, `default_category`, `theme`, `icon`, `plugin_order`"
        )
    );

    let far = one_problem(validate_site(&site_with(|top| {
        top.push(entry(10, "plugins", Value::Array(Vec::new())));
    })))
    .unwrap();
    assert_eq!(far.code, ProblemCode::UnknownSetting);
    assert_eq!(far.help, None);
    assert_eq!(
        far.expected.as_deref(),
        Some(
            "one of `schema`, `site`, `environments`, `taxonomies`, `types`, `fields`, \
             `permalinks`, `search`, `feeds`, `discovery`, `sitemap`, `robots`, `front_page`, `menus`, \
             `menu_locations`, `regions`, `library`, `media`, `redirects`, `html`, \
             `rate_limit`, `cors`"
        )
    );
}

#[test]
fn each_rejected_value_is_reported_without_the_value() {
    let secret = "s3cr3t-value";
    let cases = [
        site_setting("title", Some(text(""))),
        site_setting("title", Some(text(&format!(" {secret}")))),
        site_setting("description", Some(text(&format!("{secret}\u{7}")))),
        site_setting(
            "base_address",
            Some(text(&format!("ftp://{secret}.example/"))),
        ),
        site_setting(
            "base_address",
            Some(text(&format!("https://{secret}@example.com/"))),
        ),
        site_setting("time_zone", Some(text(secret))),
        environments(&[("production", text(&format!("{secret} x")))]),
        environments(&[("production", text(&format!("{secret}..x")))]),
        environments(&[]),
    ];
    for case in cases {
        let invalid = validate_site(&case).unwrap_err();
        for problem in problems(&invalid) {
            assert!(
                [ProblemCode::InvalidValue, ProblemCode::CredentialInAddress]
                    .contains(&problem.code),
                "{problem:?}"
            );
            for text in [
                Some(&problem.message),
                problem.expected.as_ref(),
                problem.help.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                assert!(!text.contains(secret), "{text}");
            }
        }
    }
}

#[test]
fn an_unknown_time_zone_suggests_a_close_one() {
    let problem = one_problem(validate_site(&site_setting(
        "time_zone",
        Some(text("Europe/Lodon")),
    )))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::InvalidValue);
    assert_eq!(
        problem.help.as_deref(),
        Some("did you mean `Europe/London`?")
    );
}

#[test]
fn credentials_in_the_base_address_have_their_own_code_and_help() {
    let problem = one_problem(validate_site(&site_setting(
        "base_address",
        Some(text("https://user:pw@example.com/")),
    )))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::CredentialInAddress);
    assert!(problem.help.unwrap().contains("credentials"));
}

#[test]
fn two_environments_on_one_branch_are_a_duplicate_branch() {
    let problem = one_problem(validate_site(&environments(&[
        ("production", text("main")),
        ("staging", text("main")),
    ])))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::DuplicateBranch);
    assert_eq!(problem.setting.as_deref(), Some("environments.staging"));
    assert_eq!(problem.position, Some(Position::new(8, 11)));
}

#[test]
fn too_many_environments_are_reported_at_the_table() {
    let many: Vec<(String, Value)> = (0..17)
        .map(|n| (format!("env{n}"), text(&format!("branch{n}"))))
        .collect();
    let pairs: Vec<(&str, Value)> = many.iter().map(|(n, v)| (n.as_str(), v.clone())).collect();
    let problem = one_problem(validate_site(&environments(&pairs))).unwrap();
    assert_eq!(problem.code, ProblemCode::InvalidValue);
    assert_eq!(problem.setting.as_deref(), Some("environments"));
    assert_eq!(problem.position, Some(Position::new(6, 16)));
}

#[test]
fn an_unsupported_schema_is_the_only_problem_reported() {
    for (version, words) in [(2, "newer release"), (0, "migrate")] {
        let problem = one_problem(validate_site(&site_with(|top| {
            top[0] = entry(1, "schema", Value::Integer(version));
            top.push(entry(10, "unknown", Value::Boolean(true)));
        })))
        .unwrap();
        assert_eq!(problem.code, ProblemCode::UnsupportedSchema);
        assert!(problem.message.contains(words), "{}", problem.message);
    }
    let problem = one_problem(validate_settings(
        Some(&file(
            settings(),
            vec![
                entry(1, "schema", Value::Integer(9)),
                entry(2, "site_directory", text(abs("/site"))),
            ],
        )),
        &Overrides::default(),
    ))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::UnsupportedSchema);
}

#[test]
fn independent_problems_are_reported_together_in_position_order() {
    let invalid = validate_site(&site_with(|top| {
        top[1] = entry(
            2,
            "site",
            table(vec![
                entry(3, "title", text("")),
                entry(4, "base_address", text("ftp://example.com/")),
                entry(5, "time_zone", text("Mars/Base")),
                entry(6, "colour", text("red")),
            ]),
        );
    }))
    .unwrap_err();
    let found: Vec<(ProblemCode, u32)> = problems(&invalid)
        .into_iter()
        .map(|p| (p.code, p.position.unwrap().line))
        .collect();
    assert_eq!(
        found,
        vec![
            (ProblemCode::InvalidValue, 3),
            (ProblemCode::InvalidValue, 4),
            (ProblemCode::InvalidValue, 5),
            (ProblemCode::UnknownSetting, 6),
        ]
    );
    assert_eq!(invalid.files[0].0, PathBuf::from(site()));
}

#[test]
fn settings_resolve_relative_paths_against_the_file() {
    let settings = validate_settings(
        Some(&file(
            settings(),
            vec![
                entry(1, "schema", Value::Integer(1)),
                entry(2, "site_directory", text("sites/blog")),
                entry(3, "repository", text("../repo")),
            ],
        )),
        &Overrides::default(),
    )
    .unwrap();
    assert_eq!(
        settings.site_directory().path(),
        PathBuf::from(abs("/home/me/sites/blog"))
    );
    assert_eq!(
        settings.repository(),
        Some(&RepositorySource::Local(PathBuf::from(abs(
            "/home/me/../repo"
        ))))
    );
}

#[test]
fn a_valid_settings_file_without_a_repository() {
    let settings = validate_settings(Some(&settings_file()), &Overrides::default()).unwrap();
    assert_eq!(
        settings.site_directory(),
        &SiteDirectory::new(PathBuf::from(abs("/site"))).unwrap()
    );
    assert_eq!(settings.repository(), None);
}

#[test]
fn overrides_take_precedence_and_resolve_against_their_base() {
    let overrides = Overrides {
        base: PathBuf::from(abs("/work")),
        site_directory: Some(PathBuf::from("other")),
        repository: Some("git@example.com:me/site.git".to_owned()),
        ..Overrides::default()
    };
    let settings = validate_settings(Some(&settings_file()), &overrides).unwrap();
    assert_eq!(
        settings.site_directory().path(),
        PathBuf::from(abs("/work/other"))
    );
    assert!(matches!(
        settings.repository(),
        Some(RepositorySource::Remote(_))
    ));

    let alone = validate_settings(None, &overrides).unwrap();
    assert_eq!(alone, settings);
}

#[test]
fn a_site_directory_given_by_override_need_not_be_in_the_file() {
    let overrides = Overrides {
        base: PathBuf::from(abs("/work")),
        site_directory: Some(PathBuf::from(abs("/s"))),
        repository: None,
        ..Overrides::default()
    };
    let only_schema = file(settings(), vec![entry(1, "schema", Value::Integer(1))]);
    assert!(validate_settings(Some(&only_schema), &overrides).is_ok());
    let problem =
        one_problem(validate_settings(Some(&only_schema), &Overrides::default())).unwrap();
    assert_eq!(problem.code, ProblemCode::MissingSetting);
}

#[test]
fn without_a_file_or_override_the_site_directory_is_missing() {
    let problem = one_problem(validate_settings(None, &Overrides::default())).unwrap();
    assert_eq!(problem.code, ProblemCode::MissingSetting);
    assert_eq!(problem.file, PathBuf::from(COMMAND_LINE));
    assert!(problem.help.unwrap().contains("--site-dir"));
}

#[test]
fn invalid_overrides_are_reported_against_the_command_line() {
    let overrides = Overrides {
        base: PathBuf::from(abs("/work")),
        site_directory: None,
        repository: Some("http://example.com/site.git".to_owned()),
        ..Overrides::default()
    };
    let problem = one_problem(validate_settings(Some(&settings_file()), &overrides)).unwrap();
    assert_eq!(problem.code, ProblemCode::InsecureAddress);
    assert_eq!(problem.file, PathBuf::from(COMMAND_LINE));
    assert!(problem.help.unwrap().contains("WHISPER_REPOSITORY"));

    let overrides = Overrides {
        base: PathBuf::new(),
        site_directory: Some(PathBuf::from("relative")),
        repository: None,
        ..Overrides::default()
    };
    let problem = one_problem(validate_settings(None, &overrides)).unwrap();
    assert_eq!(problem.code, ProblemCode::InvalidValue);
    assert!(problem.help.unwrap().contains("WHISPER_SITE_DIR"));
}

#[test]
fn site_settings_in_local_settings_say_where_they_belong() {
    let invalid = validate_settings(
        Some(&file(
            settings(),
            vec![
                entry(1, "schema", Value::Integer(1)),
                entry(2, "site_directory", text(abs("/site"))),
                entry(3, "title", text("Example")),
                entry(4, "site_dir", text(abs("/x"))),
            ],
        )),
        &Overrides::default(),
    )
    .unwrap_err();
    let found = problems(&invalid);
    assert_eq!(found[0].code, ProblemCode::SiteSettingInLocalSettings);
    assert!(found[0].help.as_deref().unwrap().contains("site.toml"));
    assert_eq!(found[1].code, ProblemCode::UnknownSetting);
    assert_eq!(
        found[1].help.as_deref(),
        Some("did you mean `site_directory`?")
    );
}

#[test]
fn repository_addresses_with_credentials_or_no_encryption_are_refused() {
    for (address, code) in [
        (
            "https://user:pw@example.com/r.git",
            ProblemCode::CredentialInAddress,
        ),
        ("git://example.com/r.git", ProblemCode::InsecureAddress),
        ("ftp://example.com/r.git", ProblemCode::InvalidValue),
    ] {
        let problem = one_problem(validate_settings(
            Some(&file(
                settings(),
                vec![
                    entry(1, "schema", Value::Integer(1)),
                    entry(2, "site_directory", text(abs("/site"))),
                    entry(3, "repository", text(address)),
                ],
            )),
            &Overrides::default(),
        ))
        .unwrap();
        assert_eq!(problem.code, code, "{address}");
        assert!(!problem.message.contains("pw"));
    }
    let problem = one_problem(validate_settings(
        Some(&file(
            settings(),
            vec![
                entry(1, "schema", Value::Integer(1)),
                entry(2, "site_directory", Value::Integer(3)),
            ],
        )),
        &Overrides::default(),
    ))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
}

#[test]
fn a_malformed_environment_name_is_reported_at_its_key() {
    let problem = one_problem(validate_site(&environments(&[(
        "Production",
        text("main"),
    )])))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::InvalidValue);
    assert_eq!(problem.setting.as_deref(), Some("environments.Production"));
    assert_eq!(problem.position, Some(Position::new(7, 1)));
}

#[test]
fn every_site_setting_name_is_refused_in_local_settings() {
    for name in [
        "site",
        "title",
        "description",
        "base_address",
        "time_zone",
        "environments",
    ] {
        let problem = one_problem(validate_settings(
            Some(&file(
                settings(),
                vec![
                    entry(1, "schema", Value::Integer(1)),
                    entry(2, "site_directory", text(abs("/site"))),
                    entry(3, name, text("x")),
                ],
            )),
            &Overrides::default(),
        ))
        .unwrap();
        assert_eq!(
            problem.code,
            ProblemCode::SiteSettingInLocalSettings,
            "{name}"
        );
        assert_eq!(problem.position, Some(Position::new(3, 1)));
    }
}

#[test]
fn ssh_addresses_with_a_user_name_are_accepted() {
    for address in [
        "git@example.com:me/site.git",
        "ssh://git@example.com/me/site.git",
        "ssh://git@example.com:2222/me/site.git",
        "https://example.com/me/site.git",
    ] {
        let settings = validate_settings(
            Some(&file(
                settings(),
                vec![
                    entry(1, "schema", Value::Integer(1)),
                    entry(2, "site_directory", text(abs("/site"))),
                    entry(3, "repository", text(address)),
                ],
            )),
            &Overrides::default(),
        );
        assert!(
            matches!(
                settings.as_ref().map(|s| s.repository()),
                Ok(Some(RepositorySource::Remote(_)))
            ),
            "{address}: {settings:?}"
        );
    }
}
