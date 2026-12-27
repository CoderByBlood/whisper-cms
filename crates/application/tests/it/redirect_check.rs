//! Contract tests of `redirect-hides-content`: a declared redirect from the address of an item, a
//! term's archive, or a listing (specs/015-redirects research R6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use crate::term_files::{named, terms, with_term_files};

use application::content::{
    ContentFile, FrontMatterFormat, SiteRules, check_content, write_content_file,
};
use application::index::{IndexBuild, IndexedItem};
use domain::address::{Address, Permalinks};
use domain::content::ContentKind;
use domain::redirect::{Declared, Destination, Redirects};
use testkit::content::sample_base;
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMetrics};
use testkit::resolution::generated_site;

/// The sample site's posts, one of every status, and its pages.
fn posts_and_pages() -> (IndexBuild, Vec<IndexedItem>) {
    let posts = [
        (0, 1, false, 0),
        (1, 2, false, 0),
        (2, 3, false, 0),
        (3, 4, false, 0),
    ];
    let (build, items, _) = generated_site(Permalinks::default(), &posts);
    let items = items
        .into_iter()
        .filter(|indexed| !matches!(indexed.item.kind(), ContentKind::Custom(_)))
        .collect();
    (build, items)
}

/// The problems of the sample site with a redirect from each of `sources`, covering everything
/// below when the flag is set: each as (setting, message).
fn problems<S: AsRef<str>>(sources: &[(&[S], bool)]) -> Vec<(String, String)> {
    let front_matter = FakeFrontMatter::default();
    let repository = Path::new(crate::support::abs("/site/repository"));
    let (build, items) = posts_and_pages();
    let files = items.iter().map(|indexed| &indexed.item).fold(
        FakeContentFiles::default(),
        |files, item| {
            let file = ContentFile {
                format: FrontMatterFormat::Yaml,
                item: item.clone(),
                body: "Body\n".to_owned(),
            };
            let path = format!("content/{}/{}.md", item.kind().folder(), item.path());
            files.with_file(
                &repository.join(path),
                write_content_file(&front_matter, &file),
            )
        },
    );
    let tags = terms(vec![named(2, "release", "Release")]);
    let files = with_term_files(files, &front_matter, vec![("tags.toml", tags)]);
    let declared = sources
        .iter()
        .map(|(from, below)| {
            Declared::new(
                Address::new(from.iter().map(AsRef::as_ref)).unwrap(),
                Destination::Elsewhere("https://other.example/".to_owned()),
                true,
                *below,
            )
            .unwrap()
        })
        .collect();
    let checked = check_content(
        &files,
        application::content::Formats {
            front_matter: &front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository,
        SiteRules {
            zone: &build.zone,
            taxonomies: &build.taxonomies,
            types: &build.types,
            permalinks: &build.permalinks,
            redirects: &Redirects::new(true, declared).unwrap(),
            base: sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    );
    checked
        .invalid
        .into_iter()
        .flat_map(|invalid| invalid.files)
        .filter(|(file, _)| file == &repository.join("site.toml"))
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .filter(|problem| problem.code.as_str() == "redirect-hides-content")
        .map(|problem| {
            assert!(problem.help.is_some());
            (problem.setting.unwrap(), problem.message)
        })
        .collect()
}

#[test]
fn a_redirect_from_what_has_the_address_is_reported_at_its_entry() {
    let found = problems(&[
        (&["elsewhere"], false),
        (&["About"], false),
        (&["RECIPES"], false),
        (&["tag", "release"][..], false),
        (&["Search"], false),
        (&["search", "old"], false),
        (&["author", "ana"], false),
        (&["feed"], false),
        (&["recipes", "Feed", "atom"], false),
        (&["tag", "release", "feed", "rss2"], false),
        (&["author", "ana", "feed"], false),
        (&["about", "feed"], false),
        (&["tag", "gone", "feed"], false),
        (&["author", "nobody", "feed"], false),
    ]);
    let expected = [
        (1, "`/About/` is the address of `content/pages/about.md`"),
        (2, "`/RECIPES/` is the listing of `recipes`"),
        (3, "`/tag/release/` is the archive of the tag `release`"),
        (4, "`/Search/` is the search page (`search.base`)"),
        (5, "`/search/old/` is below the search page (`search.base`)"),
        (7, "`/feed/` is a feed of the listing of `posts` (`feeds.base`)"),
        (
            8,
            "`/recipes/Feed/atom/` is a feed of the listing of `recipes` (`feeds.base`)",
        ),
        (
            9,
            "`/tag/release/feed/rss2/` is a feed of the archive of the tag `release` (`feeds.base`)",
        ),
        (
            10,
            "`/author/ana/feed/` is a feed of the author `ana` (`feeds.base`)",
        ),
    ]
    .map(|(place, message)| (format!("redirects[{place}].from"), message.to_owned()));
    assert_eq!(found, expected);
}

#[test]
fn every_item_with_an_address_counts_hidden_or_not() {
    let (_, items) = posts_and_pages();
    let with_address: Vec<_> = items
        .iter()
        .filter_map(|item| item.address.as_ref().map(|address| (item, address)))
        .collect();
    assert!(
        with_address
            .iter()
            .any(|(item, _)| item.visible_from.instant().is_none())
    );
    let sources: Vec<(&[String], bool)> = with_address
        .iter()
        .map(|(_, address)| (address.segments(), false))
        .collect();
    assert_eq!(problems(&sources).len(), sources.len());
}

#[test]
fn a_redirect_of_everything_below_may_lie_above_content() {
    assert_eq!(problems(&[(&["2026"], true)]), []);
}
