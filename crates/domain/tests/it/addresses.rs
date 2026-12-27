//! Addresses of items, archives, listings, and numbered pages, and the shapes requests and items
//! are recognized by (specs/014-permalinks-url-resolution data-model.md `Address`, `AddressKey`,
//! `Target`, `Addresses`; research R2, R3, R5, R7).

use std::collections::BTreeSet;

use domain::address::{
    Address, AddressContext, Addresses, ArchiveDate, FrontPage, HEALTH_ADDRESS, InForce,
    PageNumber, Permalinks, Reserved, Segment, Structure, Target,
};
use domain::configuration::{BaseAddress, InvalidValue, TimeZoneName};
use domain::content::{
    Assignments, ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus,
    ContentTitle, ContentType, ContentTypes, Dates, Details, Fields, Page, Post, Slug, Taxonomies,
    Taxonomy, TaxonomySlug, TermId, TermName, TermPath, TypeSlug, WrittenDate,
};
use domain::feed::{Feed, FeedFormat, FeedOf};
use domain::policy::IdentityName;

type TestResult = Result<(), InvalidValue>;

fn kind(slug: &str) -> Result<ContentKind, InvalidValue> {
    Ok(ContentKind::Custom(TypeSlug::new(slug)?))
}

/// Recipes (dated), events (dated, own structure), and docs (hierarchical, base `handbook`).
fn types() -> Result<ContentTypes, InvalidValue> {
    ContentTypes::new(vec![
        ContentType::new(kind("recipes")?, TermName::new("Recipes")?, false),
        ContentType::new(kind("events")?, TermName::new("Events")?, false)
            .with_address(None, Some(Structure::parse("/on/{year}/{slug}/")?))?,
        ContentType::new(kind("docs")?, TermName::new("Docs")?, true)
            .with_address(Some(Segment::new("handbook")?), None)?,
    ])
}

/// The built-ins and `audience`, based at `for`.
fn taxonomies() -> Result<Taxonomies, InvalidValue> {
    Taxonomies::new(
        vec![
            Taxonomy::new(
                TaxonomySlug::new("audience")?,
                TermName::new("Audience")?,
                false,
                BTreeSet::from([ContentKind::Post]),
            )?
            .with_base(Some(Segment::new("for")?)),
        ],
        None,
    )
}

fn details(slug: &str, date: Option<&str>, zone: &TimeZoneName) -> Result<Details, InvalidValue> {
    let date = date
        .map(|text| ContentDate::new(WrittenDate::parse(text)?, zone))
        .transpose()?;
    Ok(Details {
        fields: Fields::default(),
        title: ContentTitle::new("T")?,
        slug: Slug::new(slug)?,
        status: if date.is_some() {
            ContentStatus::Published
        } else {
            ContentStatus::Draft
        },
        author: IdentityName::new("ana")?,
        dates: Dates::new(date, None)?,
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: Assignments::default(),
    })
}

fn dated(
    of: ContentKind,
    slug: &str,
    date: Option<&str>,
    zone: &TimeZoneName,
) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Post(Post::new(
        of,
        ContentPath::new(slug)?,
        details(slug, date, zone)?,
        false,
    )?))
}

fn hierarchical(of: ContentKind, slug: &str) -> Result<ContentItem, InvalidValue> {
    Ok(ContentItem::Page(Page::new(
        of,
        ContentPath::new(slug)?,
        details(slug, None, &TimeZoneName::utc())?,
        None,
    )?))
}

fn ancestors(slugs: &[&str]) -> Result<AddressContext, InvalidValue> {
    Ok(AddressContext {
        ancestors: slugs
            .iter()
            .map(|s| Slug::new(*s))
            .collect::<Result<_, _>>()?,
        category: None,
    })
}

fn path(address: Option<Address>) -> Option<String> {
    address.map(|a| a.to_string())
}

fn structure(posts: &str) -> Result<Permalinks, InvalidValue> {
    Ok(Permalinks {
        posts: Structure::parse(posts)?,
        ..Permalinks::default()
    })
}

#[test]
fn addresses_check_their_segments_and_write_themselves() -> TestResult {
    let address = Address::new(["2026", "cafe\u{301}"])?;
    assert_eq!(address.segments(), ["2026", "caf\u{e9}"]);
    assert_eq!(address.to_string(), "/2026/caf%C3%A9/");
    assert_eq!(Address::home().to_string(), "/");
    assert_eq!(Address::new(Vec::<String>::new())?, Address::home());
    assert_eq!(Address::new([""]), Err(InvalidValue::Empty));
    assert_eq!(
        Address::new(["a\u{0}"]),
        Err(InvalidValue::ControlCharacter)
    );
    for invalid in ["a/b", ".", ".."] {
        assert!(matches!(
            Address::new([invalid]),
            Err(InvalidValue::Malformed { .. })
        ));
    }
    let root = BaseAddress::parse("https://example.com")?;
    let blog = BaseAddress::parse("https://example.com/blog/")?;
    assert_eq!(
        address.written(&root),
        "https://example.com/2026/caf%C3%A9/"
    );
    assert_eq!(
        address.written(&blog),
        "https://example.com/blog/2026/caf%C3%A9/"
    );
    assert_eq!(Address::home().written(&blog), "https://example.com/blog/");
    assert_eq!(
        Address::new(["a b~c_d.e-f+g"])?.to_string(),
        "/a%20b~c_d.e-f%2Bg/"
    );
    Ok(())
}

#[test]
fn keys_fold_case_and_composition() -> TestResult {
    let key = Address::new(["About", "Cafe\u{301}"])?.key();
    assert_eq!(key.as_str(), "about/caf\u{e9}");
    assert_eq!(key, Address::new(["about", "CAF\u{c9}"])?.key());
    assert_ne!(key, Address::new(["about"])?.key());
    assert_eq!(Address::home().key().as_str(), "");
    Ok(())
}

#[test]
fn a_post_s_address_follows_its_structure_in_the_site_s_zone() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let london = TimeZoneName::parse("Europe/London")?;
    let tokyo = TimeZoneName::parse("Asia/Tokyo")?;
    let day = structure("/{year}/{month}/{day}/{slug}/")?;
    let post = dated(
        ContentKind::Post,
        "hello-world",
        Some("2026-12-17T23:30:00+00:00"),
        &london,
    )?;
    let none = AddressContext::default();
    let in_london = Addresses::new(&day, &types, &taxonomies, &london);
    let in_tokyo = Addresses::new(&day, &types, &taxonomies, &tokyo);
    assert_eq!(
        path(in_london.item(&post, &none)),
        Some("/2026/12/17/hello-world/".to_owned())
    );
    assert_eq!(
        path(in_tokyo.item(&post, &none)),
        Some("/2026/12/18/hello-world/".to_owned())
    );
    let early = dated(ContentKind::Post, "early", Some("0999-01-05"), &london)?;
    assert_eq!(
        path(in_london.item(&early, &none)),
        Some("/0999/01/05/early/".to_owned())
    );
    Ok(())
}

#[test]
fn wordpress_s_common_settings_give_wordpress_s_addresses() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let post = dated(ContentKind::Post, "hello-world", Some("2026-03-04"), &zone)?;
    let context = AddressContext {
        ancestors: Vec::new(),
        category: Some(TermPath::new("guides/rust")?),
    };
    for (written, expected) in [
        ("/{year}/{month}/{day}/{slug}/", "/2026/03/04/hello-world/"),
        ("/{year}/{month}/{slug}/", "/2026/03/hello-world/"),
        ("/{slug}/", "/hello-world/"),
        ("/{category}/{slug}/", "/guides/rust/hello-world/"),
        ("/archives/{author}/{slug}/", "/archives/ana/hello-world/"),
    ] {
        let permalinks = structure(written)?;
        let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
        assert_eq!(addresses.permalinks().posts.to_string(), written);
        assert_eq!(
            path(addresses.item(&post, &context)),
            Some(expected.to_owned()),
            "{written}"
        );
    }
    Ok(())
}

#[test]
fn an_item_without_the_date_or_category_its_structure_needs_has_no_address() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let draft = dated(ContentKind::Post, "draft", None, &zone)?;
    let none = AddressContext::default();
    for (written, expected) in [
        ("/{year}/{slug}/", None),
        ("/{category}/{slug}/", None),
        ("/{slug}/", Some("/draft/".to_owned())),
    ] {
        let permalinks = structure(written)?;
        let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
        assert_eq!(path(addresses.item(&draft, &none)), expected, "{written}");
    }
    Ok(())
}

#[test]
fn custom_items_have_their_type_s_addresses() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let permalinks = Permalinks::default();
    let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
    let soup = dated(kind("recipes")?, "soup", Some("2026-01-02"), &zone)?;
    let fair = dated(kind("events")?, "fair", Some("2026-01-02"), &zone)?;
    let linux = hierarchical(kind("docs")?, "linux")?;
    let unknown = dated(kind("unknown")?, "x", Some("2026-01-02"), &zone)?;
    let unknown_doc = hierarchical(kind("manuals")?, "x")?;
    let none = AddressContext::default();
    assert_eq!(
        path(addresses.item(&soup, &none)),
        Some("/recipes/soup/".to_owned())
    );
    assert_eq!(
        path(addresses.item(&fair, &none)),
        Some("/on/2026/fair/".to_owned())
    );
    assert_eq!(
        path(addresses.item(&linux, &ancestors(&["install"])?)),
        Some("/handbook/install/linux/".to_owned())
    );
    assert_eq!(addresses.item(&unknown, &none), None);
    assert_eq!(addresses.item(&unknown_doc, &none), None);
    let team = hierarchical(ContentKind::Page, "team")?;
    assert_eq!(
        path(addresses.item(&team, &ancestors(&["about", "people"])?)),
        Some("/about/people/team/".to_owned())
    );
    let about = hierarchical(ContentKind::Page, "über")?;
    assert_eq!(
        path(addresses.item(&about, &none)),
        Some("/%C3%BCber/".to_owned())
    );
    Ok(())
}

#[test]
fn archives_and_listings_have_their_addresses() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let permalinks = Permalinks {
        date_base: Some(Segment::new("date")?),
        ..Permalinks::default()
    };
    let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
    let term = |taxonomy: &str, at: &str| -> Result<TermId, InvalidValue> {
        Ok(TermId::new(
            TaxonomySlug::new(taxonomy)?,
            TermPath::new(at)?,
        ))
    };
    assert_eq!(
        addresses
            .term(&term("categories", "guides/rust")?)
            .to_string(),
        "/category/guides/rust/"
    );
    assert_eq!(
        addresses.term(&term("tags", "release")?).to_string(),
        "/tag/release/"
    );
    assert_eq!(
        addresses.term(&term("audience", "beginners")?).to_string(),
        "/for/beginners/"
    );
    assert_eq!(
        path(addresses.listing(ContentKind::Post)),
        Some("/".to_owned())
    );
    assert_eq!(addresses.listing(ContentKind::Page), None);
    assert_eq!(
        path(addresses.listing(kind("recipes")?)),
        Some("/recipes/".to_owned())
    );
    assert_eq!(
        path(addresses.listing(kind("docs")?)),
        Some("/handbook/".to_owned())
    );
    assert_eq!(addresses.listing(kind("unknown")?), None);
    let feed = |slug: &str| -> Result<_, InvalidValue> {
        let feed = Feed {
            of: FeedOf::Type(TypeSlug::new(slug)?),
            format: FeedFormat::Atom,
        };
        Ok(path(addresses.feed(&feed)))
    };
    assert_eq!(feed("recipes")?, Some("/recipes/feed/atom/".to_owned()));
    assert_eq!(feed("unknown")?, None);
    let target = |target: &Target| path(addresses.target(target));
    let id = ContentId::new(ContentKind::Post, ContentPath::new("x")?);
    assert_eq!(target(&Target::Item(id)), None);
    assert_eq!(
        target(&Target::Term(term("tags", "release")?)),
        Some("/tag/release/".to_owned())
    );
    assert_eq!(
        target(&Target::Listing(ContentKind::Post)),
        Some("/".to_owned())
    );
    let day = ArchiveDate::new(2026, Some(12), Some(7))?;
    let month = ArchiveDate::new(2026, Some(12), None)?;
    let year = ArchiveDate::new(2026, None, None)?;
    for (of, date, expected) in [
        (ContentKind::Post, day, Some("/date/2026/12/07/")),
        (ContentKind::Post, month, Some("/date/2026/12/")),
        (kind("recipes")?, year, Some("/recipes/date/2026/")),
        (ContentKind::Page, year, None),
    ] {
        assert_eq!(
            target(&Target::Date { kind: of, date }),
            expected.map(str::to_owned)
        );
    }
    assert_eq!(
        target(&Target::Author {
            kind: ContentKind::Post,
            name: IdentityName::new("ana")?
        }),
        Some("/author/ana/".to_owned())
    );
    let listing = Address::new(["tag", "release"])?;
    assert_eq!(
        addresses
            .paged(listing.clone(), PageNumber::FIRST)
            .to_string(),
        "/tag/release/"
    );
    let second = PageNumber::parse("2").ok_or(InvalidValue::Empty)?;
    assert_eq!(
        addresses.paged(listing, second).to_string(),
        "/tag/release/page/2/"
    );
    assert_eq!(
        addresses.paged(Address::home(), second).to_string(),
        "/page/2/"
    );
    Ok(())
}

#[test]
fn archive_dates_are_dates_of_the_calendar() -> TestResult {
    assert!(ArchiveDate::new(2024, Some(2), Some(29)).is_ok());
    for (year, month, day) in [
        (2026, Some(2), Some(29)),
        (2026, Some(13), None),
        (2026, Some(0), None),
        (2026, None, Some(1)),
        (10_000, None, None),
        (-1, None, None),
    ] {
        assert_eq!(ArchiveDate::new(year, month, day), Err(InvalidValue::Date));
    }
    let date = ArchiveDate::new(2026, Some(12), Some(7))?;
    assert_eq!(
        (date.year(), date.month(), date.day()),
        (2026, Some(12), Some(7))
    );
    Ok(())
}

#[test]
fn an_archive_date_covers_its_period_in_the_site_s_zone() -> TestResult {
    let utc = TimeZoneName::utc();
    let tokyo = TimeZoneName::parse("Asia/Tokyo")?;
    let range = |date: ArchiveDate, zone: &TimeZoneName| {
        let (from, until) = date.range(zone);
        (from.to_string(), until.to_string())
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        range(ArchiveDate::new(2026, None, None)?, &utc),
        pair("2026-01-01T00:00:00Z", "2027-01-01T00:00:00Z")
    );
    assert_eq!(
        range(ArchiveDate::new(2026, Some(12), None)?, &utc),
        pair("2026-12-01T00:00:00Z", "2027-01-01T00:00:00Z")
    );
    assert_eq!(
        range(ArchiveDate::new(2026, Some(12), Some(31))?, &tokyo),
        pair("2026-12-30T15:00:00Z", "2026-12-31T15:00:00Z")
    );
    let (_, last) = ArchiveDate::new(9999, None, None)?.range(&utc);
    assert_eq!(last, jiff::Timestamp::MAX);
    let (_, last) = ArchiveDate::new(9999, Some(12), Some(31))?.range(&utc);
    assert_eq!(last, jiff::Timestamp::MAX);
    Ok(())
}

#[test]
fn a_front_page_takes_the_home_address_and_moves_only_the_posts() -> TestResult {
    let (types, taxonomies, zone) = (types()?, taxonomies()?, TimeZoneName::utc());
    let permalinks = Permalinks::default();
    let plain = Addresses::new(&permalinks, &types, &taxonomies, &zone);
    let page = |at: &str| -> Result<_, InvalidValue> {
        Ok(ContentId::new(ContentKind::Page, ContentPath::new(at)?))
    };
    let posts = Target::Listing(ContentKind::Post);
    let day = ArchiveDate::new(2026, Some(12), None)?;
    let stay = [
        Target::Date {
            kind: ContentKind::Post,
            date: day,
        },
        Target::Feed(Feed {
            of: FeedOf::Posts,
            format: FeedFormat::Atom,
        }),
        Target::Listing(kind("recipes")?),
        Target::Search,
    ];
    for at in [Some(Address::new(["team", "news"])?), None] {
        let front = InForce {
            page: page("welcome")?,
            posts: at.clone(),
        };
        let addresses = plain.at_front(Some(&front));
        let home = Target::Item(page("welcome")?);
        assert_eq!(addresses.target(&home), Some(Address::home()));
        assert_eq!(addresses.target(&Target::Item(page("news")?)), None);
        assert_eq!(addresses.listing(ContentKind::Post), at);
        assert_eq!(addresses.target(&posts), at);
        for target in &stay {
            assert_eq!(addresses.target(target), plain.target(target), "{target:?}");
        }
        // Whatever visitors see, no item may have the address of a date or a feed.
        for reserved in [&["2026"][..], &["feed"], &["recipes", "feed"]] {
            let address = Address::new(reserved)?;
            assert_eq!(addresses.reserved(&address), plain.reserved(&address));
            assert!(addresses.reserved(&address).is_some(), "{reserved:?}");
        }
    }
    let same = plain.at_front(None);
    assert_eq!(same.target(&posts), Some(Address::home()));
    let second = PageNumber::parse("2").map(|two| same.paged(Address::home(), two));
    assert_eq!(path(second), Some("/page/2/".to_owned()));
    Ok(())
}

#[test]
fn a_front_page_is_not_its_own_posts_page() -> TestResult {
    let at = ContentPath::new;
    assert_eq!(FrontPage::new(at("a")?, Some(at("a")?)), None);
    let front = FrontPage::new(at("a")?, Some(at("b")?));
    let id = |kind, path: &str| -> Result<_, InvalidValue> { Ok(ContentId::new(kind, at(path)?)) };
    let (a, b) = (id(ContentKind::Page, "a")?, id(ContentKind::Page, "b")?);
    let posts = front.as_ref().and_then(FrontPage::posts);
    assert_eq!(posts.as_ref(), Some(&b));
    let is = |id: &ContentId| {
        front
            .as_ref()
            .map(|front| (front.is(id), front.is_posts(id)))
    };
    assert_eq!(is(&a), Some((true, false)));
    assert_eq!(is(&b), Some((false, true)));
    // A post with the name of one is another item.
    assert_eq!(is(&id(ContentKind::Post, "a")?), Some((false, false)));
    assert_eq!(is(&id(ContentKind::Post, "b")?), Some((false, false)));
    let alone = FrontPage::new(at("a")?, None);
    assert_eq!(alone.as_ref().and_then(FrontPage::posts), None);
    assert_eq!(alone.map(|front| front.is_posts(&b)), Some(false));
    Ok(())
}

#[test]
fn reserved_shapes_are_found_whether_or_not_the_archive_exists() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let permalinks = Permalinks::default();
    let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
    let reserved = |segments: &[&str]| -> Result<Option<Reserved>, InvalidValue> {
        Ok(addresses.reserved(&Address::new(segments)?))
    };
    let setting = |name: &str| {
        Some(Reserved::TaxonomyBase {
            setting: name.to_owned(),
        })
    };
    for (segments, expected) in [
        (&["page", "2"][..], Some(Reserved::NumberedPage)),
        (&["about", "page", "1"][..], Some(Reserved::NumberedPage)),
        (&["Page", "7"][..], Some(Reserved::NumberedPage)),
        (&["author"][..], Some(Reserved::AuthorBase)),
        (&["author", "ana", "x"][..], Some(Reserved::AuthorBase)),
        (&["category"][..], setting("permalinks.category_base")),
        (&["tag", "x"][..], setting("permalinks.tag_base")),
        (&["for"][..], setting("taxonomies.audience.base")),
        (&["2026"][..], Some(Reserved::DateArchive)),
        (&["2026", "12"][..], Some(Reserved::DateArchive)),
        (&["2026", "12", "07"][..], Some(Reserved::DateArchive)),
        (&["recipes", "2026"][..], Some(Reserved::DateArchive)),
        (&["on", "2026"][..], None),
        (&["events", "2026"][..], Some(Reserved::DateArchive)),
        (&["handbook", "2026"][..], None),
        (&["2026", "13"][..], None),
        (&["2026", "12", "07", "hello"][..], None),
        (&["page", "01"][..], None),
        (&["media"][..], None),
        (&["media", "soup"][..], Some(Reserved::Media)),
        (&["Media", "2026", "soup"][..], Some(Reserved::Media)),
        (&["media", "page", "2"][..], Some(Reserved::NumberedPage)),
        (&["about", "media"][..], None),
        (&["search"][..], Some(Reserved::SearchBase)),
        (&["Search"][..], Some(Reserved::SearchBase)),
        (&["search", "page", "2"][..], Some(Reserved::NumberedPage)),
        (&["search", "tips"][..], Some(Reserved::SearchBase)),
        (&["about", "search"][..], None),
        (&["feed"][..], Some(Reserved::Feed)),
        (&["Feed", "atom"][..], Some(Reserved::Feed)),
        (&["feed", "RDF"][..], Some(Reserved::Feed)),
        (&["recipes", "feed"][..], Some(Reserved::Feed)),
        (&["recipes", "feed", "rss2"][..], Some(Reserved::Feed)),
        (&["tag", "x", "feed"][..], setting("permalinks.tag_base")),
        (&["feed", "x"][..], None),
        (&["about", "feed"][..], None),
        (&["page"][..], None),
        (&["about"][..], None),
        (&[][..], None),
    ] {
        assert_eq!(reserved(segments)?, expected, "{segments:?}");
    }
    let based = Permalinks {
        date_base: Some(Segment::new("date")?),
        ..Permalinks::default()
    };
    let addresses = Addresses::new(&based, &types, &taxonomies, &zone);
    assert_eq!(addresses.reserved(&Address::new(["2026"])?), None);
    assert_eq!(
        addresses.reserved(&Address::new(["date", "2026"])?),
        Some(Reserved::DateArchive)
    );
    assert_eq!(addresses.reserved(&Address::new(["date"])?), None);
    Ok(())
}

#[test]
fn a_valid_item_s_address_is_reserved_only_when_its_slug_makes_it_so() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let year_slug = structure("/{year}/{slug}/")?;
    let addresses = Addresses::new(&year_slug, &types, &taxonomies, &zone);
    let none = AddressContext::default();
    let reserved = |slug: &str| -> Result<Option<Reserved>, InvalidValue> {
        let post = dated(ContentKind::Post, slug, Some("2026-01-02"), &zone)?;
        Ok(addresses
            .item(&post, &none)
            .and_then(|a| addresses.reserved(&a)))
    };
    assert_eq!(reserved("hello")?, None);
    assert_eq!(reserved("12")?, Some(Reserved::DateArchive));
    let default = Permalinks::default();
    let addresses = Addresses::new(&default, &types, &taxonomies, &zone);
    let post = dated(ContentKind::Post, "12", Some("2026-01-02"), &zone)?;
    assert_eq!(
        addresses
            .item(&post, &none)
            .and_then(|a| addresses.reserved(&a)),
        None
    );
    Ok(())
}

#[test]
fn requests_are_recognized_by_the_shape_of_date_and_author_archives() -> TestResult {
    let types = types()?;
    let taxonomies = taxonomies()?;
    let zone = TimeZoneName::utc();
    let permalinks = Permalinks::default();
    let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
    let shape = |segments: &[&str]| {
        let owned: Vec<String> = segments.iter().map(|s| (*s).to_owned()).collect();
        addresses.shape(&owned)
    };
    let date = |of: ContentKind, y: i16, m: Option<i8>, d: Option<i8>| {
        ArchiveDate::new(y, m, d)
            .ok()
            .map(|date| Target::Date { kind: of, date })
    };
    assert_eq!(shape(&["2026"]), date(ContentKind::Post, 2026, None, None));
    assert_eq!(
        shape(&["2026", "12"]),
        date(ContentKind::Post, 2026, Some(12), None)
    );
    assert_eq!(
        shape(&["2026", "12", "07"]),
        date(ContentKind::Post, 2026, Some(12), Some(7))
    );
    assert_eq!(
        shape(&["Recipes", "2026"]),
        date(kind("recipes")?, 2026, None, None)
    );
    assert_eq!(
        shape(&["author", "ana"]),
        Some(Target::Author {
            kind: ContentKind::Post,
            name: IdentityName::new("ana")?
        })
    );
    assert_eq!(
        shape(&["Author", "Ana"]),
        Some(Target::Author {
            kind: ContentKind::Post,
            name: IdentityName::new("ana")?
        })
    );
    for nothing in [
        &["author", "not a name"][..],
        &["author"][..],
        &["2026", "13"][..],
        &["2026", "02", "30"][..],
        &["2026", "1"][..],
        &["26"][..],
        &["2026", "12", "07", "x"][..],
        &["x", "12", "07"][..],
        &["2026", "1x", "07"][..],
        &["2026", "12", "7x"][..],
        &["handbook", "2026"][..],
        &["x", "2026"][..],
        &[][..],
    ] {
        assert_eq!(shape(nothing), None, "{nothing:?}");
    }
    Ok(())
}

/// Where the search page is, also after a site moved it, and nowhere once it is off
/// (specs/030-site-search FR-017).
#[test]
fn the_search_page_has_an_address_unless_the_site_turned_it_off() -> TestResult {
    let (types, taxonomies, zone) = (types()?, taxonomies()?, TimeZoneName::utc());
    let second = PageNumber::parse("2").ok_or(InvalidValue::Empty)?;
    for (base, is_there, is_not) in [
        (Some("search"), "Search", "find"),
        (Some("find"), "find", "search"),
        (None, "", "search"),
    ] {
        let permalinks = Permalinks {
            search: base.map(Segment::new).transpose()?,
            ..Permalinks::default()
        };
        let addresses = Addresses::new(&permalinks, &types, &taxonomies, &zone);
        let address = addresses.target(&Target::Search);
        let expected = base.map(|base| format!("/{base}/page/2/"));
        let paged = address.map(|address| addresses.paged(address, second).to_string());
        assert_eq!(paged, expected);
        let shape = |segment: &str| addresses.shape(&[segment.to_owned()]);
        assert_eq!(shape(is_there), base.map(|_| Target::Search));
        assert_eq!(shape(is_not), None);
        assert_eq!(
            addresses.shape(&["search".to_owned(), "x".to_owned()]),
            None
        );
        assert_eq!(addresses.reserved(&Address::new([is_not])?), None);
    }
    Ok(())
}

/// What an item's, archive's, or listing's address can start with never starts with `_`, so none of
/// them can be where the server's own addresses are (specs/018-server-runtime research R8).
#[test]
fn nothing_of_a_site_can_have_the_servers_addresses() -> TestResult {
    let servers = |segments: &[&str]| Address::new(segments).map(|address| address.is_servers());
    let health = HEALTH_ADDRESS.split('/').skip(1).collect::<Vec<_>>();
    assert!(servers(&health)?);
    assert!(servers(&["_whisper"])? && servers(&["_Whisper", "x"])?);
    assert!(!servers(&[])? && !servers(&["_whispers"])? && !servers(&["about", "_whisper"])?);
    let name = health[0];
    assert!(Slug::new(name).is_err());
    assert!(IdentityName::new(name).is_err());
    assert!(Segment::new(name).is_err());
    assert!(TermPath::new(name).is_err());
    assert!(Structure::parse("/_whisper/{slug}/").is_err());
    Ok(())
}
