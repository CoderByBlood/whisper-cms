//! The icon of a site: its setting, its check, and what pages and `/favicon.ico` say of it
//! (specs/038-sitemaps-discovery US5, FR-024 to FR-026, research R14).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::configuration::{ProblemCode, SourceFile, validate_site};
use application::content::{CheckedContent, Formats, SiteRules, check_content, site_icon};
use application::serving::Answer;
use domain::discovery::{IconSize, SiteIcon};
use domain::media::{Library, MediaReference, PictureSize, Shown, Variant};
use domain::template::Value;
use testkit::conformance::picture_reader::png;
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMarkup, FakeMetrics};

use crate::history::{SITE, document, settings};
use crate::served::{Served, ask};
use crate::support::abs;
use crate::themed::{now, rendered, site_at, site_with};

/// The text of `site.toml` with the icon `name` and `more` settings.
fn naming(name: &str, more: &str) -> String {
    SITE.replacen("[site]\n", &format!("[site]\nicon = \"{name}\"\n"), 1) + more
}

/// The site's folder with the files `media`.
fn folder(media: &[(&str, Vec<u8>)]) -> FakeContentFiles {
    let top = Path::new(abs("/site/media"));
    media
        .iter()
        .fold(FakeContentFiles::default(), |all, (path, bytes)| {
            all.with_file(&top.join(path), bytes.clone())
        })
}

fn check(files: &FakeContentFiles, text: &str) -> CheckedContent {
    let site = settings(text);
    let library = Library::new(site.library(), &BTreeMap::new());
    let formats = Formats {
        front_matter: &FakeFrontMatter::default(),
        markup: &FakeMarkup,
    };
    let rules = SiteRules::of(&site).with_library(&library);
    let top = Path::new(abs("/site"));
    check_content(files, formats, &FakeMetrics::default(), top, rules, None)
}

/// Each problem of `content` in words; every one is in `site.toml` and names the setting.
fn told(content: &CheckedContent) -> Vec<String> {
    let problems = { content.invalid.iter() }.flat_map(|invalid| &invalid.files);
    { problems.flat_map(|(_, problems)| problems.iter()) }
        .map(|one| {
            assert_eq!(one.setting.as_deref(), Some("site.icon"), "{one:?}");
            assert_eq!(one.position, None);
            let help = one.help.as_deref().unwrap();
            format!("{} {} | {help}", one.code.as_str(), one.message)
        })
        .collect()
}

const NEEDED: &str = "name a square PNG in `media/` that is at least 512 pixels wide";

#[test]
fn an_icon_that_is_missing_or_unfit_is_told_with_what_is_needed() {
    let files = folder(&[
        ("icon.png", png(512, 512)),
        ("wide.png", png(1200, 600)),
        ("small.png", png(511, 511)),
        ("photo.jpg", png(512, 512)),
        ("text.png", b"no picture".to_vec()),
        // The beginning of one, and no more.
        ("half.png", b"\x89PNG\r\n\x1a\n".to_vec()),
        ("brand/logo.svg", b"<svg/>".to_vec()),
    ]);
    let wrong = |message: &str| format!("wrong-media `site.icon` must be {message} | {NEEDED}");
    for (name, expected) in [
        ("wide.png", wrong("square, and `wide.png` has 1200 by 600 pixels")),
        (
            "small.png",
            wrong("at least 512 pixels wide, and `small.png` has 511 by 511 pixels"),
        ),
        ("photo.jpg", wrong("a PNG, and `photo.jpg` is none")),
        ("text.png", wrong("a PNG, and `text.png` is none")),
        ("half.png", wrong("a PNG, and `half.png` is none")),
        ("brand/logo.svg", wrong("a PNG, and `brand/logo.svg` is none")),
        (
            "Icon.png",
            "unknown-media `site.icon` names `Icon.png`: the file is `icon.png`, which differs in capitals | write it as the file is named"
                .to_owned(),
        ),
        (
            "icons.png",
            "unknown-media `site.icon` names `icons.png`: there is no such file in `media/` | did you mean `icon.png`?".to_owned(),
        ),
        (
            "library:photos/icon.png",
            "unknown-library `site.icon` names `library:photos/icon.png`: `site.toml` names no library `photos` | name it in `site.toml`: `[library.photos]`, \
             and below it the plugin, as in `plugin = \"acme/photocloud\"`"
                .to_owned(),
        ),
    ] {
        assert_eq!(told(&check(&files, &naming(name, ""))), [expected], "{name}");
    }
    let photos = "[library.photos]\nplugin = \"acme/photocloud\"\n";
    for sound in [
        "icon.png",
        "library:photos/icon.jpg",
        "https://example.org/icon.svg",
    ] {
        let found = check(&files, &naming(sound, photos));
        assert_eq!(told(&found), [] as [&str; 0], "{sound}");
        // The source is used, though no file of the content does.
        let uses: Vec<_> = { found.from_library.iter() }
            .map(|one| format!("{} {}", one.source, one.place()))
            .collect();
        let expected: &[&str] = if sound.starts_with("library:") {
            &["photos site.toml"]
        } else {
            &[]
        };
        assert_eq!(uses, expected, "{sound}");
    }
    // Nobody looks at `media/` for a site without one.
    assert_eq!(check(&files, SITE).media, None);
}

#[test]
fn an_icon_that_cannot_be_read_is_told() {
    let there = abs("/site/media/icon.png");
    let files = folder(&[]).with_unreadable(Path::new(there), "the disk is broken");
    let found = told(&check(&files, &naming("icon.png", "")));
    assert_eq!(found.len(), 1, "{found:?}");
    let files = folder(&[]).with_closed(Path::new(there), "the disk is broken");
    let content = check(&files, &naming("icon.png", ""));
    // Windows separates folders by `\\`, which this format writes twice.
    let said = format!("{:?}", content.invalid).replace("\\\\", "/");
    for part in ["the disk is broken", "media/icon.png", NEEDED] {
        assert!(said.contains(part), "`{part}` in {said}");
    }
}

#[test]
fn what_is_no_reference_is_told_at_its_place() {
    for (name, help) in [
        ("../icon.png", None),
        ("http://example.com/icon.png", None),
        (
            "media:photos/icon.png",
            Some("did you mean `library:photos/icon.png`?"),
        ),
    ] {
        let file = SourceFile {
            path: PathBuf::from("site.toml"),
            root: document(&naming(name, "")).unwrap(),
        };
        let invalid = validate_site(&file).unwrap_err();
        let problems: Vec<_> = { invalid.files.iter() }
            .flat_map(|(_, problems)| problems.iter())
            .collect();
        let [problem] = problems.as_slice() else {
            panic!("{problems:?}");
        };
        assert_eq!(problem.setting.as_deref(), Some("site.icon"));
        assert_eq!(problem.code, ProblemCode::InvalidValue);
        assert!(problem.position.is_some());
        if help.is_some() {
            assert_eq!(problem.help.as_deref(), help);
        }
    }
}

/// What visitors get of the icon `name` of a site at `base` with `media`.
fn icon(base: &str, name: &str, media: &[(&str, Vec<u8>)]) -> Option<SiteIcon> {
    let site = settings(&naming(name, "").replace("https://example.com/", base));
    let library = Library::new(site.library(), &BTreeMap::new());
    let rules = SiteRules::of(&site).with_library(&library);
    let top = Path::new(abs("/site"));
    site_icon(&folder(media), top, &FakeMarkup, rules)
}

#[test]
fn visitors_get_the_picture_with_its_size_if_that_is_known() {
    let one = |address: &str, width: Option<u16>| IconSize {
        address: address.to_owned(),
        width,
    };
    let root = "https://example.com/";
    let media = [("brand/my icon.png", png(600, 600))];
    let found = icon("https://example.com/blog/", "brand/my icon.png", &media).unwrap();
    let address = "/blog/media/brand/my%20icon.png";
    assert_eq!(found.sizes, [one(address, Some(600))]);
    assert_eq!(found.touch(), address);
    assert_eq!(found.media_type.unwrap().name(), "image/png");

    let away = icon(root, "https://example.org/icon", &[]).unwrap();
    assert_eq!(away.original, one("https://example.org/icon", None));
    assert_eq!(
        (away.media_type, away.touch()),
        (None, "https://example.org/icon")
    );

    // A source without its plugin shows nothing, and a site without an icon has none.
    assert_eq!(icon(root, "library:photos/icon.png", &[]), None);
    let site = settings(SITE);
    let files = folder(&[]);
    let none = site_icon(
        &files,
        Path::new(abs("/site")),
        &FakeMarkup,
        SiteRules::of(&site),
    );
    assert_eq!(none, None);
}

/// `served` with an icon of 512 pixels and variants of these `widths`.
fn with_icon(served: Served, widths: &[u16]) -> Served {
    let variants = widths.iter().map(|width| Variant {
        address: format!("https://a.example/{width}?a&b"),
        width: *width,
    });
    let shown = Shown {
        address: "/media/icon.png".to_owned(),
        pixels: PictureSize::new(512, 512),
        variants: variants.collect(),
    };
    let kind = MediaReference::parse("icon.png").unwrap().media_type();
    Served {
        discovery: served.discovery.with_icon(Some(SiteIcon::new(shown, kind))),
        ..served
    }
}

/// The lines about the icon in the head of the page at `request`, and the value that templates get.
fn lines(served: &Served, request: &str) -> (Vec<String>, Option<Value>) {
    ask(served, request, now()).unwrap();
    let discovery = rendered(served).1.part("discovery").cloned().unwrap();
    let head = match discovery.part("head") {
        Some(Value::Html(head)) => head.as_str(),
        _ => "no icon, as there is no head",
    };
    let lines = head.lines().filter(|line| line.contains("icon"));
    let lines = lines.map(str::to_owned).collect();
    (lines, discovery.part("icon").cloned())
}

#[test]
fn every_page_names_the_icon_in_each_size() {
    let own = "<link rel=\"icon\" type=\"image/png\" sizes=\"512x512\" href=\"/media/icon.png\">";
    let served = with_icon(site_at("https://example.com/", &[]), &[]);
    let touch = "<link rel=\"apple-touch-icon\" href=\"/media/icon.png\">";
    for page in ["/", "/nothing/", "/search/?q=a"] {
        let (found, value) = lines(&served, page);
        assert_eq!(found, [own, touch], "{page}");
        let value = value.unwrap();
        for (part, expected) in [
            ("address", Value::text("/media/icon.png")),
            ("type", Value::text("image/png")),
            ("width", Value::Integer(512)),
            ("touch", Value::text("/media/icon.png")),
        ] {
            assert_eq!(value.part(part), Some(&expected), "{part}");
        }
        assert_eq!(value.part("sizes").unwrap().entries().count(), 1);
    }

    let served = with_icon(site_at("https://example.com/", &[]), &[32, 180, 256]);
    let (found, _) = lines(&served, "/");
    let size = |width: u16| {
        format!(
            "<link rel=\"icon\" sizes=\"{width}x{width}\" href=\"https://a.example/{width}?a&amp;b\">"
        )
    };
    let touch = "<link rel=\"apple-touch-icon\" href=\"https://a.example/180?a&amp;b\">";
    assert_eq!(found, [&size(32), &size(180), &size(256), own, touch]);

    let without = site_at("https://example.com/", &[]);
    assert_eq!(lines(&without, "/"), (Vec::new(), None));
}

#[test]
fn a_size_that_is_not_known_is_not_said() {
    let away = Shown {
        address: "https://a.example/icon".to_owned(),
        ..Shown::default()
    };
    let served = site_at("https://example.com/", &[]);
    let served = Served {
        discovery: served.discovery.with_icon(Some(SiteIcon::new(away, None))),
        ..served
    };
    let (found, value) = lines(&served, "/");
    assert_eq!(
        found,
        [
            "<link rel=\"icon\" href=\"https://a.example/icon\">",
            "<link rel=\"apple-touch-icon\" href=\"https://a.example/icon\">"
        ]
    );
    let value = value.unwrap();
    assert_eq!((value.part("width"), value.part("type")), (None, None));
}

/// What `served` answers at `path`: where it leads, or the status.
fn at(served: &Served, path: &str) -> String {
    match ask(served, path, now()).unwrap() {
        Answer::Redirect {
            location,
            permanent,
        } => format!("{location} {permanent}"),
        Answer::BuiltIn(page) => page.status.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn favicon_ico_leads_to_the_icon_at_the_top_of_a_host_only() {
    // The check looks at none that is elsewhere.
    let named = naming("https://example.org/icon.png", "");
    let served = with_icon(site_with(&named, "", &[]), &[32]);
    assert_eq!(at(&served, "/favicon.ico?v=1"), "/media/icon.png false");
    // Of a source that cannot be used there is nothing.
    let served = site_with(
        &naming(
            "library:photos/icon.png",
            "[library.photos]\nplugin = \"acme/photocloud\"\n",
        ),
        "",
        &[],
    );
    assert_eq!(at(&served, "/favicon.ico"), "404");

    let below = named.replace("example.com/", "example.com/blog/");
    let served = with_icon(site_with(&below, "", &[]), &[]);
    assert_eq!(at(&served, "/blog/favicon.ico"), "404");
    assert_eq!(at(&served, "/favicon.ico"), "NotFound");

    // Without an icon the address is free, as for a redirect of the owner.
    let own = "[[redirects]]\nfrom = \"/favicon.ico\"\nto = \"/about/\"\n";
    assert_eq!(
        at(&site_with(SITE, own, &[]), "/favicon.ico"),
        "/about/ true"
    );
    assert_eq!(at(&site_with(SITE, "", &[]), "/favicon.ico"), "404");
}
