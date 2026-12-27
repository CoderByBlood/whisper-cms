//! Where a new project gets the SDK, and its names (specs/024-extension-sdk data-model.md
//! `StarterSpec`, research R16).

use domain::extension::ExtensionKind;
use domain::extension::project::Language;
use domain::extension::starter::{REPOSITORY, SdkSource, StarterSpec};
use domain::policy::ExtensionId;

#[test]
fn a_tag_a_commit_and_a_checkout_are_written_as_cargo_and_npm_take_them() {
    let tag = SdkSource::Git {
        tag: "v0.1.0".to_owned(),
    };
    assert_eq!(
        tag.cargo("crates/sdk"),
        format!("{{ git = \"{REPOSITORY}\", tag = \"v0.1.0\" }}")
    );
    assert_eq!(tag.npm(), format!("\"git+{REPOSITORY}.git#v0.1.0\""));
    for commit in ["91201c8", "91201c8a91201c8a91201c8a91201c8a91201c8a"] {
        let source = SdkSource::Git {
            tag: commit.to_owned(),
        };
        assert!(
            source
                .cargo("crates/sdk")
                .ends_with(&format!("rev = \"{commit}\" }}"))
        );
    }
    // Too short, too long, or not hexadecimal: a tag.
    for tag in [
        "abc123",
        "91201c8a91201c8a91201c8a91201c8a91201c8a0",
        "release",
    ] {
        let source = SdkSource::Git {
            tag: tag.to_owned(),
        };
        assert!(
            source
                .cargo("crates/sdk")
                .ends_with(&format!("tag = \"{tag}\" }}"))
        );
    }
    let checkout = SdkSource::Path("/src/whisper".to_owned());
    assert_eq!(
        checkout.cargo("crates/sdk"),
        "{ path = \"/src/whisper/crates/sdk\" }"
    );
    assert_eq!(checkout.npm(), "\"file:/src/whisper\"");
}

#[test]
fn a_path_is_escaped_for_toml_and_json() {
    let windows = SdkSource::Path("C:\\work\\\"whisper\"\u{7}".to_owned());
    assert_eq!(
        windows.cargo("crates/sdk"),
        "{ path = \"C:\\\\work\\\\\\\"whisper\\\"\\u0007/crates/sdk\" }"
    );
    assert_eq!(
        windows.npm(),
        "\"file:C:\\\\work\\\\\\\"whisper\\\"\\u0007\""
    );
}

#[test]
fn the_names_come_from_the_identity() {
    let spec = StarterSpec {
        kind: ExtensionKind::Plugin,
        language: Language::AssemblyScript,
        id: ExtensionId::parse("acme/seo-tools").unwrap(),
        sdk: SdkSource::Path("/src".to_owned()),
        media: false,
    };
    assert_eq!(spec.display_name(), "Seo-tools");
    assert_eq!(spec.package_name(), "acme-seo-tools");
}
