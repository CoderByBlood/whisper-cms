//! Contract tests of what a served site answers (specs/018-server-runtime FR-010 to FR-016, SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::Cursor;

use application::content::SiteRules;
use application::index::IndexError;
use application::serving::{
    Answer, AnswerError, Answers as _, FoundItem, MediaError, OpenFile, TextFile,
};
use application::visibility::resolve_address;
use domain::address::{Address, PageNumber, Paged, RequestPath, Resolution, Target};
use domain::configuration::BaseAddress;
use domain::content::ContentKind;
use domain::discovery::DiscoveryFile;
use domain::redirect::{Declared, Destination, StoredRedirect};
use domain::repository::EntryKind;
use domain::theme::PageKind;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use testkit::fakes::FakeSiteFiles;
use testkit::resolution::{Site, moments, requests};

use crate::served::{BLOG, Sample, Served, ask, id};

const ROOT: &str = "https://example.com/";

/// Long after everything scheduled.
const LATE: Timestamp = Timestamp::MAX;

/// The sample site whose only redirects are `declared`: from, to, and whether for good.
fn redirecting(declared: &[(&str, &str, bool)], base: &str) -> Served {
    let base = BaseAddress::parse(base).unwrap();
    let mut sample = Sample::new(base.as_str(), &[]);
    sample.redirects = declared
        .iter()
        .map(|(from, to, permanent)| {
            let from = Declared::source(from, &base).unwrap();
            let to = Destination::parse(to, &base).unwrap();
            let redirect = Declared::new(from.clone(), to, *permanent, false).unwrap();
            StoredRedirect::new(from, Some(redirect), Vec::new()).unwrap()
        })
        .collect();
    sample.served()
}

/// Where `request` leads, and whether for good.
fn location(served: &Served, request: &str) -> (String, bool) {
    if let Ok(Answer::Redirect {
        location,
        permanent,
    }) = ask(served, request, LATE)
    {
        (location, permanent)
    } else {
        (format!("{request} is no redirect"), false)
    }
}

#[test]
fn a_redirect_keeps_the_query_unless_it_has_its_own() {
    let site = redirecting(
        &[
            ("/plain", "/about/", true),
            ("/now", "/about/", false),
            ("/file", "/media/caf\u{e9}.pdf", true),
            ("/home", "/", true),
            ("/away", "https://example.org/a", true),
            ("/asks", "https://example.org/a?b=1", true),
            ("/part", "https://example.org/a#b", false),
        ],
        ROOT,
    );
    for (request, to, permanent) in [
        ("/plain", "/about/", true),
        ("/plain?", "/about/", true),
        ("/plain?x=%20&y", "/about/?x=%20&y", true),
        ("/now?x", "/about/?x", false),
        ("/file?x", "/media/caf%C3%A9.pdf?x", true),
        ("/home", "/", true),
        ("/away?x", "https://example.org/a?x", true),
        ("/asks?x", "https://example.org/a?b=1", true),
        ("/part?x", "https://example.org/a?x#b", false),
        // To the canonical address.
        ("/ABOUT?x", "/about/?x", true),
    ] {
        assert_eq!(
            location(&site, request),
            (to.to_owned(), permanent),
            "{request}"
        );
    }
}

#[test]
fn a_site_below_a_path_answers_only_there() {
    let site = redirecting(&[("/blog/old/", "/blog/about/", true)], BLOG);
    assert_eq!(location(&site, "/blog/old/").0, "/blog/about/");
    assert!(is_page(&site, "/blog/about/", "/about/"));
    for outside in ["/about/", "/", "/blogs/about/"] {
        assert_eq!(ask(&site, outside, LATE), Ok(Answer::NotFound), "{outside}");
    }
}

/// Whether `answer` is the built-in page of an item.
fn shows_item(answer: &Answer) -> bool {
    matches!(answer, Answer::BuiltIn(page) if page.status == 200 && page.html == "built-in item")
}

/// The page at `address` is what `request` finds, and visitors get it.
fn is_page(served: &Served, request: &str, address: &str) -> bool {
    let item = FoundItem {
        kind: ContentKind::Page,
        address: address.to_owned(),
    };
    served.find(request, None, LATE).unwrap().item == Some(item)
        && shows_item(&ask(served, request, LATE).unwrap())
}

#[test]
fn a_redirect_to_the_home_address_has_a_path() {
    let site = redirecting(&[("/blog/old", "/blog", true)], BLOG);
    assert_eq!(location(&site, "/blog/old?x").0, "/blog/?x");
}

#[test]
fn an_item_is_seen_from_its_moment_on_and_before_it_as_if_there_were_none() {
    let sample = Sample::new(ROOT, &[]);
    let site = sample.served();
    let mut scheduled = 0;
    for item in &sample.items {
        let (Some(address), Some(from)) = (&item.address, item.visible_from.instant()) else {
            continue;
        };
        scheduled += 1;
        let before = from.checked_sub(SignedDuration::from_nanos(1)).unwrap();
        let address = address.to_string();
        let found = FoundItem {
            kind: item.item.id().kind(),
            address: address.clone(),
        };
        for moment in [from, LATE] {
            let finding = site.find(&address, None, moment).unwrap();
            assert_eq!(finding.item.as_ref(), Some(&found), "{address}");
            assert!(shows_item(&ask(&site, &address, moment).unwrap()));
        }
        assert_eq!(site.find(&address, None, before).unwrap().item, None);
        assert_eq!(
            ask(&site, &address, before),
            ask(&site, "/no/such/", before)
        );
    }
    assert!(scheduled > 0);
}

#[test]
fn a_malformed_address_is_answered_without_the_index() {
    let about = id(ContentKind::Page, "about");
    let sample = Sample::new(ROOT, &[]);
    let site = sample.served_from(&sample.store().failing_get(about));
    for malformed in ["/a//b", "/../a", "/%zz", "/a%2Fb", "/%00", "//example.org/"] {
        assert_eq!(
            ask(&site, malformed, LATE),
            Ok(Answer::Malformed),
            "{malformed}"
        );
    }
    let long = format!("/{}", "a".repeat(3_000));
    assert_eq!(ask(&site, &long, LATE), Ok(Answer::Malformed));
    let error = ask(&site, "/about/", LATE).unwrap_err();
    assert!(
        matches!(error, AnswerError::Index(IndexError::Damaged { .. })),
        "{error:?}"
    );
}

#[test]
fn a_media_file_is_found_before_anything_else_at_its_address() {
    let mut site = redirecting(
        &[
            ("/media/moved.jpg", "/media/b.jpg", true),
            ("/media/a.jpg", "/about/", true),
            ("/media/gone/", "/about/", true),
        ],
        ROOT,
    );
    site.files = FakeSiteFiles::default()
        .with("media/a.jpg", EntryKind::File, b"a")
        .with("media/caf\u{e9}.PNG", EntryKind::File, b"png")
        .with("media/.hidden", EntryKind::File, b"no")
        .with("media/folder/b.bin", EntryKind::ExecutableFile, b"b")
        .with("media/link", EntryKind::Link, b"a.jpg");
    for (request, name, size) in [
        ("/media/a.jpg", "image/jpeg", 1),
        ("/media/a.jpg?v=2", "image/jpeg", 1),
        ("/media/caf%C3%A9.PNG", "image/png", 3),
        ("/media/cafe%CC%81.PNG", "image/png", 3),
        ("/media/folder/b.bin", "application/octet-stream", 1),
    ] {
        let Ok(Answer::Media {
            file, media_type, ..
        }) = ask(&site, request, LATE)
        else {
            panic!("{request}");
        };
        assert_eq!((media_type.name(), file.size), (name, size), "{request}");
        assert!(site.open(&file, 0).is_ok());
    }
    for nothing in [
        "/media/",
        "/media",
        "/media/.hidden",
        "/media/folder/",
        "/media/folder",
        "/media/link",
        "/media/A.JPG/",
        "/media/b.jpg",
    ] {
        let answer = ask(&site, nothing, LATE).unwrap();
        assert!(!matches!(answer, Answer::Media { .. }), "{nothing}");
    }
    // A declared redirect applies where there is no file.
    assert_eq!(location(&site, "/media/moved.jpg").0, "/media/b.jpg");
    assert_eq!(location(&site, "/media/gone/").0, "/about/");

    let broken = MediaError::Damaged {
        reason: "broken".to_owned(),
    };
    let Ok(Answer::Media { file, .. }) = ask(&site, "/media/a.jpg", LATE) else {
        panic!("no file");
    };
    site.files = site.files.failing(broken.clone());
    let failed = AnswerError::Media(broken);
    assert_eq!(ask(&site, "/media/a.jpg", LATE), Err(failed.clone()));
    assert_eq!(site.open(&file, 0).unwrap_err(), failed);
    assert_eq!(
        failed.to_string(),
        "the site's media cannot be read: broken"
    );
    // Pages do not need the files.
    assert!(is_page(&site, "/about/", "/about/"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    /// At every address, the server answers what `whisper address resolve` says.
    #[test]
    fn every_address_is_answered_as_it_resolves(
        posts in prop::collection::vec(any::<testkit::content::GeneratedPost>(), 0..6),
        base in prop::sample::select(vec![ROOT, BLOG]),
    ) {
        let sample = Sample::new(base, &posts);
        let (store, served) = (sample.store(), sample.served());
        let base = served.site.base_address();
        let site = Site {
            build: &sample.build,
            items: &sample.items,
            terms: &sample.terms,
            redirects: &sample.redirects,
        };
        for moment in moments(&sample.items, 2) {
            for request in requests(&site, base) {
                let path = request.strip_prefix("https://example.com").unwrap_or(&request);
                let path = path.strip_prefix("HTTPS://EXAMPLE.COM").unwrap_or(path);
                let commit = &sample.build.commit;
                let report =
                    resolve_address(&store, commit, SiteRules::of(&served.site), path, moment).unwrap();
                let item = served.find(path, None, moment).unwrap().item;
                let answer = ask(&served, path, moment).unwrap();
                let agrees = match (&report.resolution, &answer) {
                    (Resolution::Found { target, address }, Answer::BuiltIn(page)) if page.status == 200 => {
                        let found = match target {
                            Paged {
                                target: Target::Item(id),
                                ..
                            } => Some(FoundItem {
                                kind: id.kind(),
                                address: address.to_string(),
                            }),
                            _ => None,
                        };
                        item == found
                    }
                    (Resolution::Found { target, .. }, Answer::Page(page)) => {
                        let format = match &target.target {
                            Target::Feed(feed) => Some(PageKind::Feed(feed.format)),
                            _ => None,
                        };
                        format.is_some() && page.kind == format && page.status == 200
                    }
                    // Which pages a search has depends on what is searched for: here, nothing.
                    (Resolution::Found { target, .. }, Answer::BuiltIn(page))
                        if target.target == Target::Search =>
                    {
                        page.status == 404 && target.page != PageNumber::FIRST
                    }
                    (Resolution::File(DiscoveryFile::Robots), Answer::Text(file)) => {
                        matches!(file, TextFile::Robots(_))
                    }
                    (Resolution::File(DiscoveryFile::Sitemap(_)), Answer::Unwritten { .. }) => true,
                    (Resolution::NotFound, Answer::BuiltIn(page)) => page.status == 404,
                    (Resolution::NotFound, Answer::NotFound) => !path.starts_with(base.path()),
                    (Resolution::NotFound, Answer::Malformed) => {
                        RequestPath::parse(path, base).is_err()
                    }
                    (
                        Resolution::Redirect { to, permanent, .. },
                        Answer::Redirect { location, permanent: said },
                    ) => {
                        let whole = to.written(base);
                        permanent == said
                            && (whole == *location
                                || whole == format!("https://example.com{location}"))
                    }
                    _ => false,
                };
                prop_assert!(agrees, "{path} at {moment}: {report:?}, {answer:?}");
            }
        }
    }
}

#[test]
fn nothing_of_the_site_is_at_the_server_s_own_addresses() {
    let site = Sample::new(ROOT, &[]).served();
    for own in ["/_whisper/", "/_whisper/health", "/_whisper/health/"] {
        assert!(matches!(ask(&site, own, LATE), Ok(Answer::BuiltIn(page)) if page.status == 404));
    }
    assert!(Address::new(["_whisper", "health"]).unwrap().is_servers());
}

#[test]
fn a_file_of_the_media_and_one_of_the_sitemap_are_read_alike() {
    let media = |from| OpenFile::Media(Cursor::new(b"a photo".as_slice()), from);
    for (file, expected) in [
        (media(None), "a photo"),
        (media(Some(2)), "photo"),
        (OpenFile::Sitemap(b"<urlset/>".as_slice()), "<urlset/>"),
    ] {
        assert_eq!(std::io::read_to_string(file).unwrap(), expected);
    }
}
