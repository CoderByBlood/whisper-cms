//! Contract tests of what visitors see, and from when (specs/011-publishing-states data-model.md
//! `VisibleFrom` and `Sticky`).

use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{
    Assignments, ContentDate, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle,
    Dates, Details, Page, Post, Slug, Sticky, VisibleFrom, WrittenDate,
};
use domain::policy::IdentityName;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;

type TestResult = Result<(), InvalidValue>;

fn date(text: &str) -> Result<ContentDate, InvalidValue> {
    ContentDate::new(WrittenDate::parse(text)?, &TimeZoneName::utc())
}

fn details(status: ContentStatus, date: Option<ContentDate>) -> Result<Details, InvalidValue> {
    Ok(Details {
        fields: domain::content::Fields::default(),
        title: ContentTitle::new("Hello")?,
        slug: Slug::new("hello")?,
        status,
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

fn post(status: ContentStatus, date: Option<ContentDate>) -> Result<ContentItem, InvalidValue> {
    Post::new(
        ContentKind::Post,
        ContentPath::new("hello")?,
        details(status, date)?,
        false,
    )
    .map(ContentItem::Post)
}

fn page(status: ContentStatus, date: Option<ContentDate>) -> Result<ContentItem, InvalidValue> {
    Page::new(
        ContentKind::Page,
        ContentPath::new("hello")?,
        details(status, date)?,
        None,
    )
    .map(ContentItem::Page)
}

#[test]
fn an_items_own_value_comes_from_its_status_and_date() -> TestResult {
    let day = date("2026-12-21T09:00:00Z")?;
    let from = VisibleFrom::From(day.instant());
    let expected = [
        (ContentStatus::Draft, VisibleFrom::Never, VisibleFrom::Never),
        (ContentStatus::Published, from, VisibleFrom::Always),
        (ContentStatus::Scheduled, from, VisibleFrom::Never),
        (
            ContentStatus::Private,
            VisibleFrom::Never,
            VisibleFrom::Never,
        ),
    ];
    for (status, dated, undated_page) in expected {
        assert_eq!(
            VisibleFrom::of(post(status, Some(day))?.details()),
            dated,
            "{status:?}"
        );
        assert_eq!(
            VisibleFrom::of(page(status, Some(day))?.details()),
            dated,
            "{status:?}"
        );
        if status != ContentStatus::Scheduled {
            assert_eq!(
                VisibleFrom::of(page(status, None)?.details()),
                undated_page,
                "{status:?}"
            );
        }
    }
    assert_eq!(
        VisibleFrom::of(post(ContentStatus::Draft, None)?.details()),
        VisibleFrom::Never
    );
    Ok(())
}

#[test]
fn an_item_is_visible_from_its_instant_on() -> TestResult {
    let instant = date("2026-12-21T09:00:00Z")?.instant();
    let before = instant - SignedDuration::from_nanos(1);
    let after = instant + SignedDuration::from_secs(1);
    let from = VisibleFrom::From(instant);
    assert!(!from.at(before));
    assert!(from.at(instant));
    assert!(from.at(after));
    for moment in [Timestamp::MIN, before, instant, Timestamp::MAX] {
        assert!(VisibleFrom::Always.at(moment));
        assert!(!VisibleFrom::Never.at(moment));
    }
    assert_eq!(from.instant(), Some(instant));
    assert_eq!(VisibleFrom::Always.instant(), None);
    assert_eq!(VisibleFrom::Never.instant(), None);
    Ok(())
}

#[test]
fn sticky_filters_take_all_sticky_or_other_posts() {
    let takes = |which: Sticky| [which.takes(true), which.takes(false)];
    assert_eq!(takes(Sticky::Any), [true, true]);
    assert_eq!(takes(Sticky::Only), [true, false]);
    assert_eq!(takes(Sticky::Not), [false, true]);
}

fn visible_from() -> impl Strategy<Value = VisibleFrom> {
    let instant = (-1_000_i64..1_000)
        .prop_map(|seconds| Timestamp::UNIX_EPOCH + SignedDuration::from_secs(seconds * 3_600));
    prop_oneof![
        Just(VisibleFrom::Always),
        Just(VisibleFrom::Never),
        instant.prop_map(VisibleFrom::From),
    ]
}

proptest! {
    #[test]
    fn later_is_the_maximum_and_a_lattice(
        a in visible_from(),
        b in visible_from(),
        c in visible_from(),
    ) {
        prop_assert_eq!(a.later(b), a.max(b));
        prop_assert_eq!(a.later(b), b.later(a));
        prop_assert_eq!(a.later(b).later(c), a.later(b.later(c)));
        prop_assert_eq!(a.later(VisibleFrom::Always), a);
        prop_assert_eq!(a.later(VisibleFrom::Never), VisibleFrom::Never);
    }

    #[test]
    fn a_later_value_is_visible_only_when_both_are(
        a in visible_from(),
        b in visible_from(),
        seconds in -4_000_000_i64..4_000_000,
    ) {
        let moment = Timestamp::UNIX_EPOCH + SignedDuration::from_secs(seconds);
        prop_assert_eq!(a.later(b).at(moment), a.at(moment) && b.at(moment));
    }
}
