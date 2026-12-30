//! Archives and filters of terms with more items than one row of the archive table holds, which
//! the conformance suite's sites never have, answered as the in-memory index answers them.

use adapter_index::SiteIndex;
use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, IndexedTerm,
};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, Details, Page, Slug, TermId,
};
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};
use testkit::content::{
    generated_indexed_items, indexed_terms, sample_indexed_items, sample_taxonomies, sample_types,
};
use testkit::fakes::FakeIndexStore;

/// 600 posts of every status, many visible from one instant, in every combination of the sample
/// terms.
fn posts() -> Vec<IndexedItem> {
    let posts: Vec<(u8, i16, bool, u8)> = (0_u16..600)
        .map(|at| {
            let [bits, _] = at.wrapping_mul(37).to_le_bytes();
            let hours = i16::try_from(at * 7 % 96).unwrap_or(0) - 48;
            (if at % 5 < 3 { 2 } else { bits }, hours, at % 11 == 0, bits)
        })
        .collect();
    generated_indexed_items(&posts)
}

/// 200 pages, each holding the terms of a generated post.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn pages(posts: &[IndexedItem]) -> Vec<IndexedItem> {
    let samples = sample_indexed_items();
    let sample = samples
        .iter()
        .find(|item| matches!(item.item, ContentItem::Page(_)))
        .unwrap();
    posts
        .iter()
        .filter(|post| !post.terms.is_empty())
        .take(200)
        .enumerate()
        .map(|(at, post)| {
            let name = format!("many-{at}");
            let details = Details {
                slug: Slug::new(name.clone()).unwrap(),
                ..sample.item.details().clone()
            };
            let path = ContentPath::new(&name).unwrap();
            let page = Page::new(ContentKind::Page, path, details, None).unwrap();
            IndexedItem::new(ContentItem::Page(page), String::new()).with_terms(post.terms.clone())
        })
        .collect()
}

/// `store` holding `items` and `terms`, opened.
fn built<S: IndexStore>(
    store: &S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> Result<S::Index, IndexError> {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([3; 20]),
        zone: TimeZoneName::utc(),
        posts: 0,
        pages: 0,
        taxonomies: sample_taxonomies(),
        types: sample_types(),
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
    };
    let mut rebuild = store.rebuild(&build.types)?;
    items.iter().try_for_each(|item| rebuild.put(item, None))?;
    terms.iter().try_for_each(|term| rebuild.put_term(term))?;
    rebuild.commit(&build)?;
    store.open()
}

type Answer = Result<Vec<ContentId>, IndexError>;

/// Every page of the archive of each term, and of each filter by it and another, at `moment`.
fn answers(index: &impl ContentIndex, terms: &[IndexedTerm], moment: Timestamp) -> Vec<Answer> {
    let ids: Vec<&TermId> = terms.iter().map(|term| term.term.id()).collect();
    let windows = [
        (0, 20),
        (0, 1_000),
        (63, 2),
        (64, 64),
        (100, 100),
        (1_000, 20),
    ];
    let mut answers = Vec::new();
    for term in &ids {
        for (offset, limit) in windows {
            for kind in [ContentKind::Post, ContentKind::Page] {
                answers.push(index.term_items(moment, term, kind, offset, limit));
            }
            for other in &ids {
                let both = [(*term).clone(), (*other).clone()];
                answers.push(index.filtered(moment, ContentKind::Post, &both, offset, limit));
            }
        }
    }
    answers
}

#[test]
fn long_archives_are_answered_as_the_model_answers_them() {
    let posts = posts();
    let items = [pages(&posts), posts].concat();
    let terms = indexed_terms(&items);
    let scratch = tempfile::tempdir().unwrap();
    let store = SiteIndex::new(scratch.path().to_path_buf());
    let index = built(&store, &items, &terms).unwrap();
    let model = built(&FakeIndexStore::default(), &items, &terms).unwrap();
    let base = Timestamp::from_second(1_780_272_000).unwrap();
    let mut longest = 0;
    // Before every post, between them, at an instant several share, and after them all.
    for hours in [-100, -47, -20, 0, 30, 100] {
        let moment = base + SignedDuration::from_hours(hours);
        let expected = answers(&model, &terms, moment);
        assert_eq!(answers(&index, &terms, moment), expected, "{moment}");
        longest = expected
            .iter()
            .flatten()
            .map(Vec::len)
            .fold(longest, usize::max);
    }
    assert!(longest > 128, "no archive is longer than two rows");
}
