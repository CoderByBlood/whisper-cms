//! The assets of the theme that shows a site (specs/025-theme-runtime US4, FR-024, FR-025).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::serving::{Answer, AnswerError, Answers as _, MediaError};
use domain::extension::Digest;
use domain::repository::EntryKind;
use domain::template::TemplateName;
use testkit::fakes::{FakeSandbox, FakeSiteFiles, FakeTemplates};

use crate::served::themes;
use crate::served::{Served, ask};
use crate::themed::{now, site, theme_module, themed, with_context};

/// The asset of the theme that `themed` shows a site through.
const BYTES: &[u8] = b"body { margin: 0 }\n";

/// The version of [`BYTES`].
fn version() -> String {
    Digest::of(BYTES).to_string().chars().take(16).collect()
}

/// A site whose theme has the asset `css/site.css`, and whose commit has files beside it.
fn styled() -> Served {
    let sandbox = FakeSandbox::default().running(&theme_module(), [with_context("{}")]);
    let mut served = site(&[]);
    let post = TemplateName::new("post").unwrap();
    themes(&mut served).engine =
        FakeTemplates::default().rendering(&post, "{{ asset(\"css/site.css\") }}");
    let mut served = themed(served, &["GET fallback"], sandbox);
    served.files = FakeSiteFiles::default()
        .with(
            "extensions/acme/plain/assets/css/site.css",
            EntryKind::File,
            BYTES,
        )
        .with(
            "extensions/acme/plain/assets/new.css",
            EntryKind::File,
            b"unsigned",
        )
        .with(
            "extensions/acme/plain/module.wasm",
            EntryKind::File,
            b"code",
        )
        .with(
            "extensions/acme/other/assets/other.css",
            EntryKind::File,
            b"other",
        )
        .with("assets/top.css", EntryKind::File, b"top");
    served
}

#[test]
fn an_asset_is_a_file_that_lasts_at_the_address_of_its_version() {
    let served = styled();
    let version = version();
    for (query, expected) in [
        (String::new(), false),
        ("?v=".to_owned(), false),
        ("?v=0123456789abcdef".to_owned(), false),
        (format!("?v={version}&a=1"), false),
        (format!("?v={version}"), true),
    ] {
        let answer = ask(&served, &format!("/assets/css/site.css{query}"), now());
        let Ok(Answer::Media {
            file,
            media_type,
            lasting,
        }) = answer
        else {
            panic!("{query}: {answer:?}");
        };
        assert_eq!(media_type.name(), "text/css; charset=utf-8");
        assert_eq!((file.size, lasting), (19, expected), "{query}");
        assert!(served.open(&file, 0).is_ok());
    }
    assert_eq!(served.themes.sandbox.calls(), []);
}

#[test]
fn a_page_gets_the_address_of_its_asset() {
    let served = styled();
    let Ok(Answer::Page(page)) = ask(&served, "/none/", now()) else {
        panic!("no page");
    };
    let address = format!("/assets/css/site.css?v={}", version());
    assert_eq!(page.html, address);
    assert!(matches!(
        ask(&served, &address, now()),
        Ok(Answer::Media { lasting: true, .. })
    ));
}

/// US4 scenario 4, and nothing but the signed assets of the one theme.
#[test]
fn an_address_with_no_asset_is_answered_by_the_theme() {
    let served = styled();
    for request in [
        "/assets/none.css",
        "/assets/new.css",
        "/assets/other.css",
        "/assets/top.css",
        "/assets/module.wasm",
        "/assets/",
        "/assets/css/site.css/",
    ] {
        let answer = ask(&served, request, now()).unwrap();
        assert!(matches!(answer, Answer::Page(_)), "{request}: {answer:?}");
    }
    // A site without a theme has none.
    let mut bare = styled();
    themes(&mut bare).active = None;
    let answer = ask(&bare, "/assets/css/site.css", now()).unwrap();
    assert!(matches!(answer, Answer::BuiltIn(_)), "{answer:?}");
}

#[test]
fn an_asset_that_cannot_be_read_is_an_error() {
    let mut served = styled();
    let broken = MediaError::Damaged {
        reason: "broken".to_owned(),
    };
    served.files = served.files.failing(broken.clone());
    let answer = ask(&served, "/assets/css/site.css", now());
    assert_eq!(answer, Err(AnswerError::Media(broken)));
}
