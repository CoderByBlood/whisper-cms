//! The files of a new project (specs/024-extension-sdk research R15, data-model.md `StarterSpec`
//! and `StarterFile`).

use application::extensions::starter::{StarterError, files, paths};
use domain::extension::project::Language;
use domain::extension::starter::{SdkSource, StarterFile, StarterSpec};
use domain::policy::ExtensionId;

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn spec(language: Language, sdk: SdkSource) -> StarterSpec {
    StarterSpec {
        language,
        id: ExtensionId::parse("acme/seo").unwrap(),
        sdk,
    }
}

const EVERY: &str = "{{id}} {{name}} {{package}} {{sdk}} {{sdk_test}}";

#[test]
fn each_language_has_its_own_fixed_files() {
    assert_eq!(
        paths(Language::Rust),
        [
            "Cargo.toml",
            "src/lib.rs",
            "tests/hello.toml",
            "tests/hello.rs",
            "README.md",
            ".gitignore"
        ]
    );
    assert_eq!(
        paths(Language::AssemblyScript),
        [
            "package.json",
            "assembly/index.ts",
            "assembly/tsconfig.json",
            "tests/hello.toml",
            "README.md",
            ".gitignore"
        ]
    );
    for language in Language::ALL {
        let made = files(
            &spec(language, SdkSource::Path("/src".to_owned())),
            |_, _| Some("x"),
        )
        .unwrap();
        let made: Vec<&str> = made.iter().map(|file| file.path).collect();
        assert_eq!(made, paths(language));
    }
}

#[test]
fn every_placeholder_is_filled_from_the_spec() {
    let tag = SdkSource::Git {
        tag: "v0.1.0".to_owned(),
    };
    let rust = files(&spec(Language::Rust, tag.clone()), |_, _| Some(EVERY)).unwrap();
    let git = r#"{ git = "https://github.com/CoderByBlood/whisper-cms", tag = "v0.1.0" }"#;
    assert_eq!(
        rust[0],
        StarterFile {
            path: "Cargo.toml",
            text: format!("acme/seo Seo acme-seo {git} {git}"),
        }
    );
    let script = files(&spec(Language::AssemblyScript, tag), |_, _| Some(EVERY)).unwrap();
    assert_eq!(
        script[0].text,
        format!(
            "acme/seo Seo acme-seo \"git+https://github.com/CoderByBlood/whisper-cms.git#v0.1.0\" {git}"
        )
    );
    let checkout = SdkSource::Path("/src/whisper".to_owned());
    let rust = files(&spec(Language::Rust, checkout.clone()), |_, _| {
        Some("{{sdk}} {{sdk_test}}")
    })
    .unwrap();
    assert_eq!(
        rust[0].text,
        r#"{ path = "/src/whisper/crates/sdk" } { path = "/src/whisper/crates/sdk-test" }"#
    );
    let script = files(&spec(Language::AssemblyScript, checkout), |_, _| {
        Some("{{sdk}}")
    })
    .unwrap();
    assert_eq!(script[0].text, r#""file:/src/whisper""#);
}

#[test]
fn a_template_that_is_missing_or_left_unfilled_is_an_error() {
    let source = SdkSource::Path("/src".to_owned());
    let missing = files(&spec(Language::Rust, source.clone()), |_, path| {
        (path != "README.md").then_some("x")
    });
    assert_eq!(missing, Err(StarterError::Missing { path: "README.md" }));
    assert_eq!(
        missing.unwrap_err().to_string(),
        "there is no template for `README.md`"
    );
    let unfilled = files(&spec(Language::AssemblyScript, source.clone()), |_, _| {
        Some("{{id}} {{version}}")
    });
    let error = StarterError::Unfilled {
        path: "package.json",
        placeholder: "{{version}}".to_owned(),
    };
    assert_eq!(unfilled, Err(error.clone()));
    assert_eq!(
        error.to_string(),
        "the template for `package.json` has the placeholder `{{version}}`, which nothing fills"
    );
    // An opening without its close is left unfilled too.
    let open = files(&spec(Language::Rust, source), |_, _| Some("{{name"));
    assert_eq!(
        open,
        Err(StarterError::Unfilled {
            path: "Cargo.toml",
            placeholder: "{{name}}".to_owned(),
        })
    );
}

#[test]
fn the_same_spec_and_templates_give_the_same_files() {
    let source = SdkSource::Git {
        tag: "91201c8".to_owned(),
    };
    let once = files(&spec(Language::Rust, source.clone()), |_, _| Some(EVERY));
    let again = files(&spec(Language::Rust, source), |_, _| Some(EVERY));
    assert_eq!(once, again);
    assert!(once.unwrap()[0].text.contains(r#"rev = "91201c8""#));
}
