//! Contract tests of content dates and items (specs/009-posts-and-pages data-model.md
//! `WrittenDate`, `ContentDate`, `Dates`, `Details`, `Post`, `Page`, `ContentItem`).

use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{
    Assignments, ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus,
    ContentTitle, Dates, Details, Page, Post, Slug, TypeSlug, WrittenDate,
};
use domain::policy::{IdentityId, IdentityName, ItemKind};

type TestResult = Result<(), InvalidValue>;

fn zone(name: &str) -> TimeZoneName {
    TimeZoneName::parse(name).unwrap_or_else(|_| TimeZoneName::utc())
}

/// The instant `text` means in `zone`, as RFC 3339 in UTC.
fn instant(text: &str, zone_name: &str) -> Result<String, InvalidValue> {
    WrittenDate::parse(text)
        .and_then(|written| ContentDate::new(written, &zone(zone_name)))
        .map(|date| date.instant().to_string())
}

#[test]
fn every_toml_form_is_read_and_written_back() -> TestResult {
    let cases = [
        ("2026-12-17", "2026-12-17"),
        ("2026-12-17T09:30:00", "2026-12-17T09:30:00"),
        ("2026-12-17t09:30:00", "2026-12-17T09:30:00"),
        ("2026-12-17 09:30:00", "2026-12-17T09:30:00"),
        ("2026-12-17T09:30", "2026-12-17T09:30:00"),
        ("2026-12-17T09:30:00.5", "2026-12-17T09:30:00.5"),
        (
            "2026-12-17T09:30:00.1234567891",
            "2026-12-17T09:30:00.123456789",
        ),
        ("2026-12-17T09:30:00Z", "2026-12-17T09:30:00Z"),
        ("2026-12-17T09:30:00z", "2026-12-17T09:30:00Z"),
        ("2026-12-17T09:30:00-00:00", "2026-12-17T09:30:00Z"),
        ("2026-12-17T09:30:00+05:45", "2026-12-17T09:30:00+05:45"),
        ("2026-12-17T09:30:00-03:30", "2026-12-17T09:30:00-03:30"),
        ("0001-01-01", "0001-01-01"),
    ];
    for (text, written) in cases {
        let date = WrittenDate::parse(text)?;
        assert_eq!(date.to_string(), written, "{text}");
        assert_eq!(WrittenDate::parse(written)?, date, "{text}");
    }
    Ok(())
}

#[test]
fn other_forms_are_refused() {
    for bad in [
        "",
        "2026-12-1",
        "2026-13-01",
        "2026-02-30",
        "26-12-17",
        "2026/12/17",
        "2026-12-17T",
        "2026-12-17T9:30",
        "2026-12-17T09:30:60",
        "2026-12-17T24:00",
        "2026-12-17T09:30:00.",
        "2026-12-17T09:30:00+5:00",
        "2026-12-17T09:30:00+24:00",
        "2026-12-17T09:30:00+05:60",
        "2026-12-17T09:30:00UTC",
        "09:30:00",
        "2026-12-17X09:30",
        "２０２６-12-17",
        "2026-12-17T09:30:00+05:00x",
        "2026-12-17T09:30:0",
        "2026-12-17T09:3a",
        "2026-12-17T09:30:00.1a",
        "2026-12-17T09:30:00+0500",
        "abcd-12-17",
        "2026-ab-17",
        "2026-12-ab",
        "2026-12-17T09",
        "2026-12-17Tab:30",
        "2026-12-17T09:30.5",
        "2026-12-17T09:30:aa",
        "2026-12-17T09:30:00+ab:30",
        "2026-12-17T09:30:00+05:ab",
    ] {
        assert_eq!(WrittenDate::parse(bad), Err(InvalidValue::Date), "{bad:?}");
    }
}

#[test]
fn instants_depend_only_on_the_zone() -> TestResult {
    assert_eq!(
        instant("2026-12-17T09:30:00", "UTC")?,
        "2026-12-17T09:30:00Z"
    );
    assert_eq!(
        instant("2026-12-17T09:30:00", "Europe/London")?,
        "2026-12-17T09:30:00Z"
    );
    assert_eq!(
        instant("2026-07-17T09:30:00", "Europe/London")?,
        "2026-07-17T08:30:00Z"
    );
    assert_eq!(
        instant("2026-12-17T09:30:00", "Asia/Kathmandu")?,
        "2026-12-17T03:45:00Z"
    );
    assert_eq!(
        instant("2026-12-17T09:30:00+01:00", "Asia/Tokyo")?,
        "2026-12-17T08:30:00Z"
    );
    assert_eq!(
        instant("2026-12-17", "America/New_York")?,
        "2026-12-17T05:00:00Z"
    );
    Ok(())
}

#[test]
fn a_day_starts_at_its_first_instant_even_after_a_gap() -> TestResult {
    // Santiago skipped from midnight to 01:00 on 2026-09-06.
    assert_eq!(
        instant("2026-09-06", "America/Santiago")?,
        "2026-09-06T04:00:00Z"
    );
    Ok(())
}

#[test]
fn missing_and_repeated_local_times_need_an_offset() -> TestResult {
    assert_eq!(
        instant("2026-03-29T01:30:00", "Europe/London"),
        Err(InvalidValue::NoSuchLocalTime)
    );
    assert_eq!(
        instant("2026-10-25T01:30:00", "Europe/London"),
        Err(InvalidValue::AmbiguousLocalTime)
    );
    assert_eq!(
        instant("2026-10-25T01:30:00+01:00", "Europe/London")?,
        "2026-10-25T00:30:00Z"
    );
    Ok(())
}

#[test]
fn instants_out_of_range_are_refused() {
    assert_eq!(
        instant("9999-12-31T23:00:00-23:00", "UTC"),
        Err(InvalidValue::Date)
    );
    assert_eq!(instant("9999-12-30T00:00:00", "UTC").map(|_| ()), Ok(()));
    assert_eq!(instant("-001-01-01", "UTC"), Err(InvalidValue::Date));
}

#[test]
fn a_date_is_written_in_utc_and_only_utc_reads_as_stored() -> TestResult {
    for (text, utc) in [
        ("2026-07-17", "2026-07-16T22:00:00Z"),
        ("2026-07-17T09:30", "2026-07-17T07:30:00Z"),
        ("2026-12-17T09:30:00.5+05:45", "2026-12-17T03:45:00.5Z"),
        ("2026-12-17T09:30:00Z", "2026-12-17T09:30:00Z"),
    ] {
        let written = WrittenDate::parse(text)?;
        let date = ContentDate::new(written, &zone("Europe/Paris"))?;
        assert_eq!(date.to_string(), utc, "{text}");
        assert_eq!(ContentDate::parse(utc), Ok(date), "{text}");
        let read = if text.ends_with('Z') {
            Ok(date)
        } else {
            Err(InvalidValue::NotUtc)
        };
        assert_eq!(ContentDate::parse(text), read, "{text}");
    }
    // `+00:00` is UTC too, and an instant out of range is no date.
    let zero = ContentDate::parse("2026-12-17T09:30:00+00:00");
    assert_eq!(zero, Ok(date("2026-12-17T09:30:00Z")?));
    for bad in ["9999-12-31T23:00:00Z", "today"] {
        assert_eq!(ContentDate::parse(bad), Err(InvalidValue::Date), "{bad}");
    }
    Ok(())
}

fn date(text: &str) -> Result<ContentDate, InvalidValue> {
    ContentDate::new(WrittenDate::parse(text)?, &TimeZoneName::utc())
}

#[test]
fn updated_needs_a_date_and_may_not_come_before_it() -> TestResult {
    let dates = Dates::new(Some(date("2026-12-17")?), Some(date("2026-12-17")?))?;
    assert_eq!(
        dates.date().map(ToString::to_string),
        Some("2026-12-17T00:00:00Z".to_owned())
    );
    assert_eq!(dates.updated(), dates.date());
    assert_eq!(
        Dates::new(
            Some(date("2026-12-17")?),
            Some(date("2026-12-16T23:59:59")?)
        ),
        Err(InvalidValue::UpdatedBeforeDate)
    );
    assert_eq!(
        Dates::new(None, Some(date("2026-12-17")?)),
        Err(InvalidValue::UpdatedWithoutDate)
    );
    assert_eq!(Dates::new(None, None)?, Dates::default());
    Ok(())
}

fn details(status: ContentStatus, dates: Dates) -> Result<Details, InvalidValue> {
    Ok(Details {
        fields: domain::content::Fields::default(),
        title: ContentTitle::new("Hello")?,
        slug: Slug::new("hello")?,
        status,
        author: IdentityName::new("ana")?,
        dates,
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: Assignments::default(),
    })
}

#[test]
fn posts_and_pages_need_the_date_their_status_needs() -> TestResult {
    let path = ContentPath::new("hello")?;
    let dated = Dates::new(Some(date("2026-12-17")?), None)?;
    for status in ContentStatus::ALL {
        let post = Post::new(
            ContentKind::Post,
            path.clone(),
            details(status, Dates::default())?,
            true,
        );
        let page = Page::new(
            ContentKind::Page,
            path.clone(),
            details(status, Dates::default())?,
            None,
        );
        let refused = InvalidValue::StatusNeedsDate {
            status: status.as_str(),
        };
        match status {
            ContentStatus::Draft => {
                assert!(post?.sticky());
                assert_eq!(page?.path(), &path);
            }
            ContentStatus::Scheduled => {
                assert_eq!(post, Err(refused.clone()));
                assert_eq!(page.map(|_| ()), Err(refused));
            }
            ContentStatus::Published | ContentStatus::Private => {
                assert_eq!(post, Err(refused));
                assert_eq!(page?.details().status, status);
            }
        }
        let post = Post::new(
            ContentKind::Post,
            path.clone(),
            details(status, dated)?,
            false,
        )?;
        assert_eq!(post.details().status, status);
        let page = Page::new(
            ContentKind::Page,
            path.clone(),
            details(status, dated)?,
            None,
        )?;
        assert_eq!(page.details().dates.date(), dated.date());
    }
    Ok(())
}

#[test]
fn items_know_their_identity_kind_and_owner() -> TestResult {
    let post = ContentItem::Post(Post::new(
        ContentKind::Post,
        ContentPath::new("a/hello")?,
        details(ContentStatus::Draft, Dates::default())?,
        false,
    )?);
    let parent = ContentPath::new("about")?;
    let page = Page::new(
        ContentKind::Page,
        ContentPath::new("team")?,
        details(ContentStatus::Draft, Dates::default())?,
        Some(parent.clone()),
    )?;
    assert_eq!(page.parent(), Some(&parent));
    assert_eq!(page.path().as_str(), "team");
    assert_eq!(page.details().title.as_str(), "Hello");
    let page = ContentItem::Page(page);
    assert_eq!(post.kind(), ContentKind::Post);
    assert_eq!(page.kind(), ContentKind::Page);
    assert_eq!(
        post.id(),
        ContentId::new(ContentKind::Post, ContentPath::new("a/hello")?)
    );
    assert_eq!(page.id().to_string(), "content/pages/team.md");
    assert_eq!(post.details().slug.as_str(), "hello");
    assert_eq!(page.details().author.as_str(), "ana");
    assert_eq!(page.owner(), IdentityId::Admin(IdentityName::new("ana")?));
    Ok(())
}

#[test]
fn items_of_declared_kinds_have_the_shape_their_constructor_gives() -> TestResult {
    let recipes = ContentKind::Custom(TypeSlug::new("recipes")?);
    let draft = || details(ContentStatus::Draft, Dates::default());
    let path = ContentPath::new("soup")?;
    let recipe = ContentItem::Post(Post::new(recipes, path.clone(), draft()?, true)?);
    assert_eq!(recipe.kind(), recipes);
    assert_eq!(recipe.item_kind(), ItemKind::Post);
    assert_eq!(recipe.id().to_string(), "content/recipes/soup.md");
    let docs = ContentKind::Custom(TypeSlug::new("docs")?);
    let doc = Page::new(docs, path.clone(), draft()?, None)?;
    assert_eq!(doc.kind(), docs);
    assert_eq!(ContentItem::Page(doc).item_kind(), ItemKind::Page);
    assert_eq!(
        ContentItem::Page(Page::new(ContentKind::Page, path.clone(), draft()?, None)?).item_kind(),
        ItemKind::Page
    );
    assert_eq!(
        Post::new(ContentKind::Page, path.clone(), draft()?, false),
        Err(InvalidValue::WrongShape { shape: "dated" })
    );
    assert_eq!(
        Page::new(ContentKind::Post, path, draft()?, None),
        Err(InvalidValue::WrongShape {
            shape: "hierarchical"
        })
    );
    assert_eq!(
        InvalidValue::WrongShape { shape: "dated" }.to_string(),
        "is not a kind of dated items"
    );
    let published = details(ContentStatus::Published, Dates::default())?;
    assert_eq!(
        Post::new(recipes, ContentPath::new("x")?, published, false),
        Err(InvalidValue::StatusNeedsDate {
            status: "published"
        })
    );
    Ok(())
}
