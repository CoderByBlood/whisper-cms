//! The index of a folder that has no history, for the tests of themes (specs/025-theme-runtime
//! research R16).

use std::path::Path;

use application::content::{Formats, SiteRules};
use application::index::{IndexStore as _, RebuildError, Rebuilt, index_files};
use domain::repository::CommitId;
use testkit::fakes::{FakeContentFiles, FakeIndexStore, FakeMarkup, FakeMetrics};

use crate::history::{History, SITE, post, published, settings};

/// Where the site is.
const TOP: &str = "/work/example";

/// The index of `files` in a folder, whose `site.toml` is `site`.
fn indexed(site: &str, files: &[(&str, &str)]) -> (FakeIndexStore, Result<Rebuilt, RebuildError>) {
    let history = History::of(&[files]);
    let folder = files
        .iter()
        .fold(FakeContentFiles::default(), |folder, (path, text)| {
            folder.with_file(&Path::new(TOP).join(path), text.as_bytes())
        });
    let store = FakeIndexStore::default();
    let settings = settings(site);
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let rebuilt = index_files(
        (&folder, Path::new(TOP)),
        &CommitId::from_bytes([0; 20]),
        formats,
        &store,
        &FakeMetrics::default(),
        SiteRules::of(&settings),
    );
    (store, rebuilt)
}

#[test]
fn a_folder_gives_the_index_that_its_first_commit_would() {
    let site = format!(
        "{SITE}[taxonomies.moods]\nname = \"Moods\"\nkinds = [\"posts\"]\n\
         [[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n"
    );
    let files = [
        ("site.toml", site.as_str()),
        ("content/posts/one.md", &post("one", "Hi\n")),
        ("content/pages/about.md", &published("", "Us\n")),
        (
            "content/taxonomies/moods.toml",
            "[[terms]]\npath = \"calm\"\nname = \"Calm\"\n",
        ),
    ];
    let (store, rebuilt) = indexed(&site, &files);
    let (committed, expected) = History::of(&[&files]).index(&site);
    let (build, expected) = (rebuilt.unwrap().build, expected.build);
    assert_eq!(build.commit, CommitId::from_bytes([0; 20]));
    assert_eq!((build.posts, build.pages), (1, 1));
    assert_eq!(build.digest, expected.digest);
    assert_eq!(store.committed_items(), committed.committed_items());
    assert!(store.open().is_ok());
}

#[test]
fn a_folder_with_a_wrong_file_is_refused_with_its_place() {
    let files = [("content/posts/one.md", "no front matter\n")];
    let (store, refused) = indexed(SITE, &files);
    let Err(RebuildError::Invalid(invalid)) = refused else {
        panic!("a wrong file is refused");
    };
    let (file, _) = invalid.files.first().unwrap();
    assert_eq!(*file, Path::new(TOP).join("content/posts/one.md"));
    assert_eq!(store.commits(), 0);
}
