//! The files of a new project (specs/024-extension-sdk research R15, data-model.md `StarterSpec`
//! and `StarterFile`).

use application::extensions::starter::{CHILD, StarterError, child_files, files, paths};
use domain::extension::project::Language;
use domain::extension::starter::{SdkSource, StarterFile, StarterSpec};
use domain::extension::{ExtensionKind, ExtensionVersion};
use domain::policy::ExtensionId;

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn spec(language: Language, sdk: SdkSource) -> StarterSpec {
    StarterSpec {
        kind: ExtensionKind::Plugin,
        language,
        id: ExtensionId::parse("acme/seo").unwrap(),
        sdk,
        media: false,
    }
}

/// A checkout of WhisperCMS.
fn source() -> SdkSource {
    SdkSource::Path("/src".to_owned())
}

const EVERY: &str = "{{id}} {{name}} {{package}} {{sdk}} {{sdk_test}}";

#[test]
fn each_language_has_its_own_fixed_files() {
    assert_eq!(
        paths(&spec(Language::Rust, source())),
        [
            "Cargo.toml",
            "src/lib.rs",
            "tests/hello.toml",
            "tests/notice.toml",
            "tests/hello.rs",
            "README.md",
            ".gitignore"
        ]
    );
    assert_eq!(
        paths(&spec(Language::AssemblyScript, source())),
        [
            "package.json",
            "assembly/index.ts",
            "assembly/tsconfig.json",
            "tests/hello.toml",
            "tests/notice.toml",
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
        assert_eq!(made, paths(&spec(language, source())));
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

/// specs/025-theme-runtime FR-027.
#[test]
fn a_theme_has_the_same_pages_in_each_language() {
    let of = |language| {
        let spec = StarterSpec {
            kind: ExtensionKind::Theme,
            ..spec(language, SdkSource::Path("/src".to_owned()))
        };
        // An expression of the theme's own templates is no placeholder.
        let made = files(&spec, |spec, _| {
            (spec.kind == ExtensionKind::Theme).then_some("{{ item.title }} {{id}} {{- x }}")
        });
        made.unwrap_err()
    };
    for language in Language::ALL {
        let StarterError::Unfilled { placeholder, .. } = of(language) else {
            panic!("the expression with `{{{{-` is taken for a placeholder");
        };
        assert_eq!(placeholder, "{{- x }}");
        let theme = StarterSpec {
            kind: ExtensionKind::Theme,
            ..spec(language, source())
        };
        let paths = paths(&theme);
        for shared in [
            "templates/layout.html",
            "templates/404.html",
            "templates/index.html",
            "templates/parts/words.html",
            "assets/mode.js",
            "assets/site.css",
            "tests/pages.toml",
            "tests/site/site.toml",
        ] {
            assert!(paths.contains(&shared), "{shared}");
        }
        let spec = StarterSpec {
            kind: ExtensionKind::Theme,
            ..spec(language, SdkSource::Path("/src".to_owned()))
        };
        let made = files(&spec, |_, _| Some("{{ item.title }} {{id}}")).unwrap();
        assert_eq!(made.len(), paths.len());
        assert_eq!(made[0].text, "{{ item.title }} acme/seo");
    }
}

/// specs/033-child-themes FR-029.
#[test]
fn the_files_of_a_child_theme_name_its_parent_and_the_version_of_it() {
    let id = |text: &str| ExtensionId::parse(text).unwrap();
    let version = ExtensionVersion::parse("1.2.3").unwrap();
    let (own, parent) = (id("acme/harbour"), id("acme/plain"));
    let files = |template| child_files(&own, (&parent, &version), template);
    let made = files(|_| Some("{{id}} {{name}} {{parent}} ^{{version}} {{ title }}")).unwrap();
    let paths: Vec<_> = made.iter().map(|file| file.path).collect();
    assert_eq!(paths, CHILD);
    assert_eq!(
        made[0].text,
        "acme/harbour Harbour acme/plain ^1.2.3 {{ title }}"
    );
    let missing = files(|path| (path != "README.md").then_some(""));
    assert_eq!(missing, Err(StarterError::Missing { path: "README.md" }));
}

/// specs/037-media-references research R14.
#[test]
fn a_provider_of_media_has_its_own_files_in_each_language() {
    for (language, settings) in [
        (Language::Rust, "Cargo.toml"),
        (Language::AssemblyScript, "package.json"),
    ] {
        let spec = StarterSpec {
            media: true,
            ..spec(language, source())
        };
        let made = files(&spec, |spec, _| spec.media.then_some("{{id}}")).unwrap();
        let made: Vec<_> = made.iter().map(|file| file.path).collect();
        assert_eq!(made, paths(&spec));
        assert_eq!(made[0], settings);
        assert!(made.contains(&"tests/media.toml"));
        assert!(!made.contains(&"tests/hello.toml"));
    }
}
