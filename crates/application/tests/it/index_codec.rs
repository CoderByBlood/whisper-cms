//! Contract tests for the item and build-record encodings (specs/010-content-index/research.md
//! R8, R9, SC-005), of each item's `visible_from` (specs/011-publishing-states research R7), of
//! terms (specs/012-taxonomies research R5), of custom kinds (specs/013-custom-content-types
//! research R11), and of addresses, targets, and permalink settings
//! (specs/014-permalinks-url-resolution research R4, R8).

use std::collections::BTreeSet;

use application::discovery::{Made, StoredFile};
use application::index::{
    INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexedItem, IndexedTerm, decode_build,
    decode_item, decode_made, decode_sitemap_file, decode_term, encode_build, encode_item,
    encode_made, encode_sitemap_file, encode_term,
};
use domain::configuration::{Fingerprint, TimeZoneName};
use domain::content::{
    Assignments, ContentItem, ContentKind, ContentTitle, ContentType, ContentTypes, Details, Page,
    Post, Taxonomies, Taxonomy, TaxonomySlug, Term, TermDescription, TermId, TermName, TermPath,
    TypeSlug, VisibleFrom,
};
use domain::media::{Attachments, Gallery, LibraryName, LocalFacts, PictureSize};
use domain::policy::ExtensionId;
use domain::repository::{CommitId, RepositoryPath};
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use testkit::content::{
    SAMPLE_INDEXED_ITEMS, SAMPLE_ZONE, sample_custom_items, sample_indexed_items,
};

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn types() -> domain::content::ContentTypes {
    testkit::content::sample_types()
}

fn is_damaged(result: &Result<IndexedItem, IndexError>) -> bool {
    matches!(result, Err(IndexError::Damaged { .. }))
}

#[test]
fn every_sample_item_round_trips() {
    let items = sample_indexed_items();
    assert_eq!(items.len(), SAMPLE_INDEXED_ITEMS);
    for item in items {
        assert_eq!(decode_item(&encode_item(&item), &types()), Ok(item));
    }
}

#[test]
fn a_record_cut_short_or_followed_by_bytes_is_damaged() {
    for item in sample_indexed_items() {
        let record = encode_item(&item);
        for end in 0..record.len() {
            let cut = record.get(..end).unwrap();
            assert!(is_damaged(&decode_item(cut, &types())), "cut at {end}");
        }
        let mut longer = record.clone();
        longer.push(0);
        assert!(is_damaged(&decode_item(&longer, &types())));
    }
}

#[test]
fn an_unknown_version_kind_or_flag_is_damaged() {
    let items = sample_indexed_items();
    let post = items
        .iter()
        .find(|item| matches!(item.item, ContentItem::Post(_)))
        .unwrap();
    let record = encode_item(post);
    let changed = |at: usize, byte: u8| {
        let mut record = record.clone();
        *record.get_mut(at).unwrap() = byte;
        decode_item(&record, &types())
    };
    assert!(is_damaged(&changed(0, 1)), "the version before visibility");
    assert!(is_damaged(&changed(0, 2)), "the version before terms");
    assert!(
        is_damaged(&changed(0, 3)),
        "the version before custom kinds"
    );
    assert!(is_damaged(&changed(0, 4)), "the version before addresses");
    assert!(is_damaged(&changed(0, 9)), "version");
    assert!(is_damaged(&changed(1, 7)), "shape");
    assert!(is_damaged(&changed(1, 1)), "a post as hierarchical");
    // The visibility is a tag, and for `From` an instant of 16 bytes, before the body's length;
    // the sticky flag is the byte before it.
    let instant = match post.visible_from {
        VisibleFrom::From(_) => 16,
        VisibleFrom::Always | VisibleFrom::Never => 0,
    };
    let tag = record.len() - post.body.len() - 4 - terms_length(post) - instant - 1;
    assert!(is_damaged(&changed(tag, 3)), "visibility");
    let flag = tag - 1;
    assert!(is_damaged(&changed(flag, 2)), "flag");
    assert_eq!(
        changed(flag, 1).map(|i| i.item.details().title.clone()),
        Ok(post.item.details().title.clone())
    );
}

#[test]
fn a_value_the_domain_refuses_is_damaged_never_accepted() {
    let items = sample_indexed_items();
    let item = items.first().unwrap();
    let record = encode_item(item);
    // The path is the second text, after the version, the shape, and the kind's folder name.
    let at = 2 + 4 + item.item.kind().folder().len() + 4;
    let mut bad_path = record.clone();
    *bad_path.get_mut(at).unwrap() = b'/';
    assert!(is_damaged(&decode_item(&bad_path, &types())));
    let mut not_utf8 = record;
    *not_utf8.get_mut(at).unwrap() = 0xFF;
    assert!(is_damaged(&decode_item(&not_utf8, &types())));
}

/// A list in a record has at most as many media as its place can have.
#[test]
fn a_record_with_more_media_than_an_item_can_have_is_damaged() {
    let items = sample_indexed_items();
    let plain = items
        .iter()
        .find(|one| {
            let details = one.item.details();
            details.featured_image.is_none() && details.gallery.media().is_empty()
        })
        .unwrap();
    let ContentItem::Post(post) = &plain.item else {
        panic!("{plain:?}");
    };
    let encoded = |details: Details| {
        let post = Post::new(post.kind(), post.path().clone(), details, post.sticky());
        encode_item(&IndexedItem {
            item: ContentItem::Post(post.unwrap()),
            ..plain.clone()
        })
    };
    let own = || post.details().clone();
    let medium = testkit::content::medium("https://example.com/a.jpg", "A").unwrap();
    let without = encoded(own());
    for (most, with) in [
        (
            1,
            Details {
                featured_image: Some(medium.clone()),
                ..own()
            },
        ),
        (
            200,
            Details {
                gallery: Gallery::new(vec![medium.clone()]).unwrap(),
                ..own()
            },
        ),
        (
            50,
            Details {
                attachments: Attachments::new(vec![medium.clone()]).unwrap(),
                ..own()
            },
        ),
    ] {
        let one = encoded(with);
        // Where the number of media is, which their bytes follow.
        let at = { one.iter().zip(&without) }
            .position(|(one, other)| one != other)
            .unwrap();
        let bytes = one.get(at + 4..at + 4 + one.len() - without.len()).unwrap();
        let decoded = |count: usize| {
            let mut record = without.clone();
            let length = u32::try_from(count).unwrap().to_le_bytes();
            record.splice(at..at + 4, [&length[..], &bytes.repeat(count)].concat());
            decode_item(&record, &types())
        };
        assert!(decoded(most).is_ok(), "{most}");
        assert!(is_damaged(&decoded(most + 1)), "{most}");
    }
}

#[test]
fn a_date_that_does_not_exist_in_the_zone_is_damaged() {
    // 01:30 on the last Sunday of March 2026 does not exist in London.
    let items = sample_indexed_items();
    let dated = items
        .iter()
        .find(|item| {
            item.item.details().dates.date().is_some()
                && item.item.details().dates.updated().is_none()
        })
        .unwrap();
    let written = dated.item.details().dates.date().unwrap().to_string();
    let record = encode_item(dated);
    let at = record
        .windows(written.len())
        .position(|window| window == written.as_bytes())
        .unwrap();
    // Replace the date's length and text with a time London skips.
    let gap = "2026-03-29T01:30";
    let mut record = record;
    let length = u32::try_from(gap.len()).unwrap().to_le_bytes();
    record.splice(
        at - 4..at + written.len(),
        length.into_iter().chain(gap.bytes()),
    );
    assert!(is_damaged(&decode_item(&record, &types())));
}

/// `item` with `title` and `body`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn with(item: &IndexedItem, title: &ContentTitle, body: String) -> IndexedItem {
    let retitled = |details: &Details| Details {
        title: title.clone(),
        ..details.clone()
    };
    let item = match &item.item {
        ContentItem::Post(post) => ContentItem::Post(
            Post::new(
                ContentKind::Post,
                post.path().clone(),
                retitled(post.details()),
                post.sticky(),
            )
            .unwrap(),
        ),
        ContentItem::Page(page) => ContentItem::Page(
            Page::new(
                ContentKind::Page,
                page.path().clone(),
                retitled(page.details()),
                page.parent().cloned(),
            )
            .unwrap(),
        ),
    };
    IndexedItem::new(item, body)
}

/// Whether decoding gave a build record or one of the errors the contract allows.
fn refused_or_read(decoded: &Result<IndexBuild, IndexError>) -> bool {
    matches!(
        decoded,
        Ok(_) | Err(IndexError::Damaged { .. } | IndexError::Stale { .. })
    )
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([0xab; 20]),
        zone: zone(),
        posts: u64::MAX,
        pages: 7,
        taxonomies: domain::content::Taxonomies::default(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    }
}

#[test]
fn a_build_record_round_trips() {
    assert_eq!(decode_build(&encode_build(&build())), Ok(build()));
    // Who built it is not judged here (specs/089-page-feed-repairs data-model.md `IndexBuild.program`).
    for program in ["0.0.1", "9.0.0-beta.1", ""] {
        let other = IndexBuild {
            program: program.to_owned(),
            ..build()
        };
        assert_eq!(decode_build(&encode_build(&other)), Ok(other));
    }
}

#[test]
fn a_build_record_cut_short_or_followed_by_bytes_is_damaged() {
    let record = encode_build(&IndexBuild {
        from_library: [(LibraryName::new("photos").unwrap(), 3)].into(),
        ..build()
    });
    for end in 0..record.len() {
        let cut = record.get(..end).unwrap();
        assert!(
            matches!(decode_build(cut), Err(IndexError::Damaged { .. })),
            "cut at {end}"
        );
    }
    let mut longer = record;
    longer.push(0);
    assert!(matches!(
        decode_build(&longer),
        Err(IndexError::Damaged { .. })
    ));
}

#[test]
fn a_build_record_of_another_schema_is_stale_whatever_follows() {
    for version in [0, INDEX_SCHEMA_VERSION + 1, u32::MAX] {
        let mut record = encode_build(&IndexBuild {
            schema_version: version,
            ..build()
        });
        assert_eq!(
            decode_build(&record),
            Err(IndexError::Stale { found: version })
        );
        record.truncate(4);
        assert_eq!(
            decode_build(&record),
            Err(IndexError::Stale { found: version })
        );
    }
}

#[test]
fn a_build_record_with_an_invalid_commit_or_zone_is_damaged() {
    let record = encode_build(&build());
    let commit = build().commit.as_str().to_owned();
    let at = record
        .windows(commit.len())
        .position(|window| window == commit.as_bytes())
        .unwrap();
    let mut bad_commit = record.clone();
    *bad_commit.get_mut(at).unwrap() = b'z';
    let zone = build().zone.as_str().to_owned();
    let at = record
        .windows(zone.len())
        .position(|window| window == zone.as_bytes())
        .unwrap();
    let mut bad_zone = record;
    *bad_zone.get_mut(at).unwrap() = b'!';
    for record in [bad_commit, bad_zone] {
        assert!(matches!(
            decode_build(&record),
            Err(IndexError::Damaged { .. })
        ));
    }
}

proptest! {
    #[test]
    fn any_bytes_decode_to_a_build_record_or_an_error(bytes in proptest::collection::vec(any::<u8>(), 0..80)) {
        let decoded = decode_build(&bytes);
        let encoded_again = decoded.as_ref().map(encode_build);
        prop_assert!(refused_or_read(&decoded));
        if let Ok(again) = encoded_again {
            prop_assert_eq!(again, bytes);
        }
    }
}

proptest! {
    #[test]
    fn any_title_and_body_round_trip(
        which in 0..SAMPLE_INDEXED_ITEMS,
        title in "[^\\p{Cc}]{1,40}",
        body in any::<String>(),
    ) {
        let items = sample_indexed_items();
        let item = items.get(which).unwrap();
        if let Ok(title) = ContentTitle::new(title.trim()) {
            let item = with(item, &title, body);
            prop_assert_eq!(decode_item(&encode_item(&item), &types()), Ok(item));
        }
    }

    #[test]
    fn arbitrary_bytes_decode_to_a_valid_item_or_damage(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        match decode_item(&bytes, &types()) {
            Ok(item) => prop_assert_eq!(decode_item(&encode_item(&item), &types()), Ok(item)),
            Err(error) => prop_assert!(is_damaged(&Err(error))),
        }
    }

    #[test]
    fn one_changed_byte_gives_a_valid_item_or_damage(which in 0..SAMPLE_INDEXED_ITEMS, at in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let items = sample_indexed_items();
        let mut record = encode_item(items.get(which).unwrap());
        let at = at.index(record.len());
        *record.get_mut(at).unwrap() = byte;
        match decode_item(&record, &types()) {
            Ok(item) => prop_assert_eq!(decode_item(&encode_item(&item), &types()), Ok(item)),
            Err(error) => prop_assert!(is_damaged(&Err(error))),
        }
    }
}

#[test]
fn an_unreadable_updated_date_is_damaged() {
    let item = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.details().dates.updated().is_some())
        .unwrap();
    let written = item.item.details().dates.updated().unwrap().to_string();
    let mut record = encode_item(&item);
    let at = record
        .windows(written.len())
        .rposition(|window| window == written.as_bytes())
        .unwrap();
    let garbled = "x".repeat(written.len());
    record.splice(at..at + written.len(), garbled.bytes());
    assert!(is_damaged(&decode_item(&record, &types())));
}

/// `record` with the text `old`, length and all, replaced by `new`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn with_text(record: &[u8], old: &str, new: &str) -> Vec<u8> {
    let prefixed = |text: &str| {
        let mut bytes = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        bytes.extend_from_slice(text.as_bytes());
        bytes
    };
    let find = prefixed(old);
    let at = record
        .windows(find.len())
        .position(|window| window == find.as_slice())
        .unwrap();
    let mut changed = record.to_vec();
    changed.splice(at..at + find.len(), prefixed(new));
    changed
}

/// The sample item at `path`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn sample_at(path: &str) -> IndexedItem {
    sample_indexed_items()
        .into_iter()
        .find(|item| item.item.path().as_str() == path)
        .unwrap()
}

#[test]
fn values_the_domain_refuses_are_damaged() {
    // A page whose status needs a date it does not have: the draft page `about/team`, as if
    // it were scheduled.
    let team = sample_at("about/team");
    assert_eq!(team.item.details().dates.date(), None);
    let record = with_text(&encode_item(&team), "draft", "scheduled");
    assert!(is_damaged(&decode_item(&record, &types())));
    // An update before the date.
    let dated = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.details().dates.updated().is_some())
        .unwrap();
    let updated = dated.item.details().dates.updated().unwrap().to_string();
    let record = with_text(&encode_item(&dated), &updated, "2000-01-01T00:00:00Z");
    assert!(is_damaged(&decode_item(&record, &types())));
    // A featured image that is not `https`.
    let pictured = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.details().featured_image.is_some())
        .unwrap();
    let image = pictured
        .item
        .details()
        .featured_image
        .as_ref()
        .unwrap()
        .reference()
        .to_string();
    let record = with_text(&encode_item(&pictured), &image, "ftp://example.com/a.png");
    assert!(is_damaged(&decode_item(&record, &types())));
    // An excerpt too long.
    let excerpted = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.details().excerpt.is_some())
        .unwrap();
    let excerpt = excerpted
        .item
        .details()
        .excerpt
        .as_ref()
        .unwrap()
        .as_str()
        .to_owned();
    let record = with_text(&encode_item(&excerpted), &excerpt, &"x".repeat(1001));
    assert!(is_damaged(&decode_item(&record, &types())));
    // A page whose parent is not a content path.
    let record = with_text(&encode_item(&sample_at("docs/guide")), "docs", "../docs");
    assert!(is_damaged(&decode_item(&record, &types())));
    // A template whose name no template can have.
    let asking = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.details().template.is_some())
        .unwrap();
    let record = with_text(&encode_item(&asking), "landing", "../landing");
    assert!(is_damaged(&decode_item(&record, &types())));
    // A published post without a date.
    let draft = sample_at("undated-a");
    let record = with_text(&encode_item(&draft), "draft", "published");
    assert!(is_damaged(&decode_item(&record, &types())));
    // The helper changes nothing else: the draft read back unchanged is still the draft.
    let same = with_text(&encode_item(&draft), "draft", "draft");
    assert_eq!(decode_item(&same, &types()), Ok(draft));
}

/// `item`, claiming to be visible from `visible_from`.
fn visible(item: &IndexedItem, visible_from: VisibleFrom) -> IndexedItem {
    IndexedItem {
        visible_from,
        ..item.clone()
    }
}

#[test]
fn a_post_is_visible_from_exactly_its_own_value() {
    let items = sample_indexed_items();
    for item in items
        .iter()
        .filter(|item| item.item.kind() == ContentKind::Post)
    {
        let own = VisibleFrom::of(item.item.details());
        assert_eq!(item.visible_from, own);
        for other in [VisibleFrom::Always, VisibleFrom::Never, later(own)] {
            if other != own {
                let claimed = encode_item(&visible(item, other));
                assert!(is_damaged(&decode_item(&claimed, &types())), "{other:?}");
            }
        }
    }
}

#[test]
fn a_page_is_visible_no_earlier_than_its_own_value() {
    let items = sample_indexed_items();
    for item in items
        .iter()
        .filter(|item| item.item.kind() == ContentKind::Page)
    {
        let own = VisibleFrom::of(item.item.details());
        for other in [VisibleFrom::Always, later(own), VisibleFrom::Never] {
            let decoded = decode_item(&encode_item(&visible(item, other)), &types());
            if other.later(own) == other {
                assert_eq!(decoded, Ok(visible(item, other)), "{other:?}");
            } else {
                assert!(is_damaged(&decoded), "{other:?}");
            }
        }
    }
}

/// A value later than `own`: an hour after its instant, from the Unix epoch when it has none.
fn later(own: VisibleFrom) -> VisibleFrom {
    let instant = own.instant().unwrap_or(Timestamp::UNIX_EPOCH);
    instant
        .checked_add(SignedDuration::from_hours(1))
        .map_or(VisibleFrom::Never, VisibleFrom::From)
        .later(own)
}

#[test]
fn an_instant_out_of_range_is_damaged() {
    let items = sample_indexed_items();
    let dated = items
        .iter()
        .find(|item| matches!(item.visible_from, VisibleFrom::From(_)))
        .unwrap();
    let mut record = encode_item(dated);
    let at = record.len() - dated.body.len() - 4 - 16;
    record
        .get_mut(at..at + 16)
        .unwrap()
        .copy_from_slice(&i128::MAX.to_le_bytes());
    assert!(is_damaged(&decode_item(&record, &types())));
}

/// The bytes of `item`'s terms in its record: the lists of terms it lists and of terms it has,
/// and the count of its custom fields between them (it has none); and its address after them.
fn terms_length(item: &IndexedItem) -> usize {
    let address = item.address.as_ref().map_or(0, |address| {
        4 + address
            .segments()
            .iter()
            .map(|segment| 4 + segment.len())
            .sum::<usize>()
    });
    let listed: usize = item
        .item
        .details()
        .terms
        .iter()
        .map(|(taxonomy, paths)| {
            8 + taxonomy.as_str().len() + paths.iter().map(|p| 4 + p.as_str().len()).sum::<usize>()
        })
        .sum();
    let held: usize = item
        .terms
        .iter()
        .map(|t| 8 + t.taxonomy().as_str().len() + t.path().as_str().len())
        .sum();
    13 + listed + held + address + media_length(item)
}

/// The bytes of what is known of the files of `item`, which stand just before its body.
fn media_length(item: &IndexedItem) -> usize {
    let each = item.media.iter().map(|facts| {
        let pixels = facts.pixels.map_or(0, |_| 4);
        4 + facts.path.as_str().len() + 8 + 1 + pixels
    });
    4 + each.sum::<usize>()
}

/// What is known of the file `name` in `media/`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn facts(name: &str, bytes: u64, pixels: Option<(u64, u64)>) -> LocalFacts {
    LocalFacts {
        path: RepositoryPath::new(format!("media/{name}")).unwrap(),
        bytes,
        pixels: pixels.and_then(|(width, height)| PictureSize::new(width, height)),
    }
}

#[test]
fn what_is_known_of_files_round_trips_and_is_damaged_when_altered() {
    let item = sample_indexed_items().remove(0);
    let media = vec![
        facts("a.jpg", u64::MAX, Some((1, 65_535))),
        facts("b/é.pdf", 0, None),
    ];
    let known = IndexedItem {
        media: media.clone(),
        ..item.clone()
    };
    let record = encode_item(&known);
    assert_eq!(decode_item(&record, &types()), Ok(known.clone()));
    assert_eq!(known.facts(&media[1].path), media.get(1));
    assert_eq!(known.facts(&facts("b.jpg", 0, None).path), None);
    let start = record.len() - item.body.len() - 4 - media_length(&known);
    for end in start..record.len() {
        assert!(is_damaged(&decode_item(&record[..end], &types())), "{end}");
    }
    // The width is after the count, the path, the size, and a presence byte.
    let width = start + 4 + 4 + "media/a.jpg".len() + 8 + 1;
    let mut without = record.clone();
    without[width] = 0;
    assert!(is_damaged(&decode_item(&without, &types())));
    without[width - 1] = 2;
    assert!(is_damaged(&decode_item(&without, &types())));
    assert!(is_damaged(&decode_item(
        &with_text(&record, "media/a.jpg", "../a.jpg"),
        &types()
    )));
    for media in [
        vec![media[1].clone(), media[0].clone()],
        vec![media[0].clone(), media[0].clone()],
    ] {
        let item = IndexedItem {
            media,
            ..item.clone()
        };
        assert!(is_damaged(&decode_item(&encode_item(&item), &types())));
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn term_id(taxonomy: &str, path: &str) -> TermId {
    TermId::new(
        TaxonomySlug::new(taxonomy).unwrap(),
        TermPath::new(path).unwrap(),
    )
}

/// The first sample post, listing `guides` and `rust` and holding `held`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn post_with_terms(held: Vec<TermId>) -> IndexedItem {
    let post = sample_indexed_items()
        .into_iter()
        .find(|item| matches!(item.item, ContentItem::Post(_)))
        .unwrap();
    let listed = Assignments::default()
        .with(
            TaxonomySlug::categories(),
            vec![TermPath::new("rust").unwrap()],
        )
        .unwrap()
        .with(
            TaxonomySlug::tags(),
            vec![
                TermPath::new("release").unwrap(),
                TermPath::new("news").unwrap(),
            ],
        )
        .unwrap();
    IndexedItem {
        item: post.item.with_terms(listed),
        terms: held,
        ..post
    }
}

#[test]
fn an_item_s_terms_round_trip() {
    let item = post_with_terms(vec![
        term_id("categories", "guides/rust"),
        term_id("tags", "news"),
        term_id("tags", "release"),
    ]);
    assert_eq!(decode_item(&encode_item(&item), &types()), Ok(item.clone()));
    let record = encode_item(&item);
    for end in 0..record.len() {
        assert!(
            is_damaged(&decode_item(record.get(..end).unwrap(), &types())),
            "cut at {end}"
        );
    }
}

#[test]
fn with_terms_sorts_and_removes_repeats() {
    let item = post_with_terms(Vec::new()).with_terms(vec![
        term_id("tags", "release"),
        term_id("categories", "guides"),
        term_id("tags", "release"),
    ]);
    assert_eq!(
        item.terms,
        [term_id("categories", "guides"), term_id("tags", "release")]
    );
}

#[test]
fn unsorted_repeated_or_invalid_terms_are_damaged() {
    for held in [
        vec![term_id("tags", "release"), term_id("categories", "guides")],
        vec![term_id("tags", "release"), term_id("tags", "release")],
    ] {
        assert!(is_damaged(&decode_item(
            &encode_item(&post_with_terms(held)),
            &types()
        )));
    }
    let record = encode_item(&post_with_terms(vec![term_id("tags", "zz")]));
    // An invalid held path, an invalid taxonomy, and a listed term repeated.
    for (old, new) in [
        ("zz", "Zz"),
        ("categories", "Categories"),
        ("news", "release"),
    ] {
        let changed = with_text(&record, old, new);
        assert!(
            is_damaged(&decode_item(&changed, &types())),
            "{old} → {new}"
        );
    }
    let listed = encode_item(&post_with_terms(Vec::new()));
    assert!(is_damaged(&decode_item(
        &with_text(&listed, "rust", "Rust"),
        &types()
    )));
    // A held term whose taxonomy is not a slug; `audience` is in no other text of the record.
    let held = encode_item(&post_with_terms(vec![term_id("audience", "zz")]));
    assert!(is_damaged(&decode_item(
        &with_text(&held, "audience", "Audience"),
        &types()
    )));
}

#[test]
fn an_invalid_title_slug_status_or_author_is_damaged() {
    let team = sample_at("about/team");
    let details = team.item.details();
    let record = encode_item(&team);
    for (old, new) in [
        (details.title.as_str(), ""),
        (details.slug.as_str(), "Not a slug"),
        (details.status.as_str(), "unknown"),
        (details.author.as_str(), ""),
    ] {
        let changed = with_text(&record, old, new);
        assert!(
            is_damaged(&decode_item(&changed, &types())),
            "{old} → {new}"
        );
    }
}

#[test]
fn an_optional_value_whose_flag_is_neither_0_nor_1_is_damaged() {
    let excerpted = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.details().excerpt.is_some())
        .unwrap();
    let excerpt = excerpted.item.details().excerpt.as_ref().unwrap().as_str();
    let mut record = encode_item(&excerpted);
    let mut prefixed = u32::try_from(excerpt.len()).unwrap().to_le_bytes().to_vec();
    prefixed.extend_from_slice(excerpt.as_bytes());
    let at = record
        .windows(prefixed.len())
        .position(|window| window == prefixed.as_slice())
        .unwrap();
    // The byte before the excerpt says it is present.
    assert_eq!(record[at - 1], 1);
    record[at - 1] = 2;
    assert!(is_damaged(&decode_item(&record, &types())));
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn declaring_build() -> IndexBuild {
    let declared = |slug: &str, hierarchical: bool, kinds: &[ContentKind]| {
        Taxonomy::new(
            TaxonomySlug::new(slug).unwrap(),
            TermName::new(format!("All {slug}")).unwrap(),
            hierarchical,
            kinds.iter().copied().collect::<BTreeSet<_>>(),
        )
        .unwrap()
    };
    IndexBuild {
        taxonomies: Taxonomies::new(
            vec![
                declared("series", true, &[ContentKind::Post]),
                declared("audience", false, &[ContentKind::Post, ContentKind::Page]),
                declared("sections", false, &[ContentKind::Page]),
            ],
            Some(TermPath::new("news/general").unwrap()),
        )
        .unwrap(),
        ..build()
    }
}

#[test]
fn a_build_record_with_taxonomies_round_trips() {
    let record = encode_build(&declaring_build());
    assert_eq!(decode_build(&record), Ok(declaring_build()));
    for end in 0..record.len() {
        assert!(
            matches!(
                decode_build(record.get(..end).unwrap()),
                Err(IndexError::Damaged { .. })
            ),
            "cut at {end}"
        );
    }
}

/// The bytes from `permalinks` to the end of a build record without former page bases: five
/// texts, an optional text, a byte, the digest of the redirects, and an empty list.
fn permalinks_length(permalinks: &domain::address::Permalinks) -> usize {
    let texts = [
        permalinks.posts.to_string(),
        permalinks.category_base.to_string(),
        permalinks.tag_base.to_string(),
        permalinks.author_base.to_string(),
        permalinks.page_base.to_string(),
    ];
    let date = permalinks
        .date_base
        .as_ref()
        .map_or(0, |base| 4 + base.to_string().len());
    let search = permalinks.search.as_ref();
    let search = search.map_or(0, |base| 4 + base.as_str().len());
    let texts = texts.iter().map(|text| 4 + text.len()).sum::<usize>();
    let feeds = permalinks.feeds.as_ref();
    let feeds = feeds.map_or(0, |base| 4 + base.as_str().len());
    // After them, that there is no language, and the digest of the permitted HTML.
    let front = permalinks.front.as_ref();
    let pages = [
        front.map(domain::address::FrontPage::page),
        front.and_then(domain::address::FrontPage::posts),
    ];
    let pages = pages
        .iter()
        .flatten()
        .map(|page| 4 + page.path().as_str().len());
    let front = 2 + pages.sum::<usize>();
    texts + 1 + date + 1 + 1 + search + 1 + feeds + front + 1 + 32 + 4 + 8 + 48 + 36 + 32
}

#[test]
fn a_build_record_with_invalid_taxonomies_is_damaged() {
    let record = encode_build(&declaring_build());
    let damaged = |record: &[u8]| matches!(decode_build(record), Err(IndexError::Damaged { .. }));
    // The last taxonomy is `series`: its name, its hierarchical flag, its one kind, `posts`, and
    // no base of its own; the permalink settings follow.
    let last = record.len() - permalinks_length(&declaring_build().permalinks) - 2;
    let flag = last - 5 - 4 - 4;
    for (at, byte) in [(last, 0), (last, b'S'), (flag, 2)] {
        let mut changed = record.clone();
        *changed.get_mut(at).unwrap() = byte;
        assert!(damaged(&changed), "byte {at} = {byte}");
    }
    for (old, new) in [
        ("series", "Series"),
        ("All series", " All"),
        ("news/general", "News"),
        ("audience", "parent"),
    ] {
        assert!(damaged(&with_text(&record, old, new)), "{old} → {new}");
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn indexed_terms() -> Vec<IndexedTerm> {
    let id = term_id("categories", "guides/rust");
    vec![
        IndexedTerm {
            term: Term::defined(
                id.clone(),
                TermName::new("Rust").unwrap(),
                Some(TermDescription::new("All about\nRust.").unwrap()),
            ),
            posts: 3,
            pages: u64::MAX,
            custom: std::collections::BTreeMap::new(),
            address: domain::address::Address::new(["category", "guides", "rust"]).unwrap(),
        },
        IndexedTerm {
            term: Term::defined(id.clone(), TermName::new("Rust").unwrap(), None),
            posts: 0,
            pages: 0,
            custom: std::collections::BTreeMap::new(),
            address: domain::address::Address::new(["category", "guides", "rust"]).unwrap(),
        },
        IndexedTerm {
            term: Term::undefined(term_id("tags", "release")),
            posts: 1,
            pages: 0,
            custom: std::collections::BTreeMap::new(),
            address: domain::address::Address::new(["tag", "release"]).unwrap(),
        },
    ]
}

#[test]
fn a_term_record_round_trips_and_is_damaged_when_cut() {
    for term in indexed_terms() {
        let record = encode_term(&term);
        assert_eq!(decode_term(&record), Ok(term.clone()));
        for end in 0..record.len() {
            assert!(
                matches!(
                    decode_term(record.get(..end).unwrap()),
                    Err(IndexError::Damaged { .. })
                ),
                "cut at {end}"
            );
        }
        let mut longer = record.clone();
        longer.push(0);
        assert!(matches!(
            decode_term(&longer),
            Err(IndexError::Damaged { .. })
        ));
    }
}

#[test]
fn a_term_record_the_domain_refuses_is_damaged() {
    let damaged = |record: &[u8]| matches!(decode_term(record), Err(IndexError::Damaged { .. }));
    let [described, defined, undefined] = indexed_terms().try_into().unwrap();
    let record = encode_term(&described);
    let mut version = record.clone();
    *version.get_mut(0).unwrap() = 2;
    assert!(damaged(&version));
    for (old, new) in [
        ("categories", "Categories"),
        ("guides/rust", "guides//rust"),
        ("Rust", " Rust"),
        ("All about\nRust.", "\u{7}"),
    ] {
        assert!(damaged(&with_text(&record, old, new)), "{old} → {new}");
    }
    // The defined flag is the byte before the two counts and the empty list of custom counts.
    let flag = record.len() - 21;
    let mut flag_two = record.clone();
    *flag_two.get_mut(flag).unwrap() = 2;
    assert!(damaged(&flag_two));
    let mut not_defined = encode_term(&defined);
    let flag = not_defined.len() - 21;
    *not_defined.get_mut(flag).unwrap() = 0;
    assert!(
        damaged(&not_defined),
        "an undefined term named other than its slug"
    );
    let mut described_undefined = record;
    *described_undefined
        .get_mut(flag + record_shift(&described, &defined))
        .unwrap() = 0;
    assert!(
        damaged(&described_undefined),
        "an undefined term with a description"
    );
    let renamed = with_text(&encode_term(&undefined), "release", "releases");
    assert!(
        damaged(&renamed),
        "an undefined term whose name is not its last slug"
    );
}

/// How much longer `a`'s record is than `b`'s.
fn record_shift(a: &IndexedTerm, b: &IndexedTerm) -> usize {
    encode_term(a).len() - encode_term(b).len()
}

proptest! {
    #[test]
    fn any_bytes_decode_to_a_term_or_damage(bytes in proptest::collection::vec(any::<u8>(), 0..120)) {
        let decoded = decode_term(&bytes);
        prop_assert!(matches!(decoded, Ok(_) | Err(IndexError::Damaged { .. })), "{decoded:?}");
    }
}

/// The types of [`types`] with each kind's shape swapped.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn reshaped() -> ContentTypes {
    ContentTypes::new(
        types()
            .declared()
            .map(|declared| {
                ContentType::new(
                    declared.kind(),
                    declared.name().clone(),
                    !declared.hierarchical(),
                )
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn custom_items_of_both_shapes_round_trip_by_their_kind_s_name() {
    let items = sample_custom_items();
    assert_eq!(items.len(), SAMPLE_INDEXED_ITEMS);
    for item in items {
        let record = encode_item(&item);
        assert_eq!(decode_item(&record, &types()), Ok(item.clone()));
        let undeclared = decode_item(&record, &ContentTypes::default());
        assert!(is_damaged(&undeclared), "{:?} undeclared", item.item.id());
        let wrong_shape = decode_item(&record, &reshaped());
        assert!(is_damaged(&wrong_shape), "{:?} reshaped", item.item.id());
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn typed_build() -> IndexBuild {
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let taxonomy = Taxonomy::new(
        TaxonomySlug::new("cuisines").unwrap(),
        TermName::new("Cuisines").unwrap(),
        false,
        [ContentKind::Post, recipes].into_iter().collect(),
    )
    .unwrap();
    IndexBuild {
        taxonomies: Taxonomies::new(vec![taxonomy], None).unwrap(),
        types: types(),
        custom: [("docs", 2), ("recipes", 3)]
            .into_iter()
            .map(|(slug, count)| (TypeSlug::new(slug).unwrap(), count))
            .collect(),
        ..build()
    }
}

#[test]
fn a_build_record_with_types_round_trips_and_is_damaged_when_cut() {
    let record = encode_build(&typed_build());
    assert_eq!(decode_build(&record), Ok(typed_build()));
    for end in 0..record.len() {
        assert!(
            matches!(
                decode_build(record.get(..end).unwrap()),
                Err(IndexError::Damaged { .. })
            ),
            "cut at {end}"
        );
    }
}

#[test]
fn a_build_record_with_invalid_types_or_counts_is_damaged() {
    let damaged = |build: &IndexBuild| {
        matches!(
            decode_build(&encode_build(build)),
            Err(IndexError::Damaged { .. })
        )
    };
    let record = encode_build(&typed_build());
    let damaged_record =
        |record: &[u8]| matches!(decode_build(record), Err(IndexError::Damaged { .. }));
    // A type whose slug is no slug, a reserved one, or a name that is no name.
    for (old, new) in [("docs", "Docs"), ("docs", "posts"), ("Recipes", " Recipes")] {
        assert!(
            damaged_record(&with_text(&record, old, new)),
            "{old} → {new}"
        );
    }
    // The second type's hierarchical flag, the byte after its name, is neither 0 nor 1.
    let name = b"Recipes";
    let at = record
        .windows(name.len())
        .position(|window| window == name)
        .unwrap()
        + name.len();
    let mut flag = record.clone();
    flag[at] = 2;
    assert!(damaged_record(&flag));
    // Counts of an undeclared kind, and a taxonomy of one.
    assert!(damaged(&IndexBuild {
        types: ContentTypes::default(),
        taxonomies: Taxonomies::default(),
        ..typed_build()
    }));
    assert!(damaged(&IndexBuild {
        types: ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        ..typed_build()
    }));
    // A type repeated, and a count: the second slug written as the first.
    assert!(damaged_record(&with_text(&record, "recipes", "docs")));
    let count = |slug: &str, count: u64| {
        let length = u32::try_from(slug.len()).unwrap().to_le_bytes();
        [&length[..], slug.as_bytes(), &count.to_le_bytes()].concat()
    };
    let (second, first) = (count("recipes", 3), count("docs", 3));
    let place = { record.windows(second.len()) }
        .position(|part| part == second)
        .unwrap();
    let mut repeated = record;
    repeated.splice(place..place + second.len(), first);
    assert!(damaged_record(&repeated));
}

#[test]
fn a_term_record_with_custom_counts_round_trips_and_is_damaged_when_unsorted() {
    let described = indexed_terms().into_iter().next().unwrap();
    let term = IndexedTerm {
        custom: [("docs", 1), ("recipes", u64::MAX)]
            .into_iter()
            .map(|(slug, count)| (TypeSlug::new(slug).unwrap(), count))
            .collect(),
        ..described
    };
    let record = encode_term(&term);
    assert_eq!(decode_term(&record), Ok(term));
    for end in 0..record.len() {
        assert!(matches!(
            decode_term(record.get(..end).unwrap()),
            Err(IndexError::Damaged { .. })
        ));
    }
    let damaged = |record: &[u8]| matches!(decode_term(record), Err(IndexError::Damaged { .. }));
    assert!(damaged(&with_text(&record, "recipes", "docs")), "repeated");
    assert!(
        damaged(&with_text(&record, "recipes", "apples")),
        "unsorted"
    );
    assert!(
        damaged(&with_text(&record, "recipes", "Recipes")),
        "no slug"
    );
}

// ---- Custom fields (specs/013-custom-content-types research R11, T031) ----

fn field_types() -> ContentTypes {
    testkit::content::sample_field_types()
}

fn field_items() -> Vec<IndexedItem> {
    testkit::content::sample_field_items()
        .into_iter()
        .map(|item| IndexedItem::new(item, "Body\n".to_owned()))
        .collect()
}

/// The first field item with `fields` instead of its own.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn with_fields(fields: Vec<(&str, domain::content::FieldValue)>) -> IndexedItem {
    let fields = fields
        .into_iter()
        .map(|(name, value)| (domain::content::FieldName::new(name).unwrap(), value))
        .collect();
    let item = field_items().remove(0).item.with_fields(fields);
    IndexedItem::new(item, "Body\n".to_owned())
}

/// `record` with the `n`th (from 0) text `old`, length and all, replaced by `new`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn with_nth_text(record: &[u8], old: &str, new: &str, n: usize) -> Vec<u8> {
    let prefixed = |text: &str| {
        let mut bytes = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        bytes.extend_from_slice(text.as_bytes());
        bytes
    };
    let find = prefixed(old);
    let at = record
        .windows(find.len())
        .enumerate()
        .filter(|(_, window)| *window == find.as_slice())
        .nth(n)
        .map(|(at, _)| at)
        .unwrap();
    let mut changed = record.to_vec();
    changed.splice(at..at + find.len(), prefixed(new));
    changed
}

#[test]
fn fields_of_every_type_round_trip_and_need_their_declarations() {
    for item in field_items() {
        let record = encode_item(&item);
        assert_eq!(decode_item(&record, &field_types()), Ok(item.clone()));
        // Without the declarations, a field is one the kind does not declare.
        assert!(is_damaged(&decode_item(&record, &types())));
        for end in 0..record.len() {
            let cut = record.get(..end).unwrap();
            assert!(
                is_damaged(&decode_item(cut, &field_types())),
                "cut at {end}"
            );
        }
    }
}

#[test]
fn a_field_value_its_declaration_or_type_refuses_is_damaged() {
    use domain::content::{FieldText, FieldValue};
    let text = |text: &str| FieldValue::Text(FieldText::new(text).unwrap());
    for fields in [
        vec![("servings", FieldValue::Integer(51))],
        vec![("servings", text("4"))],
        vec![("ingredients", FieldValue::List(Vec::new()))],
        vec![("vegan", FieldValue::List(vec![FieldValue::Boolean(true)]))],
    ] {
        let record = encode_item(&with_fields(fields.clone()));
        assert!(
            is_damaged(&decode_item(&record, &field_types())),
            "{fields:?}"
        );
    }
}

#[test]
fn fields_out_of_name_order_or_repeated_or_with_an_unknown_tag_are_damaged() {
    use domain::content::{FieldText, FieldValue};
    let notes = FieldValue::LongText(FieldText::new("thai").unwrap());
    let record = encode_item(&with_fields(vec![
        ("cuisine", FieldValue::Choice("thai".to_owned())),
        ("notes", notes),
    ]));
    let repeated = with_nth_text(&record, "cuisine", "notes", 0);
    assert!(is_damaged(&decode_item(&repeated, &field_types())));
    let unknown = with_nth_text(&record, "cuisine", "flavour", 0);
    assert!(is_damaged(&decode_item(&unknown, &field_types())));
    let invalid = with_nth_text(&record, "cuisine", "Cuisine", 0);
    assert!(is_damaged(&decode_item(&invalid, &field_types())));
    // The tag byte follows the field's name.
    let name = with_nth_text(&record, "cuisine", "cuisine", 0);
    let at = name
        .windows(7)
        .position(|window| window == b"cuisine")
        .unwrap()
        + 7;
    let mut tagged = record;
    tagged[at] = 9;
    assert!(is_damaged(&decode_item(&tagged, &field_types())));
}

#[test]
fn dates_are_stored_in_utc_and_no_other_form_is_accepted() {
    use domain::content::{ContentDate, FieldValue, WrittenDate};
    let tokyo = TimeZoneName::parse("Asia/Tokyo").unwrap();
    let written = WrittenDate::parse("2026-12-17T09:30:00").unwrap();
    let date = ContentDate::new(written, &tokyo).unwrap();
    let item = with_fields(vec![("cooked_on", FieldValue::Date(date))]);
    let record = encode_item(&item);
    assert_eq!(decode_item(&record, &field_types()), Ok(item));
    for other in [
        "2026-12-17",
        "2026-12-17T00:30:00",
        "2026-12-17T00:30:00+01:00",
    ] {
        let changed = with_text(&record, "2026-12-17T00:30:00Z", other);
        assert_ne!(changed, record);
        assert!(
            is_damaged(&decode_item(&changed, &field_types())),
            "{other}"
        );
    }
}

fn field_build() -> IndexBuild {
    IndexBuild {
        types: field_types(),
        ..build()
    }
}

#[test]
fn a_build_record_keeps_its_field_declarations() {
    let record = encode_build(&field_build());
    assert_eq!(decode_build(&record), Ok(field_build()));
    for end in 0..record.len() {
        let cut = record.get(..end).unwrap();
        assert!(
            matches!(decode_build(cut), Err(IndexError::Damaged { .. })),
            "cut at {end}"
        );
    }
}

#[test]
fn a_field_declaration_its_rules_refuse_is_damaged() {
    let record = encode_build(&field_build());
    let damaged = |old: &str, new: &str, n: usize| {
        let changed = with_nth_text(&record, old, new, n);
        assert!(
            matches!(decode_build(&changed), Err(IndexError::Damaged { .. })),
            "{old} → {new} ({n})"
        );
    };
    damaged("servings", "Servings", 0);
    damaged("integer", "integr", 0);
    damaged("Servings", "two\nlines", 0);
    damaged("choice", "integer", 0);
    // The first `text` is the type of posts' `subtitle`; the second, `ingredients`, is queryable.
    damaged("text", "long_text", 1);
    damaged("rating", "vegan", 0);
    // `recipes`: the type, then the kind its fields are of, then the kind `related` takes.
    damaged("recipes", "events", 1);
    damaged("recipes", "events", 2);
}

#[test]
fn a_build_record_whose_kinds_of_fields_are_not_slugs_is_damaged() {
    // The types, the kinds of their fields, and the items counted of each kind name `recipes`.
    let recipes = domain::content::TypeSlug::new("recipes").unwrap();
    let record = encode_build(&IndexBuild {
        custom: [(recipes, 4)].into_iter().collect(),
        ..field_build()
    });
    let mut prefixed = 7_u32.to_le_bytes().to_vec();
    prefixed.extend_from_slice(b"recipes");
    let occurrences = record
        .windows(prefixed.len())
        .filter(|window| *window == prefixed.as_slice())
        .count();
    assert!(
        occurrences >= 3,
        "the types, the kinds of fields, and the counts"
    );
    for n in 0..occurrences {
        let changed = with_nth_text(&record, "recipes", "Not a slug", n);
        assert!(
            matches!(decode_build(&changed), Err(IndexError::Damaged { .. })),
            "{n}"
        );
    }
}

/// specs/037-media-references data-model.md: in how many files each source of media is used.
#[test]
fn a_build_record_keeps_which_sources_of_media_are_used() {
    let source = |name: &str| domain::media::LibraryName::new(name).unwrap();
    let build = IndexBuild {
        from_library: [(source("photos"), 3), (source("sounds"), 1)].into(),
        ..field_build()
    };
    let record = encode_build(&build);
    assert_eq!(decode_build(&record), Ok(build));
    // No name of a source, and one that is there twice.
    for wrong in ["Photos", "sounds"] {
        let changed = with_nth_text(&record, "photos", wrong, 0);
        assert!(
            matches!(decode_build(&changed), Err(IndexError::Damaged { .. })),
            "{wrong}"
        );
    }
}

#[test]
fn fields_round_trip_alone_and_bytes_they_did_not_write_are_damaged() {
    let types = field_types();
    let recipes = types
        .get(ContentKind::Custom(
            domain::content::TypeSlug::new("recipes").unwrap(),
        ))
        .unwrap();
    let item = testkit::content::sample_field_items()
        .into_iter()
        .find(|item| item.kind() != ContentKind::Post)
        .unwrap();
    let fields = item.details().fields.clone();
    let bytes = application::index::encode_fields(&fields);
    assert_eq!(
        application::index::decode_fields(&bytes, recipes, &types),
        Ok(fields)
    );
    for damaged in [&[1_u8, 0, 0, 0][..], &[0, 0, 0, 0, 9][..]] {
        assert!(matches!(
            application::index::decode_fields(damaged, recipes, &types),
            Err(IndexError::Damaged { .. })
        ));
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn address(segments: &[&str]) -> domain::address::Address {
    domain::address::Address::new(segments).unwrap()
}

#[test]
fn an_item_s_address_round_trips_and_an_invalid_one_is_damaged() {
    for item in sample_indexed_items() {
        let slug = item.item.details().slug.as_str().to_owned();
        let addressed = item.with_address(Some(address(&["2026", "über", &slug])));
        let record = encode_item(&addressed);
        assert_eq!(decode_item(&record, &types()), Ok(addressed.clone()));
        for end in 0..record.len() {
            assert!(is_damaged(&decode_item(
                record.get(..end).unwrap(),
                &types()
            )));
        }
        // A segment no address has, and a presence byte neither 0 nor 1.
        let dotted = with_text(&record, "über", "..");
        assert!(is_damaged(&decode_item(&dotted, &types())));
        let after = media_length(&addressed) + 4 + addressed.body.len();
        let at = record.len() - after - (4 + 4 + 4 + 4 + 5 + 4 + slug.len());
        let mut flag = record.clone();
        *flag.get_mut(at - 1).unwrap() = 2;
        assert!(is_damaged(&decode_item(&flag, &types())));
    }
}

#[test]
fn a_term_record_without_a_valid_address_is_damaged() {
    let damaged = |record: &[u8]| matches!(decode_term(record), Err(IndexError::Damaged { .. }));
    let term = indexed_terms().into_iter().next().unwrap();
    let record = encode_term(&term);
    assert!(damaged(&with_text(&record, "rust", "")), "an empty segment");
    // The address's presence byte comes before its count and its three segments.
    let at = record.len() - (4 + 4 + 8 + 4 + 6 + 4 + 4) - 1;
    let mut absent = record.get(..=at).unwrap().to_vec();
    *absent.last_mut().unwrap() = 0;
    assert!(damaged(&absent), "a term without one");
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn addressed_build() -> IndexBuild {
    use domain::address::{PerPage, Permalinks, Segment, Structure};
    let segment = |text: &str| Segment::new(text).unwrap();
    let base = typed_build();
    let types = base
        .types
        .iter()
        .map(|declared| match declared.kind().folder() {
            "recipes" => declared.clone().with_address(
                Some(segment("food")),
                Some(Structure::parse("/food/{year}/{slug}/").unwrap()),
            ),
            "docs" => declared.clone().with_address(Some(segment("manual")), None),
            _ => Ok(declared.clone()),
        })
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let taxonomies = base
        .taxonomies
        .declared()
        .map(|taxonomy| taxonomy.clone().with_base(Some(segment("cuisine"))))
        .collect();
    IndexBuild {
        types: ContentTypes::new(
            types
                .into_iter()
                .filter(|t| matches!(t.kind(), ContentKind::Custom(_)))
                .collect(),
        )
        .unwrap(),
        taxonomies: Taxonomies::new(taxonomies, None).unwrap(),
        permalinks: Permalinks {
            posts: Structure::parse("/{category}/{slug}/").unwrap(),
            category_base: segment("topics"),
            tag_base: segment("labels"),
            author_base: segment("by"),
            page_base: segment("p"),
            date_base: Some(segment("archive")),
            per_page: PerPage::new(100).unwrap(),
            search: Some(segment("find")),
            feeds: Some(segment("news")),
            front: domain::address::FrontPage::new(
                domain::content::ContentPath::new("welcome").unwrap(),
                Some(domain::content::ContentPath::new("team/news").unwrap()),
            ),
        },
        language: domain::search::Language::new("pt-BR").ok(),
        ..base
    }
}

#[test]
fn a_build_record_keeps_its_permalinks_and_bases() {
    let build = addressed_build();
    let record = encode_build(&build);
    assert_eq!(decode_build(&record), Ok(build.clone()));
    for end in 0..record.len() {
        assert!(matches!(
            decode_build(record.get(..end).unwrap()),
            Err(IndexError::Damaged { .. })
        ));
    }
    let damaged = |record: &[u8]| matches!(decode_build(record), Err(IndexError::Damaged { .. }));
    for (old, new) in [
        // A structure the settings refuse, a base no segment is, and two settings with one base.
        ("/{category}/{slug}/", "/{slug}/{category}/"),
        ("/food/{year}/{slug}/", "/food/{category}/{slug}/"),
        ("topics", "Topics"),
        ("labels", "topics"),
        ("cuisine", "by"),
        ("manual", "2026"),
        ("archive", ""),
        // One page cannot be at two addresses, and each is a page's path.
        ("team/news", "welcome"),
        ("team/news", "../news"),
        ("welcome", "/welcome"),
    ] {
        assert!(damaged(&with_text(&record, old, new)), "{old} → {new}");
    }
    // The number of items a page lists, before the digests of redirects, HTML, components, sources of media, and authors, which are used nowhere, what is not shown, the empty list of
    // former page bases, the length of the line, and the digest, out of range.
    let mut none = record.clone();
    let at = none.len() - 32 - 8 - 4 - 48 - 36 - 32 - 32 - 32 - 1;
    *none.get_mut(at).unwrap() = 0;
    assert!(damaged(&none));
}

#[test]
fn every_stored_target_round_trips_and_others_are_damaged() {
    use application::index::{decode_target, encode_target};
    use domain::address::{ArchiveDate, Target};
    use domain::policy::IdentityName;
    let types = types();
    let damaged = |record: &[u8]| {
        matches!(
            decode_target(record, &types),
            Err(IndexError::Damaged { .. })
        )
    };
    let stored = sample_custom_items()
        .into_iter()
        .chain(sample_indexed_items())
        .map(|item| Target::Item(item.item.id()))
        .chain(types.kinds().map(Target::Listing))
        .chain([Target::Term(term_id("categories", "guides/rust"))]);
    for target in stored {
        let record = encode_target(&target);
        assert_eq!(decode_target(&record, &types), Ok(target.clone()));
        for end in 0..record.len() {
            assert!(
                damaged(record.get(..end).unwrap()),
                "{target:?} cut at {end}"
            );
        }
        let mut longer = record.clone();
        longer.push(0);
        assert!(damaged(&longer));
        let mut version = record.clone();
        *version.first_mut().unwrap() = 4;
        assert!(damaged(&version));
    }
    // Archives recognized by shape are never stored.
    let date = ArchiveDate::new(2026, Some(12), None).unwrap();
    let author = IdentityName::new("ana").unwrap();
    for shaped in [
        Target::Date {
            kind: ContentKind::Post,
            date,
        },
        Target::Author {
            kind: ContentKind::Post,
            name: author,
        },
        Target::Feed(domain::feed::Feed {
            of: domain::feed::FeedOf::Posts,
            format: domain::feed::FeedFormat::Rss,
        }),
    ] {
        assert!(damaged(&encode_target(&shaped)));
    }
    // A kind the site does not have, an invalid path, and an invalid term.
    let recipe = Target::Listing(ContentKind::Custom(TypeSlug::new("recipes").unwrap()));
    assert!(matches!(
        decode_target(&encode_target(&recipe), &ContentTypes::default()),
        Err(IndexError::Damaged { .. })
    ));
    let post = sample_indexed_items().into_iter().next().unwrap();
    let record = encode_target(&Target::Item(post.item.id()));
    assert!(damaged(&with_text(
        &record,
        post.item.path().as_str(),
        "a//b"
    )));
    let record = encode_target(&Target::Term(term_id("tags", "rust")));
    assert!(damaged(&with_text(&record, "tags", "Tags")));
    assert!(damaged(&with_text(&record, "rust", "")));
}

#[test]
fn a_build_record_keeps_its_redirects_and_former_page_bases() {
    let segment = |text: &str| domain::address::Segment::new(text).unwrap();
    let declared = domain::redirect::Redirects::new(false, Vec::new()).unwrap();
    let build = IndexBuild {
        redirects: declared.digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: vec![segment("seite"), segment("blatt")],
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"another"),
        ..addressed_build()
    };
    let record = encode_build(&build);
    assert_eq!(decode_build(&record), Ok(build));
    for (old, new) in [("seite", "blatt"), ("blatt", "p"), ("seite", "Seite")] {
        assert!(
            matches!(
                decode_build(&with_text(&record, old, new)),
                Err(IndexError::Damaged { .. })
            ),
            "{old} → {new}"
        );
    }
}

/// The bytes of `bytes` in the first place where they read `old`, replaced by `new`.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn with_bytes(record: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    let at = record
        .windows(old.len())
        .position(|window| window == old)
        .unwrap();
    let (before, after) = record.split_at(at);
    [before, new, after.get(old.len()..).unwrap()].concat()
}

#[test]
fn every_redirect_round_trips_and_is_damaged_when_cut() {
    use application::index::{decode_redirect, encode_redirect};
    let types = types();
    let damaged = |record: &[u8]| {
        matches!(
            decode_redirect(record, &types),
            Err(IndexError::Damaged { .. })
        )
    };
    for redirect in testkit::content::sample_redirects() {
        let record = encode_redirect(&redirect);
        assert_eq!(decode_redirect(&record, &types), Ok(redirect.clone()));
        for end in 0..record.len() {
            assert!(
                damaged(record.get(..end).unwrap()),
                "{redirect:?} cut at {end}"
            );
        }
        let mut longer = record.clone();
        longer.push(0);
        assert!(damaged(&longer));
        let mut version = record;
        *version.first_mut().unwrap() = 4;
        assert!(damaged(&version));
    }
}

#[test]
fn a_redirect_the_domain_refuses_is_damaged() {
    use application::index::{decode_redirect, encode_redirect};
    let types = types();
    let damaged = |record: &[u8]| {
        matches!(
            decode_redirect(record, &types),
            Err(IndexError::Damaged { .. })
        )
    };
    let samples = testkit::content::sample_redirects();
    let record = |at: usize| encode_redirect(samples.get(at).unwrap());
    let (shop, former, both) = (record(0), record(2), record(6));
    // Without an address; with a declared redirect without a source, and without a destination.
    assert!(damaged(&[5, 0, 0, 0, 0, 0, 0]));
    assert!(damaged(&with_bytes(
        &shop,
        b"shop\x01\x01",
        b"shop\x01\x00"
    )));
    let media = record(4);
    assert!(damaged(&with_bytes(
        &media,
        b"files\x00\x01",
        b"files\x00\x00"
    )));
    // A destination that is neither on the site nor elsewhere, and one that is not `https://`.
    let at = shop.windows(5).position(|bytes| bytes == b"https").unwrap() - 5;
    let mut nowhere = shop.clone();
    *nowhere.get_mut(at).unwrap() = 2;
    assert!(damaged(&nowhere));
    assert!(damaged(&with_bytes(&shop, b"https", b"ftp:/")));
    // A source other than its address, a kind the site does not have, an invalid commit, and one
    // former holder twice.
    assert!(damaged(&with_bytes(&both, b"Label", b"Other")));
    assert!(damaged(&with_text(&former, "posts", "nothing")));
    assert!(damaged(&with_text(&former, &"01".repeat(20), "01")));
    let twice = with_text(&former, "posts", "pages");
    assert!(damaged(&with_text(&twice, "about/team", "new")));
}

proptest! {
    #[test]
    fn any_bytes_decode_to_a_redirect_or_damage(bytes in proptest::collection::vec(any::<u8>(), 0..120)) {
        let decoded = application::index::decode_redirect(&bytes, &types());
        if let Ok(redirect) = decoded {
            prop_assert_eq!(application::index::encode_redirect(&redirect), bytes);
        }
    }
}

#[test]
fn stored_content_cut_short_followed_by_bytes_or_changed_is_damaged() {
    use application::index::{StoredContent, decode_content, encode_content};
    use domain::html::{Anchor, OutlineEntry, RenderedContent};
    let heading = |level, text: &str| OutlineEntry {
        level,
        text: text.to_owned(),
        anchor: Anchor::of(text),
    };
    let content = RenderedContent {
        html: "<p>Größe</p>".to_owned(),
        outline: vec![heading(1, "Größe"), heading(6, "")],
        uses: Vec::new(),
    };
    for from in [None, Some(Timestamp::MIN), Some(Timestamp::MAX)] {
        let stored = StoredContent {
            content: content.clone(),
            from,
        };
        let record = encode_content(&stored);
        assert_eq!(decode_content(&record), Ok(stored));
        let cut = (0..record.len()).map(|end| record.get(..end).unwrap().to_vec());
        let longer = [record.as_slice(), &[0]].concat();
        // Another version, and another mark of the moment.
        let changed = [0, 1].map(|at| {
            let mut changed = record.clone();
            *changed.get_mut(at).unwrap() = 9;
            changed
        });
        for wrong in cut.chain([longer]).chain(changed) {
            let found = decode_content(&wrong);
            assert!(
                matches!(found, Err(IndexError::Damaged { .. })),
                "{wrong:?}: {found:?}"
            );
        }
    }
}

/// No page of a listing has no items.
#[test]
fn a_build_record_without_items_on_a_page_is_damaged() {
    let mut build = addressed_build();
    let record = encode_build(&build);
    build.permalinks.per_page = domain::address::PerPage::new(99).unwrap();
    let other = encode_build(&build);
    let differing: Vec<usize> = (0..record.len())
        .filter(|at| record.get(*at) != other.get(*at))
        .collect();
    assert_eq!(differing.len(), 1);
    let mut changed = record;
    *changed.get_mut(differing[0]).unwrap() = 0;
    assert!(matches!(
        decode_build(&changed),
        Err(IndexError::Damaged { .. })
    ));
}

/// What an item shows of components: one with an inside, in which another is, and values of every type.
#[expect(clippy::unwrap_used, reason = "a failure fails the test")]
fn with_components() -> application::index::StoredContent {
    use domain::component::ComponentTag;
    use domain::html::{KeptUse, RenderedContent};
    use domain::template::{Decimal, Value};
    let tag = |tag| ComponentTag::parse(tag).unwrap();
    let outer = KeptUse {
        tag: tag("acme-shop-notice"),
        values: [
            ("kind", Value::text("größer")),
            ("open", Value::Bool(true)),
            ("time", Value::Integer(-5)),
            ("weight", Value::Decimal(Decimal::new(1.5).unwrap())),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .into(),
        whole: 3..23,
        inside: Some(8..17),
    };
    let inner = KeptUse {
        tag: tag("acme-shop-key"),
        values: std::collections::BTreeMap::new(),
        whole: 9..12,
        inside: None,
    };
    application::index::StoredContent {
        content: RenderedContent {
            html: "<p><div><b>x</b>y</div></p>".to_owned(),
            outline: Vec::new(),
            uses: vec![outer, inner],
        },
        from: None,
    }
}

#[test]
fn stored_components_round_trip_and_are_damaged_when_cut_or_out_of_place() {
    use application::index::{decode_content, encode_content};
    let stored = with_components();
    let record = encode_content(&stored);
    assert_eq!(decode_content(&record), Ok(stored.clone()));
    let damaged = |record: &[u8]| matches!(decode_content(record), Err(IndexError::Damaged { .. }));
    for end in 0..record.len() {
        assert!(damaged(record.get(..end).unwrap()), "{end}");
    }
    // Whatever a byte is changed to, what is read is damaged, or has every component in its place.
    for at in 0..record.len() {
        for byte in [0, 1, 2, 5, 0x41, 0x7f, 0xff] {
            let mut changed = record.clone();
            *changed.get_mut(at).unwrap() = byte;
            match decode_content(&changed) {
                Ok(read) => assert!(read.content.is_whole(), "{at} = {byte}: {read:?}"),
                Err(error) => assert!(matches!(error, IndexError::Damaged { .. }), "{error:?}"),
            }
        }
    }
    for (old, new) in [
        ("acme-shop-key", "acme shop key"),
        ("acme-shop-key", "ACME-shop-key"),
        ("open", "kind"),
    ] {
        assert!(damaged(&with_text(&record, old, new)), "{old} → {new}");
    }
    // A number that is none.
    let number = with_bytes(&record, &1.5_f64.to_le_bytes(), &f64::NAN.to_le_bytes());
    assert!(damaged(&number));
    // Places outside of the content, within a character, or outside of the component around it.
    let (start, end) = (9, 12);
    for (whole, inside) in [
        (9..99, None),
        (end..start, None),
        (9..12, Some(9..13)),
        (18..20, None),
        (2..4, None),
    ] {
        let mut wrong = stored.clone();
        let one = wrong.content.uses.get_mut(1).unwrap();
        (one.whole, one.inside) = (whole, inside);
        assert!(damaged(&encode_content(&wrong)), "{wrong:?}");
    }
    let mut within = stored;
    within.content.html = within.content.html.replace("<b", "é");
    assert!(damaged(&encode_content(&within)));
}

/// Whether `bytes` are read by `decode`, and are damaged when one is missing or more, or of another version.
fn is_read_only_whole<T>(bytes: &[u8], decode: impl Fn(&[u8]) -> Result<T, IndexError>) -> bool {
    let is_damaged = |bytes: &[u8]| matches!(decode(bytes), Err(IndexError::Damaged { .. }));
    let more = [bytes, b"x"].concat();
    let other = [&[0], bytes.get(1..).unwrap_or_default()].concat();
    decode(bytes).is_ok()
        && (0..bytes.len()).all(|length| bytes.get(..length).is_some_and(is_damaged))
        && is_damaged(&more)
        && is_damaged(&other)
}

#[test]
fn the_records_of_a_sitemap_are_damaged_unless_they_are_whole() {
    let file = encode_sitemap_file(&StoredFile {
        tag: Fingerprint::of(b"<urlset/>"),
        length: 9,
    });
    assert!(is_read_only_whole(&file, decode_sitemap_file));
    let extension = ExtensionId::parse("acme/seo").unwrap();
    let made = Made {
        key: Fingerprint::of(b"a site"),
        at: Timestamp::UNIX_EPOCH,
        until: Some(Timestamp::UNIX_EPOCH),
        entries: 3,
        without: vec![(extension, "it took too long".to_owned())],
    };
    let record = encode_made(&made);
    assert_eq!(decode_made(&record), Ok(made));
    assert!(is_read_only_whole(&record, decode_made));
    let other = with_text(&record, "acme/seo", "acme-seo");
    assert!(matches!(
        decode_made(&other),
        Err(IndexError::Damaged { .. })
    ));
}

#[test]
fn the_state_of_each_record_round_trips_and_is_damaged_unless_it_is_whole() {
    use application::index::{
        ItemState, RecordName, RecordState, Used, decode_state, encode_state,
    };
    use domain::address::Target;
    use domain::content::PatternName;

    let id = sample_custom_items().first().unwrap().item.id();
    let pattern = PatternName::new("note").unwrap();
    let key = address(&["Docs", "größe"]).key();
    let item = ItemState {
        facts: Fingerprint::of(b"facts"),
        shown: Fingerprint::of(b"shown"),
        mistakes: 2,
        used: Used {
            missing: 3,
            sources: ["photos", "videos"]
                .map(|name| LibraryName::new(name).unwrap())
                .into(),
        },
    };
    let read = |record: &[u8]| decode_state(record, &types());
    let damaged = |record: &[u8]| matches!(read(record), Err(IndexError::Damaged { .. }));
    for name in [
        RecordName::Item(id.clone()),
        RecordName::Pattern(pattern),
        RecordName::Term(term_id("category", "tea/green")),
        RecordName::Address(key.clone()),
        RecordName::Redirect(key),
        RecordName::Former(Target::Item(id)),
        RecordName::Former(Target::Listing(ContentKind::Post)),
    ] {
        for item in [None, Some(item.clone())] {
            let stored = Fingerprint::of(b"stored");
            let state = RecordState { stored, item };
            let record = encode_state(&name, &state);
            assert_eq!(read(&record), Ok((name.clone(), state)));
            assert!(is_read_only_whole(&record, read), "{name:?}");
            // Another sort of record.
            let mut other = record.clone();
            *other.get_mut(1).unwrap() = 99;
            assert!(damaged(&other), "{name:?}");
        }
    }
    // A name that no pattern has.
    let name = RecordName::Pattern(PatternName::new("note").unwrap());
    let stored = Fingerprint::of(b"stored");
    let record = encode_state(
        &name,
        &RecordState {
            stored,
            item: Some(item),
        },
    );
    assert!(damaged(&with_text(&record, "note", "NO/E")));
}

#[test]
fn former_addresses_round_trip_and_are_damaged_unless_they_are_whole() {
    use application::index::{FormerAddress, decode_former, encode_former};
    use domain::address::Target;

    let left = |name: &str, place| FormerAddress {
        address: address(&["Größe", name]),
        place,
        since: CommitId::from_bytes([7; 20]),
    };
    let target = Target::Item(sample_custom_items().first().unwrap().item.id());
    for former in [
        vec![],
        vec![left("one", 0)],
        vec![left("b", u64::MAX), left("a", 2)],
    ] {
        let record = encode_former(&target, &former);
        let read = |record: &[u8]| decode_former(record, &types());
        assert_eq!(read(&record), Ok((target.clone(), former)));
        assert!(is_read_only_whole(&record, read));
    }
    let record = encode_former(&target, &[left("one", 0)]);
    let other = with_text(&record, &"07".repeat(20), &"0-".repeat(20));
    let read = decode_former(&other, &types());
    assert!(matches!(read, Err(IndexError::Damaged { .. })), "{read:?}");
}
