//! Declared and stored redirects (specs/015-redirects data-model.md `Destination`, `Declared`,
//! `Redirects`, `Holder`, `StoredRedirect`; research R1 and R4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::address::{Address, ArchiveDate, MAX_REQUEST, Target};
use domain::configuration::{BaseAddress, Fingerprint, InvalidValue};
use domain::content::{ContentId, ContentKind, ContentPath, TaxonomySlug, TermId, TermPath};
use domain::policy::IdentityName;
use domain::redirect::{
    Declared, Destination, Holder, MAX_SOURCE_SEGMENTS, RedirectReason, Redirects, StoredRedirect,
};
use domain::repository::CommitId;

const ROOT: &str = "https://example.com/";
const BLOG: &str = "https://example.com/blog/";

fn base(text: &str) -> BaseAddress {
    BaseAddress::parse(text).unwrap()
}

fn address(segments: &[&str]) -> Address {
    Address::new(segments).unwrap()
}

fn declared(from: &str, to: &str, permanent: bool, below: bool) -> Result<Declared, InvalidValue> {
    let base = base(ROOT);
    Declared::new(
        Declared::source(from, &base)?,
        Destination::parse(to, &base)?,
        permanent,
        below,
    )
}

/// Whether `result` was refused as a bad redirect, for a reason that holds `part`.
fn bad<T: std::fmt::Debug>(result: &Result<T, InvalidValue>, part: &str) -> bool {
    matches!(result, Err(InvalidValue::BadRedirect { reason }) if reason.contains(part))
}

#[test]
fn a_destination_on_the_site_is_a_path_or_a_full_address() {
    let root = base(ROOT);
    let shop = Destination::site(address(&["shop"]));
    for text in [
        "/shop/",
        "https://example.com/shop/",
        "HTTPS://Example.com/shop/",
    ] {
        assert_eq!(Destination::parse(text, &root), Ok(shop.clone()), "{text}");
    }
    assert_eq!(shop.written(&root), "https://example.com/shop/");
    let file = Destination::parse("/media/café.pdf", &root).unwrap();
    assert_eq!(
        file.written(&root),
        "https://example.com/media/caf%C3%A9.pdf"
    );
    assert_eq!(
        Destination::parse("/", &root).unwrap().written(&root),
        "https://example.com/"
    );
    let blog = base(BLOG);
    let below = Destination::parse("/blog/shop/", &blog).unwrap();
    assert_eq!(below, shop);
    assert_eq!(below.written(&blog), "https://example.com/blog/shop/");
    let local = base("http://localhost:8080/");
    assert_eq!(
        Destination::parse("http://localhost:8080/shop/", &local),
        Ok(shop)
    );
}

#[test]
fn a_destination_elsewhere_is_https() {
    let blog = base(BLOG);
    for (text, written) in [
        ("https://shop.example.net", "https://shop.example.net/"),
        (
            "https://Shop.example.net/a?b=1#c",
            "https://shop.example.net/a?b=1#c",
        ),
        ("https://example.com/other/", "https://example.com/other/"),
    ] {
        let parsed = Destination::parse(text, &blog).unwrap();
        assert_eq!(parsed, Destination::Elsewhere(written.to_owned()), "{text}");
        assert_eq!(parsed.written(&blog), written);
        assert_eq!(Destination::elsewhere(text), Ok(parsed));
    }
    for text in ["/shop/", "http://example.net/", "https://ana@example.net/"] {
        assert!(Destination::elsewhere(text).is_err(), "{text}");
    }
}

#[test]
fn a_destination_elsewhere_has_a_longest_address() {
    let start = "https://example.org/";
    let long = |length: usize| start.to_owned() + &"a".repeat(length - start.len());
    let root = base(ROOT);
    assert!(Destination::parse(&long(MAX_REQUEST), &root).is_ok());
    assert!(Destination::parse(&long(MAX_REQUEST + 1), &root).is_err());
}

#[test]
fn a_bad_destination_is_refused() {
    let root = base(ROOT);
    let parse = |text: &str| Destination::parse(text, &root);
    for text in ["shop/", "", "https://", "//other.example/"] {
        assert!(bad(&parse(text), ""), "{text}");
    }
    assert!(bad(&parse("/shop/?a=1"), "query"));
    assert!(bad(&parse("/shop/#top"), "query"));
    assert!(bad(&parse("https://example.com/shop/?a=1"), "query"));
    assert!(bad(&parse("https://example.com/a//b/"), "empty segment"));
    assert!(bad(&parse("/a/../b/"), "`..`"));
    assert!(bad(&parse("https://other.example/\na"), "control"));
    let long = format!("https://other.example/{}", "a".repeat(2048));
    assert!(bad(&parse(&long), "2,048"));
    assert!(bad(
        &Destination::parse("/shop/", &base(BLOG)),
        "base address"
    ));
    assert_eq!(
        parse("http://other.example/"),
        Err(InvalidValue::InsecureRedirect)
    );
    assert_eq!(
        parse("ftp://other.example/"),
        Err(InvalidValue::Scheme {
            allowed: &["https"]
        })
    );
    for text in [
        "https://ana@other.example/",
        "https://:secret@other.example/",
        "https://ana@example.com/shop/",
    ] {
        assert_eq!(parse(text), Err(InvalidValue::Credentials), "{text}");
    }
}

#[test]
fn a_source_is_an_address_of_the_site_other_than_the_home_address() {
    let root = base(ROOT);
    let source = |text: &str| Declared::source(text, &root);
    assert_eq!(source("/Old-Shop"), Ok(address(&["Old-Shop"])));
    assert_eq!(source("https://example.com/old/"), Ok(address(&["old"])));
    assert!(bad(&source("/"), "home address"));
    assert!(bad(&source("https://other.example/"), "base address"));
    assert!(bad(&source("/old/?p=1"), "query"));
    let deep = |count: usize| "/a".repeat(count);
    assert!(source(&deep(MAX_SOURCE_SEGMENTS)).is_ok());
    assert!(bad(&source(&deep(MAX_SOURCE_SEGMENTS + 1)), "32 segments"));
}

#[test]
fn a_redirect_may_not_lead_to_what_it_covers() {
    assert!(bad(&declared("/a/", "/A", true, false), "lead to"));
    assert!(bad(&declared("/a/", "/a/", true, true), "lead to"));
    assert!(bad(&declared("/a/", "/a/b/", true, true), "lead below"));
    assert!(declared("/a/", "/a/b/", true, false).is_ok());
    assert!(declared("/a/", "/ab/", true, true).is_ok());
    assert!(declared("/a/b/", "/a/", true, true).is_ok());
    for to in [
        "https://other.example/a",
        "https://other.example/?a=/",
        "https://other.example/#/",
    ] {
        assert!(bad(&declared("/a/", to, true, true), "appended"), "{to}");
        assert!(declared("/a/", to, true, false).is_ok(), "{to}");
    }
}

#[test]
fn a_redirect_keeps_what_is_below_its_address() {
    let root = base(ROOT);
    let leads = |redirect: &Declared, segments: &[&str], slash| {
        redirect
            .destination(&address(segments), slash)
            .written(&root)
    };
    let docs = declared("/docs/v1/", "/docs/", false, true).unwrap();
    assert_eq!(docs.from(), &address(&["docs", "v1"]));
    assert_eq!(docs.to(), &Destination::site(address(&["docs"])));
    assert!(docs.below() && !docs.permanent());
    assert_eq!(
        leads(&docs, &["docs", "v1"], false),
        "https://example.com/docs/"
    );
    assert_eq!(
        leads(&docs, &["Docs", "V1", "install", "linux"], true),
        "https://example.com/docs/install/linux/"
    );
    assert_eq!(
        leads(&docs, &["docs", "v1", "a.pdf"], false),
        "https://example.com/docs/a.pdf"
    );
    let moved = declared("/docs/", "https://docs.example.net/en/", true, true).unwrap();
    assert_eq!(
        leads(&moved, &["docs", "é @evil.example"], true),
        "https://docs.example.net/en/%C3%A9%20%40evil.example/"
    );
    assert_eq!(
        leads(&moved, &["docs", "a", "b.pdf"], false),
        "https://docs.example.net/en/a/b.pdf"
    );
}

#[test]
fn the_nearest_redirect_covers_an_address() {
    let redirects = Redirects::new(
        true,
        vec![
            declared("/a/", "/z/", true, true).unwrap(),
            declared("/a/b/", "/y/", true, false).unwrap(),
            declared("/a/b/c/", "/x/", true, true).unwrap(),
            declared("/d/", "/w/", true, false).unwrap(),
        ],
    )
    .unwrap();
    let covering = |segments: &[&str]| {
        redirects
            .covering(&address(segments).key())
            .map(|redirect| redirect.from().to_string())
    };
    assert_eq!(covering(&["a"]).as_deref(), Some("/a/"));
    assert_eq!(covering(&["A", "other"]).as_deref(), Some("/a/"));
    assert_eq!(covering(&["a", "B"]).as_deref(), Some("/a/b/"));
    assert_eq!(covering(&["a", "b", "other"]).as_deref(), Some("/a/"));
    assert_eq!(covering(&["a", "b", "c", "d"]).as_deref(), Some("/a/b/c/"));
    assert_eq!(covering(&["d"]).as_deref(), Some("/d/"));
    for none in [&["d", "e"][..], &["ab"], &[]] {
        assert_eq!(covering(none), None, "{none:?}");
    }
    let deep: Vec<&str> = std::iter::once("a")
        .chain(std::iter::repeat_n("x", MAX_SOURCE_SEGMENTS + 8))
        .collect();
    assert_eq!(covering(&deep).as_deref(), Some("/a/"));
    assert_eq!(redirects.declared().len(), 4);
    assert!(redirects.automatic());
    let below = |segments: &[&str]| redirects.covers_below(&address(segments).key());
    for covered in [&["a"][..], &["a", "b"], &["a", "b", "x"], &["A", "x", "y"]] {
        assert!(below(covered), "{covered:?}");
    }
    for not in [&["d"][..], &["d", "e"], &["x"], &[]] {
        assert!(!below(not), "{not:?}");
    }
    assert!(!Redirects::new(false, Vec::new()).unwrap().automatic());
}

#[test]
fn the_digest_changes_with_every_setting() {
    let digest = |automatic, from: &str, to: &str, permanent, below, at: &str| {
        Redirects::new(
            automatic,
            vec![declared(from, to, permanent, below).unwrap()],
        )
        .unwrap()
        .digest(&base(at))
    };
    let first = digest(true, "/a/", "/b/", true, false, ROOT);
    assert_eq!(first, digest(true, "/a", "/b/", true, false, ROOT));
    assert_eq!(Fingerprint::from_bytes(*first.as_bytes()), first);
    for other in [
        digest(false, "/a/", "/b/", true, false, ROOT),
        digest(true, "/c/", "/b/", true, false, ROOT),
        digest(true, "/a/", "/c/", true, false, ROOT),
        digest(true, "/a/", "/b", true, false, ROOT),
        digest(true, "/a/", "/b/", false, false, ROOT),
        digest(true, "/a/", "/b/", true, true, ROOT),
        digest(true, "/a/", "/b/", true, false, BLOG),
        Redirects::default().digest(&base(ROOT)),
    ] {
        assert_ne!(first, other);
    }
}

fn commit(digit: char) -> CommitId {
    CommitId::parse(&digit.to_string().repeat(40)).unwrap()
}

fn holder(target: Target, digit: char) -> Holder {
    Holder {
        target,
        since: commit(digit),
    }
}

fn item(path: &str) -> Target {
    Target::Item(ContentId::new(
        ContentKind::Post,
        ContentPath::new(path).unwrap(),
    ))
}

#[test]
fn a_stored_redirect_has_a_declared_one_or_holders() {
    let a = address(&["a"]);
    let leads = declared("/A/", "/b/", true, false).unwrap();
    let term = Target::Term(TermId::new(
        TaxonomySlug::tags(),
        TermPath::new("rust").unwrap(),
    ));
    let new = |declared: Option<&Declared>, holders: Vec<Holder>| {
        StoredRedirect::new(a.clone(), declared.cloned(), holders)
    };
    let both = new(
        Some(&leads),
        vec![
            holder(term.clone(), '2'),
            holder(Target::Listing(ContentKind::Page), '1'),
        ],
    )
    .unwrap();
    assert_eq!(both.address(), &a);
    assert_eq!(both.declared(), Some(&leads));
    assert_eq!(both.holders().len(), 2);
    let items = new(None, vec![holder(item("x"), '2'), holder(item("y"), '2')]).unwrap();
    assert_eq!(items.declared(), None);

    assert_eq!(new(None, vec![]), Err(InvalidValue::Empty));
    assert_eq!(
        new(None, vec![holder(item("x"), '2'), holder(item("x"), '1')]),
        Err(InvalidValue::Duplicate)
    );
    let other = declared("/b/", "/c/", true, false).unwrap();
    assert!(bad(&new(Some(&other), vec![]), "own address"));
    assert!(bad(
        &new(Some(&leads), vec![holder(item("x"), '1')]),
        "never"
    ));
    for archive in [
        Target::Date {
            kind: ContentKind::Post,
            date: ArchiveDate::new(2026, None, None).unwrap(),
        },
        Target::Author {
            kind: ContentKind::Post,
            name: IdentityName::new("ana").unwrap(),
        },
    ] {
        assert!(bad(&new(None, vec![holder(archive, '1')]), "never"));
    }
}

#[test]
fn reasons_have_names() {
    assert_eq!(
        [
            RedirectReason::Canonical,
            RedirectReason::Declared,
            RedirectReason::Automatic
        ]
        .map(RedirectReason::as_str),
        ["canonical", "declared", "automatic"]
    );
}

#[test]
fn every_address_but_itself_is_below_the_home_address() {
    let key = |segments: &[&str]| domain::address::Address::new(segments).unwrap().key();
    assert!(key(&["about"]).is_below(&key(&[])));
    assert!(!key(&[]).is_below(&key(&[])));
    assert!(!key(&[]).is_below(&key(&["about"])));
}
