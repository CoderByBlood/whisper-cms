//! The manifest of an extension: every setting, and every problem at its place
//! (specs/020-extension-packages/contracts/manifest.md).

use application::configuration::{Problem, ProblemCode};
use application::extensions::{MANIFEST_SCHEMA, RESERVED_MANIFEST_SETTINGS};
use domain::extension::{ExtensionKind, HomePage};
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
                license = \"Apache-2.0\"\nhomepage = \"https://acme.example/gallery\"";
    let package =
        Package::plugin("acme/gallery", "1.2.0-rc.1").manifest_with("kind = \"plugin\"", more);
    let checked = Shop::with(&signed(package)).check(None, None).unwrap();
    let manifest = checked.manifest();
    assert_eq!(manifest.id().to_string(), "acme/gallery");
    assert_eq!(manifest.place().as_str(), "extensions/acme/gallery");
    assert_eq!(manifest.version.to_string(), "1.2.0-rc.1");
    assert_eq!(manifest.kind, ExtensionKind::Theme);
    assert_eq!(manifest.host.to_string(), "^0.1");
    let texts = [&manifest.name, &manifest.description, &manifest.license]
        .map(|text| text.as_ref().map(|text| text.as_str().to_owned()));
    assert_eq!(
        texts.map(Option::unwrap_or_default),
        ["Gallery", "Shows pictures.", "Apache-2.0"]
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
        ("host_interface", 5, "^0.1", "new"),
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
