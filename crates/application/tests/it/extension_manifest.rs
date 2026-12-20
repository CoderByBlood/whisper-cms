//! The manifest of an extension: every setting, and every problem at its place
//! (specs/020-extension-packages/contracts/manifest.md).

use application::configuration::{Problem, ProblemCode};
use application::extensions::{CAPABILITY_SCHEMA, MANIFEST_SCHEMA, RESERVED_MANIFEST_SETTINGS};
use domain::extension::{Capability, ExtensionKind, HomePage, Need, Requests};
use testkit::packages::Package;

use crate::support::packages::{Shop, place, problems, signed};

/// The problems of a package whose manifest has `from` replaced by `to`.
fn refused(from: &str, to: &str) -> Vec<Problem> {
    let package = Package::plugin("acme/gallery", "1.2.0").manifest_with(from, to);
    problems(Shop::with(&signed(package)).check(None, None))
}

#[test]
fn every_setting_is_read() {
    let more = "kind = \"theme\"\nname = \"Gallery\"\ndescription = \"Shows pictures.\"\n\
                license = \"Apache-2.0\"\nhomepage = \"https://acme.example/gallery\"\n\
                [capabilities.log]\nneed = \"optional\"";
    let package = Package::plugin("acme/gallery", "1.2.0-rc.1").manifest_with(
        "kind = \"plugin\"\nhost_interface = \"^0.2\"\n",
        &format!("host_interface = \"^0.2\"\n{more}"),
    );
    let checked = Shop::with(&signed(package)).check(None, None).unwrap();
    let manifest = checked.manifest();
    assert_eq!(manifest.id().to_string(), "acme/gallery");
    assert_eq!(manifest.place().as_str(), "extensions/acme/gallery");
    assert_eq!(manifest.version.to_string(), "1.2.0-rc.1");
    assert_eq!(manifest.kind, ExtensionKind::Theme);
    assert_eq!(manifest.host.to_string(), "^0.2");
    let texts = [&manifest.name, &manifest.description, &manifest.license]
        .map(|text| text.as_ref().map(|text| text.as_str().to_owned()));
    assert_eq!(
        texts.map(Option::unwrap_or_default),
        ["Gallery", "Shows pictures.", "Apache-2.0"]
    );
    assert_eq!(
        manifest.capabilities,
        Requests::from([(Capability::Log, Need::Optional)])
    );
    assert_eq!(
        manifest.homepage.as_ref().map(HomePage::as_str),
        Some("https://acme.example/gallery")
    );
}

#[test]
fn each_value_that_is_not_valid_is_reported_at_its_place() {
    for (setting, line, from, to) in [
        ("id", 2, "acme/gallery", "gallery"),
        ("id", 2, "acme/gallery", "acme/con"),
        ("version", 3, "1.2.0", "1.2"),
        ("kind", 4, "\"plugin\"", "\"widget\""),
        ("host_interface", 5, "^0.2", "new"),
        ("name", 4, "kind", "name = \"a\u{202e}b\"\nkind"),
        ("description", 4, "kind", "description = \"\"\nkind"),
        ("license", 4, "kind", "license = \"a\u{7}\"\nkind"),
        (
            "homepage",
            4,
            "kind",
            "homepage = \"https://a:b@acme.example\"\nkind",
        ),
    ] {
        let found = refused(from, to);
        let [problem] = found.as_slice() else {
            panic!("{setting}: {found:?}");
        };
        let code = match setting {
            "homepage" => ProblemCode::CredentialInAddress,
            _ => ProblemCode::InvalidValue,
        };
        assert_eq!(place(problem), ("extension.toml".to_owned(), code));
        assert_eq!(problem.setting.as_deref(), Some(setting));
        assert_eq!(problem.position.map(|at| at.line), Some(line), "{setting}");
    }
}

#[test]
fn every_required_setting_is_missed_and_every_type_compared() {
    let empty = Package::plugin("a/b", "1.0.0").with("extension.toml", b"name = 1\nschema = 1\n");
    let found = problems(Shop::with(&signed(empty)).check(None, None));
    let of = |code| {
        let found = found.iter().filter(move |problem| problem.code == code);
        let mut settings: Vec<_> = found.filter_map(|p| p.setting.as_deref()).collect();
        settings.sort_unstable();
        settings
    };
    let mut required: Vec<_> = MANIFEST_SCHEMA
        .iter()
        .filter(|field| field.required && field.name != "schema")
        .map(|field| field.name)
        .collect();
    required.sort_unstable();
    assert_eq!(of(ProblemCode::MissingSetting), required);
    assert_eq!(of(ProblemCode::WrongType), ["name"]);
    assert_eq!(found.len(), required.len() + 1);
}

#[test]
fn an_unknown_setting_is_refused_with_a_suggestion() {
    let found = refused("version", "versoin");
    let unknown = found.iter().find(|p| p.code == ProblemCode::UnknownSetting);
    let help = unknown.and_then(|problem| problem.help.clone()).unwrap();
    assert!(help.contains("`version`"), "{help}");
}

#[test]
fn settings_of_later_versions_are_refused_as_such() {
    for setting in RESERVED_MANIFEST_SETTINGS {
        let found = refused("kind", &format!("{setting} = true\nkind"));
        assert_eq!(found.len(), 1, "{setting}");
        assert_eq!(found[0].code, ProblemCode::NotSupportedYet);
        assert_eq!(found[0].setting.as_deref(), Some(*setting));
    }
}

#[test]
fn another_schema_version_is_the_only_problem() {
    let found = refused("schema = 1", "schema = 2\nwhatever = 1");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, ProblemCode::UnsupportedSchema);
}

#[test]
fn what_is_no_document_is_refused() {
    for bytes in [b"nonsense".as_slice(), b"\xff", b"\xEF\xBB\xBFschema = 1"] {
        let package = Package::plugin("a/b", "1.0.0").with("extension.toml", bytes);
        let found = problems(Shop::with(&signed(package)).check(None, None));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(place(&found[0]).0, "extension.toml");
    }
}

/// The problems of a manifest with `more` at its end, from line 6 on.
fn with(more: &str) -> Vec<Problem> {
    let end = "host_interface = \"^0.2\"\n";
    refused(end, &format!("{end}{more}"))
}

/// The setting, line, and code of each problem of a manifest with `more` at its end.
fn found(more: &str) -> Vec<(String, u32, ProblemCode)> {
    with(more)
        .into_iter()
        .map(|p| {
            let line = p.position.map_or(0, |at| at.line);
            (p.setting.unwrap_or_default(), line, p.code)
        })
        .collect()
}

#[test]
fn every_problem_of_a_request_is_reported_where_it_is() {
    for (more, setting, line, code) in [
        (
            "capabilities = 1\n",
            "capabilities",
            6,
            ProblemCode::WrongType,
        ),
        (
            "[capabilities]\nlog = \"required\"\n",
            "capabilities.log",
            7,
            ProblemCode::WrongType,
        ),
        (
            "[capabilities.log]\n",
            "capabilities.log.need",
            6,
            ProblemCode::MissingSetting,
        ),
        (
            "[capabilities.log]\nneed = 1\n",
            "capabilities.log.need",
            7,
            ProblemCode::WrongType,
        ),
        (
            "[capabilities.log]\nneed = \"maybe\"\n",
            "capabilities.log.need",
            7,
            ProblemCode::InvalidValue,
        ),
        (
            "[capabilities.log]\nneed = \"required\"\nneeds = 1\n",
            "capabilities.log.needs",
            8,
            ProblemCode::UnknownSetting,
        ),
        (
            "[capabilities.lgo]\nneed = \"required\"\n",
            "capabilities.lgo",
            6,
            ProblemCode::UnknownCapability,
        ),
    ] {
        assert_eq!(found(more), [(setting.to_owned(), line, code)], "{more}");
    }
    // All of them at once.
    let both = found("[capabilities.log]\nneed = 1\n[capabilities.lgo]\nx = 1\n");
    let codes: Vec<_> = both
        .into_iter()
        .map(|(_, line, code)| (line, code))
        .collect();
    assert_eq!(
        codes,
        [
            (7, ProblemCode::WrongType),
            (8, ProblemCode::UnknownCapability),
            (8, ProblemCode::MissingSetting),
            (9, ProblemCode::UnknownSetting),
        ]
    );
}

#[test]
fn a_request_that_is_wrong_is_shown_with_what_is_right() {
    let help = |more: &str| with(more).remove(0).help.unwrap_or_default();
    assert_eq!(
        help("[capabilities.logs]\nneed = \"required\"\n"),
        "did you mean `log`?"
    );
    assert!(help("[capabilities.all]\nneed = \"required\"\n").contains("update WhisperCMS"));
    assert!(help("[capabilities.log]\n").contains("need = \"required\""));
    let needs = CAPABILITY_SCHEMA.iter().map(|field| field.name);
    assert_eq!(needs.collect::<Vec<_>>(), ["need"]);
}
