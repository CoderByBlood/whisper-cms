//! Contract tests of the search of a site: its pages, the kinds that it leaves out, its places, and each
//! error (specs/030-site-search contracts/library-api.md, research R10).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Barrier;
use std::sync::atomic::Ordering;
use std::thread::{self, ScopedJoinHandle};
use std::time::Duration;

use application::extensions::NoticeCode;
use application::index::Among;
use application::places::{CostlyPlaces, Places as _};
use application::search::{SearchError, SearchPage, SearchQuestion, review_language, search};
use application::serving::{Answer, AnswerError, Searching};
use application::visibility::Visitors;
use domain::address::PageNumber;
use domain::content::ContentKind;
use domain::search::{SearchTerms, Typed};
use testkit::fakes::FakeMetrics;
use testkit::fakes::FakePlaces;

use crate::history::{SITE, published};
use crate::nth::Nth;
use crate::served::{Served, ask};
use crate::themed::{now, post, site_with};

/// Twelve posts about boats, the newest last, one that has a boat in its title, a page, and a draft.
fn boats() -> Served {
    boats_on("")
}

/// The same, on a site with more `settings`.
fn boats_on(settings: &str) -> Served {
    let mut files: Vec<(String, String)> = (1..=12)
        .map(|day| {
            let path = format!("content/posts/b{day:02}.md");
            (path, post(&format!("Day {day}"), day, "", "One boat\n"))
        })
        .collect();
    files.push(("content/posts/a.md".to_owned(), post("Boat", 1, "", "x\n")));
    files.push((
        "content/pages/about.md".to_owned(),
        published("", "A boat\n"),
    ));
    let draft = post("Boat", 20, "", "boat\n").replace("published", "draft");
    files.push(("content/posts/draft.md".to_owned(), draft));
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    site_with(SITE, settings, &files)
}

/// What `served` finds for `typed` with `places` on page `page` of five.
fn page(
    served: &Served,
    typed: &str,
    page: u32,
    places: &FakePlaces,
) -> Result<SearchPage, SearchError> {
    let question = SearchQuestion {
        terms: &SearchTerms::read(&Typed::new(typed), None),
        kinds: &[ContentKind::Post, ContentKind::Page],
        among: Among::All,
        by_date: false,
        page: PageNumber::parse(&page.to_string()).unwrap(),
        size: 5,
        hurried: false,
    };
    let visitors = Visitors::new(&served.index, now());
    search(&visitors, &question, places.turn(), &FakeMetrics::default())
}

/// A place that nobody waits for.
fn one() -> FakePlaces {
    FakePlaces::one()
}

#[test]
fn the_pages_of_a_search_have_every_result_once_the_best_first() {
    let served = boats();
    let pages: Vec<SearchPage> = (1..=4)
        .map(|n| page(&served, "boat", n, &one()).unwrap())
        .collect();
    assert!(pages.iter().all(|page| (page.total, page.pages) == (14, 3)));
    let sizes: Vec<usize> = pages.iter().map(|page| page.items.len()).collect();
    assert_eq!(sizes, [5, 5, 4, 0]);
    let all: Vec<_> = pages.iter().flat_map(|page| &page.items).collect();
    assert_eq!(all[0].0.path().as_str(), "a");
    // The page is shorter than the posts, which are all equal: then the newest is first.
    assert_eq!(all[1].0.path().as_str(), "about");
    assert_eq!(all[2].0.path().as_str(), "b12");
    assert!(all.windows(2).all(|two| two[0].1 >= two[1].1));
    let mut ids: Vec<String> = all.iter().map(|(id, _)| id.path().to_string()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 14);
    assert!(!ids.iter().any(|id| id.contains("draft")));
}

#[test]
fn nothing_is_found_for_no_words_and_for_words_that_nothing_has() {
    let served = boats();
    for typed in ["", " - ", "-boat", "plane"] {
        assert_eq!(
            page(&served, typed, 1, &one()),
            Ok(SearchPage::default()),
            "{typed:?}"
        );
    }
}

#[test]
fn half_of_the_processors_search_and_at_least_one() {
    for (processors, running) in [(1, 1), (2, 1), (3, 1), (16, 8), (64, 8)] {
        let places = CostlyPlaces::new(NonZeroUsize::new(processors).unwrap());
        let expected = CostlyPlaces {
            running,
            waiting: CostlyPlaces::WAITING,
            patience: CostlyPlaces::PATIENCE,
        };
        assert_eq!(places, expected);
    }
}

/// The site, whose searches wait at two gates.
fn gated() -> Served {
    let mut served = boats();
    served.index.gates = Some([Barrier::new(2), Barrier::new(2)]);
    served
}

#[test]
fn a_search_waits_for_a_place_while_not_too_many_do() {
    let (served, places) = (gated(), FakePlaces::new(1, 1, Duration::from_mins(5)));
    let [entered, leave] = served.index.gates.as_ref().unwrap();
    thread::scope(|scope| {
        let first = scope.spawn(|| page(&served, "boat", 1, &places));
        entered.wait();
        assert_eq!(places.busy(), (1, 0));
        let second = scope.spawn(|| page(&served, "boat", 1, &places));
        while places.busy() != (1, 1) {
            thread::yield_now();
        }
        assert_eq!(page(&served, "boat", 1, &places), Err(SearchError::Busy));
        // Without words, no place is needed.
        assert_eq!(page(&served, "", 1, &places), Ok(SearchPage::default()));
        leave.wait();
        assert_eq!(first.join().unwrap().unwrap().total, 14);
        entered.wait();
        assert_eq!(places.busy(), (1, 0));
        leave.wait();
        assert_eq!(second.join().unwrap().unwrap().total, 14);
    });
    assert_eq!(places.busy(), (0, 0));
}

#[test]
fn places_are_given_in_the_order_in_which_searches_came() {
    let (served, places) = (gated(), FakePlaces::new(1, 3, Duration::from_mins(5)));
    let [entered, leave] = served.index.gates.as_ref().unwrap();
    thread::scope(|scope| {
        let mut searches = Vec::new();
        for waiting in 0..4 {
            searches.push(scope.spawn(|| page(&served, "boat", 1, &places)));
            if waiting == 0 {
                entered.wait();
            }
            while places.busy() != (1, waiting) {
                thread::yield_now();
            }
        }
        for (at, waiting) in [2, 1, 0].into_iter().enumerate() {
            leave.wait();
            // The place is never free in between, so nobody who comes now can take it.
            assert_eq!(places.busy().0, 1);
            entered.wait();
            assert_eq!(places.busy(), (1, waiting));
            while !searches.iter().skip(at).any(ScopedJoinHandle::is_finished) {
                thread::yield_now();
            }
            assert!(searches[at].is_finished(), "search {at} was overtaken");
        }
        leave.wait();
    });
    assert_eq!(places.busy(), (0, 0));
}

#[test]
fn a_search_gives_up_waiting() {
    let (served, places) = (gated(), FakePlaces::new(1, 1, Duration::ZERO));
    let [entered, leave] = served.index.gates.as_ref().unwrap();
    thread::scope(|scope| {
        let first = scope.spawn(|| page(&served, "boat", 1, &places));
        entered.wait();
        assert_eq!(page(&served, "boat", 1, &places), Err(SearchError::Busy));
        assert_eq!(places.busy(), (1, 0));
        leave.wait();
        assert!(first.join().unwrap().is_ok());
    });
}

#[test]
fn a_damaged_index_is_an_error_and_its_place_is_free_again() {
    let (served, places) = (boats(), one());
    served.index.left.store(0, Ordering::Relaxed);
    let failure = Nth::<()>::failure();
    let error = Err(SearchError::Index(failure.clone()));
    assert_eq!(page(&served, "boat", 1, &places), error);
    assert_eq!(places.busy(), (0, 0));
    let answer = ask(&served, "/search/?q=boat", now());
    assert_eq!(answer, Err(AnswerError::Index(failure)));
}

#[test]
fn a_site_without_a_search_has_none() {
    let served = boats_on("\n[search]\nenabled = false\n");
    assert_eq!(page(&served, "boat", 1, &one()), Err(SearchError::Off));
    let view = served.view(now());
    let searched = view.searched(Some("q=boat"), PageNumber::FIRST);
    assert_eq!(searched, Ok(Searching::NoPage));
    // The address is one like any other, and what a WordPress theme sends is left alone.
    let status = |request: &str| match ask(&served, request, now()).unwrap() {
        Answer::BuiltIn(page) => page.status,
        other => panic!("{request}: {other:?}"),
    };
    assert_eq!(status("/search/?q=boat"), 404);
    assert_eq!(status("/?s=boat"), 200);
}

#[test]
fn the_search_page_leaves_out_kinds_as_the_site_says() {
    let total = |served: &Served| {
        let view = served.view(now());
        let found = view.searched(Some("q=boat"), PageNumber::FIRST).unwrap();
        let Searching::Page(searched) = found else {
            panic!("a page expected: {found:?}");
        };
        searched.found.total
    };
    assert_eq!(total(&boats()), 14);
    assert_eq!(
        total(&boats_on("\n[search]\nleave_out = [\"pages\"]\n")),
        13
    );
}

/// FR-002: the title, the text with the descriptions of its images, the excerpt, the names of its terms and
/// of those above them, and the fields that the site says; and nothing else.
#[test]
fn an_item_is_found_by_everything_that_is_searched_and_by_nothing_else() {
    let terms = "[[terms]]\npath = \"water\"\nname = \"Sailing\"\n\
                 [[terms]]\npath = \"water/rope\"\nname = \"Knots\"\n";
    let fields = "excerpt = \"Shortly\"\ncategories = [\"water/rope\"]\ntags = [\"fresh\"]\n\
                  [fields]\nsubtitle = \"Silver\"\ningredients = [\"lime\", \"rice\"]\nservings = 4\n\
                  notes = \"Unsaid\"";
    let settings = SITE.replace("time_zone", "language = \"en\"\ntime_zone");
    let kinds = "\n[fields.posts.subtitle]\ntype = \"text\"\nsearchable = true\n\
                 [fields.posts.ingredients]\ntype = \"text\"\nlist = true\nsearchable = true\n\
                 [fields.posts.taste]\ntype = \"choice\"\nvalues = [\"bitter\", \"sweet\"]\n\
                 default = \"sweet\"\nsearchable = true\n\
                 [fields.posts.servings]\ntype = \"integer\"\n\
                 [fields.posts.notes]\ntype = \"long_text\"\n";
    let post = post("Heading", 2, fields, "Body ![a *picture*](/media/x.jpg)\n");
    let served = site_with(
        &settings,
        kinds,
        &[
            ("content/taxonomies/categories.toml", terms),
            ("content/posts/file-name.md", &post),
        ],
    );
    let total = |typed: &str| page(&served, typed, 1, &one()).unwrap().total;
    for word in [
        "heading", "body", "picture", "shortly", "sailing", "knots", "fresh", "silver", "lime",
        "rice", "sweet",
    ] {
        assert_eq!(total(word), 1, "{word}");
    }
    for word in [
        "file",
        "ana",
        "2026",
        "4",
        "unsaid",
        "bitter",
        "water",
        "published",
    ] {
        assert_eq!(total(word), 0, "{word}");
    }
}

/// A name above two terms of an item is one of its words once, as one above a single term is.
#[test]
fn a_name_above_two_terms_of_an_item_counts_once() {
    let term = |(path, name)| format!("[[terms]]\npath = \"{path}\"\nname = \"{name}\"\n");
    let terms: String = [
        ("water", "Sailing"),
        ("water/rope", "Knots"),
        ("water/sail", "Canvas"),
        ("one", "Sailing"),
        ("one/two", "Knots"),
        ("one/two/three", "Canvas"),
    ]
    .map(term)
    .concat();
    let two = "categories = [\"water/rope\", \"water/sail\"]";
    let two = post("Heading", 2, two, "Body\n");
    let one = post("Heading", 2, "categories = [\"one/two/three\"]", "Body\n");
    let files = [
        ("content/taxonomies/categories.toml", terms.as_str()),
        ("content/posts/two.md", &two),
        ("content/posts/one.md", &one),
    ];
    let served = site_with(SITE, "", &files);
    for word in ["sailing", "knots", "canvas"] {
        let found = page(&served, word, 1, &self::one()).unwrap().items;
        assert_eq!(found.len(), 2, "{word}");
        assert_eq!(found[0].1, found[1].1, "{word}");
    }
}

/// The notice for the owner of a site, whose search finds words only as they are.
#[test]
fn an_owner_is_told_of_a_search_without_rules() {
    let told = |settings: &str| {
        let site = site_with(&SITE.replace("time_zone", settings), "", &[]).site;
        let notice = review_language(Path::new("site.toml"), &site);
        notice.map(|notice| (notice.code, notice.message))
    };
    let (code, message) = told("time_zone").unwrap();
    assert_eq!(code, NoticeCode::SearchWithoutRules);
    assert!(message.contains("names no language"), "{message}");
    let (_, message) = told("language = \"ja\"\ntime_zone").unwrap();
    assert!(message.contains("`ja`"), "{message}");
    assert_eq!(told("language = \"nb-NO\"\ntime_zone"), None);
}

/// Every read that a search page needs may fail, and then the page does.
#[test]
fn a_search_page_fails_when_any_read_of_the_index_does() {
    let served = boats();
    let failed = (0..100)
        .take_while(|left| {
            served.index.left.store(*left, Ordering::Relaxed);
            let answer = ask(&served, "/search/?q=boat", now());
            answer == Err(AnswerError::Index(Nth::<()>::failure()))
        })
        .count();
    // What is at the address, the search, and what it shows of each result.
    assert!(failed > 5, "{failed}");
    served.index.left.store(usize::MAX, Ordering::Relaxed);
    let answer = ask(&served, "/search/page/9/?q=boat", now()).unwrap();
    assert!(
        matches!(&answer, Answer::BuiltIn(page) if page.status == 404),
        "{answer:?}"
    );
}
