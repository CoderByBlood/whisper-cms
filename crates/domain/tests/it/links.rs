//! Where a link or image written in an item leads (specs/016-content-rendering research R6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::configuration::BaseAddress;
use domain::content::{ContentId, ContentKind, ContentPath, LinkError, LinkTarget};
use domain::html::AddressUse;
use domain::repository::RepositoryPath;
use proptest::prelude::*;

fn path(text: &str) -> RepositoryPath {
    RepositoryPath::new(text).unwrap()
}

fn of(written: &str, used: AddressUse) -> Result<LinkTarget, LinkError> {
    let post = ContentId::new(ContentKind::Post, ContentPath::new("2026/hello").unwrap());
    LinkTarget::of(&post, written, used)
}

fn link(written: &str) -> Result<LinkTarget, LinkError> {
    of(written, AddressUse::Link)
}

fn load(written: &str) -> Result<LinkTarget, LinkError> {
    of(written, AddressUse::Load)
}

fn content(file: &str, suffix: &str) -> LinkTarget {
    LinkTarget::ContentFile {
        path: path(file),
        suffix: suffix.into(),
    }
}

fn media(file: &str, suffix: &str) -> LinkTarget {
    LinkTarget::Media {
        path: path(file),
        suffix: suffix.into(),
    }
}

#[test]
fn a_relative_path_is_read_from_the_items_file() {
    for (written, file, suffix) in [
        ("other.md", "content/posts/2026/other.md", ""),
        ("./other.md#top", "content/posts/2026/other.md", "#top"),
        (
            "../../pages/about.md?x=1#team",
            "content/pages/about.md",
            "?x=1#team",
        ),
        ("../2025/a%20b.md", "content/posts/2025/a b.md", ""),
        ("cafe%CC%81.md", "content/posts/2026/café.md", ""),
        (" other.md ", "content/posts/2026/other.md", ""),
    ] {
        assert_eq!(link(written), Ok(content(file, suffix)), "{written}");
    }
    for used in [AddressUse::Link, AddressUse::Load] {
        assert_eq!(
            of("../../../media/2026/soup.jpg", used),
            Ok(media("media/2026/soup.jpg", ""))
        );
    }
}

#[test]
fn a_media_file_is_below_the_base_address() {
    for (base, address) in [
        ("https://example.com/", "/media/a%20b/so%C3%9Fe.jpg#x"),
        (
            "https://example.com/blog/",
            "/blog/media/a%20b/so%C3%9Fe.jpg#x",
        ),
    ] {
        let base = BaseAddress::parse(base).unwrap();
        assert_eq!(
            LinkTarget::media_address(&path("media/a b/soße.jpg"), "#x", &base),
            address
        );
    }
}

#[test]
fn addresses_are_kept_as_written() {
    assert_eq!(link("#team"), Ok(LinkTarget::Anchor("#team".into())));
    for used in [AddressUse::Link, AddressUse::Load] {
        assert_eq!(
            of("/about/?a#b", used),
            Ok(LinkTarget::Site("/about/?a#b".into()))
        );
        assert_eq!(
            of("https://example.com/Ä", used),
            Ok(LinkTarget::Elsewhere("https://example.com/Ä".into()))
        );
    }
    for written in ["http://example.com/", "mailto:a@example.com", "tel:+49123"] {
        assert_eq!(link(written), Ok(LinkTarget::Elsewhere(written.into())));
    }
}

#[test]
fn every_other_address_is_refused_with_its_reason() {
    for (written, error) in [
        ("javascript:alert(1)", LinkError::Scheme),
        ("ftp://example.com/", LinkError::Scheme),
        ("//example.com/", LinkError::Scheme),
        ("https://a:b@example.com/", LinkError::Credentials),
        ("http://a@example.com/", LinkError::Credentials),
        ("https://", LinkError::Malformed),
        ("", LinkError::Malformed),
        ("?x", LinkError::Malformed),
        ("a\\b.md", LinkError::Malformed),
        ("java\nscript:alert(1)", LinkError::Malformed),
        ("a%zz.md", LinkError::Malformed),
        ("a%2", LinkError::Malformed),
        ("a%ff.md", LinkError::Malformed),
        ("a%00.md", LinkError::Malformed),
        ("a:b.md", LinkError::Scheme),
        ("a//b.md", LinkError::Malformed),
        ("team/", LinkError::NotAContentFile),
        ("photo.jpg", LinkError::NotAContentFile),
        ("../..", LinkError::NotAContentFile),
        ("../../../site.toml", LinkError::Outside),
        ("../../../media", LinkError::Outside),
        ("../../../mediastore/x", LinkError::Outside),
        ("../../../../../etc/passwd", LinkError::Outside),
        ("../../..", LinkError::Outside),
    ] {
        assert_eq!(link(written), Err(error), "{written:?}");
    }
    for (written, error) in [
        ("http://example.com/a.png", LinkError::Insecure),
        ("mailto:a@example.com", LinkError::Scheme),
        ("data:image/png;base64,x", LinkError::Scheme),
        ("#x", LinkError::NotMedia),
        ("other.md", LinkError::NotMedia),
        ("photo.jpg", LinkError::NotAContentFile),
    ] {
        assert_eq!(load(written), Err(error), "{written:?}");
    }
}

proptest! {
    /// Any text gives a target or a reason, and an address that is kept is one its use accepts.
    #[test]
    fn any_text_is_classified(
        written in "\\PC{0,30}|[a-z]{1,8}:[ -~]{0,20}|(\\.\\./){0,5}[a-z/%.#?]{0,20}",
        loads in any::<bool>(),
    ) {
        let used = if loads { AddressUse::Load } else { AddressUse::Link };
        if let Ok(LinkTarget::Anchor(kept) | LinkTarget::Site(kept) | LinkTarget::Elsewhere(kept)) =
            of(&written, used)
        {
            prop_assert!(used.accepts(&kept), "{:?}", kept);
        }
    }
}

#[test]
fn a_scheme_may_hold_digits_and_signs() {
    for written in ["git+ssh://x/y", "a-b:c", "a.b:c", "h2:x"] {
        assert_eq!(link(written), Err(LinkError::Scheme), "{written}");
    }
    // This is no scheme, so a path, which holds no colon.
    assert_eq!(link("a_b:c"), Err(LinkError::Malformed));
}
