//! An index of the same content holds the same keys and lists, and finds the same by words with the same
//! scores, on every platform and for every order in which it was given (specs/030-site-search FR-014). CI runs this test on Linux, macOS, and
//! Windows.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_index::SiteIndex;
use std::fmt::Write as _;

use application::index::{
    Among, ContentIndex, IndexRebuild, IndexStore, IndexedItem, IndexedTerm, Search,
};
use domain::configuration::Fingerprint;
use domain::search::{ItemWords, Vocabulary};
use jiff::Timestamp;
use tantivy::Index;
use testkit::random_searches::{language, terms, words};
use testkit::resolution::generated_site;

/// The checksum of the index of [`site`]. It changes with what an index holds, and then
/// `INDEX_SCHEMA_VERSION` changes too.
const EXPECTED: &str = "sha256:4bd4c76278f45af0f8e4acad5efb3a8e8ac09270f41294c07fc880b8167628ba";

/// The checksum of what 2,000 searches find there. It changes with the words of items, the rules of a
/// language, and the order of results.
const EXPECTED_SEARCHES: &str =
    "sha256:8669379f603afd0cdcaf09601b6ea8ef03613234863cc8cc61be7bdabfc79d1c";

/// The checksum of what 2,000 random searches find in the index of `store`, with their scores.
fn searched(store: &SiteIndex) -> String {
    let index = store.open().unwrap();
    let kinds: Vec<_> = index.build().types.kinds().collect();
    let language = language();
    let (mut state, mut found, mut some) = (30, String::new(), 0);
    for n in 0..2_000 {
        let terms = terms(&mut state, language.as_ref());
        let search = Search {
            terms: &terms,
            kinds: &kinds,
            among: Among::All,
            by_date: n % 5 == 0,
        };
        let matches = index.search(Timestamp::MAX, &search, 0, 10).unwrap();
        some += u32::from(matches.total > 0);
        writeln!(found, "{}", matches.total).unwrap();
        for (id, score) in matches.items {
            writeln!(found, "{} {}", id.path(), score.get()).unwrap();
        }
    }
    assert!((500..2_000).contains(&some), "{some}");
    Fingerprint::of(found.as_bytes()).to_string()
}

/// The checksum of every key of every field, in order, of the index that `items`, each with its words,
/// and `terms` give, and that of [`searched`].
fn checksum(
    build: &application::index::IndexBuild,
    items: &[(IndexedItem, ItemWords)],
    terms: &[IndexedTerm],
) -> (String, String) {
    let scratch = tempfile::tempdir().unwrap();
    let store = SiteIndex::new(scratch.path().to_path_buf());
    let mut rebuild = store.rebuild(&build.types).unwrap();
    for (item, words) in items {
        rebuild.put(item, Some(words)).unwrap();
    }
    for term in terms {
        rebuild.put_term(term).unwrap();
    }
    rebuild.commit(build).unwrap();
    let index = Index::open_in_dir(scratch.path()).unwrap();
    let searcher = index.reader().unwrap().searcher();
    assert_eq!(searcher.segment_readers().len(), 1);
    let segment = searcher.segment_readers().first().unwrap();
    let mut held = Vec::new();
    for (field, entry) in index.schema().fields() {
        held.extend_from_slice(entry.name().as_bytes());
        if entry.is_indexed() {
            let list = segment.inverted_index(field).unwrap();
            let mut keys = list.terms().stream().unwrap();
            while keys.advance() {
                held.extend_from_slice(&u32::try_from(keys.key().len()).unwrap().to_be_bytes());
                held.extend_from_slice(keys.key());
                held.extend_from_slice(&keys.value().doc_freq.to_be_bytes());
            }
        }
    }
    (Fingerprint::of(&held).to_string(), searched(&store))
}

#[test]
fn the_same_content_gives_the_same_index() {
    let posts: Vec<_> = (0..200_u8)
        .map(|n| (n % 4, i16::from(n) - 100, n % 7 == 0, n.wrapping_mul(37)))
        .collect();
    let (_, permalinks) = testkit::content::sample_permalinks().swap_remove(0);
    let (build, items, mut terms) = generated_site(permalinks, &posts);
    let (language, mut state) = (language(), 3);
    let mut vocabulary = Vocabulary::new(language.as_ref());
    let mut items: Vec<_> = items
        .into_iter()
        .map(|item| (item, words(&mut state, &mut vocabulary)))
        .collect();
    let expected = (EXPECTED.to_owned(), EXPECTED_SEARCHES.to_owned());
    assert_eq!(checksum(&build, &items, &terms), expected);
    items.reverse();
    terms.reverse();
    assert_eq!(checksum(&build, &items, &terms), expected);
    let middle = items.len() / 3;
    items.rotate_left(middle);
    let (even, odd): (Vec<_>, Vec<_>) = items
        .into_iter()
        .enumerate()
        .partition(|(at, _)| at % 2 == 0);
    let mixed: Vec<_> = odd.into_iter().chain(even).map(|(_, item)| item).collect();
    assert_eq!(checksum(&build, &mixed, &terms), expected);
}
