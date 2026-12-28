//! The check of changed content against the check of all of it (specs/039-live-content-updates research R1).

use std::collections::{BTreeMap, BTreeSet};

use domain::content::{ContentId, ContentItem};

use crate::media_site::{Site, front};

/// The files of a site, by their paths.
type Files = BTreeMap<&'static str, String>;

/// A term file with the term `path`.
fn term(path: &str) -> String {
    format!("[[terms]]\npath = \"{path}\"\nname = \"N\"\n")
}

/// A valid site in which much depends on something else.
fn before() -> Files {
    BTreeMap::from([
        ("content/pages/about.md", front("", "Us.\n")),
        (
            "content/pages/team.md",
            front("parent = \"about\"", "[us](about.md)\n"),
        ),
        ("content/pages/ana.md", front("parent = \"team\"", "Ana.\n")),
        (
            "content/posts/one.md",
            front("slug = \"one\"\ncategories = [\"tea\"]", "[two](two.md)\n"),
        ),
        ("content/posts/two.md", front("slug = \"two\"", "Two.\n")),
        (
            "content/posts/shown.md",
            front(
                "featured_image = { file = \"cup.png\", alt = \"A cup\" }",
                "<use-pattern name=\"note\" />\n",
            ),
        ),
        (
            "content/posts/file.md",
            front("", "[plan](../../media/plan.pdf)\n"),
        ),
        (
            "content/patterns/note.md",
            "[two](../posts/two.md)\n".to_owned(),
        ),
        (
            "content/patterns/unused.md",
            "[one](../posts/one.md)\n".to_owned(),
        ),
        ("content/taxonomies/categories.toml", term("tea")),
        ("media/cup.png", "a cup".to_owned()),
        ("media/plan.pdf", "a plan".to_owned()),
    ])
}

fn site(files: &Files) -> Site {
    let files: Vec<(&str, &str)> = { files.iter() }
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    Site::new(&files)
}

/// The items of `site`, which is valid.
fn items(site: &Site) -> BTreeMap<ContentId, ContentItem> {
    let checked = site.check();
    assert_eq!(checked.invalid, None);
    { checked.set.items() }
        .map(|item| (item.id(), item.clone()))
        .collect()
}

/// Checks the site after `changes`, an empty text for a file that goes, both ways: without the files of the items
/// that did not change, but for the `asking` ones, whose texts name something that goes; and whole. Both find the
/// same. Gives the items read, and whether the content is valid.
fn changed(changes: &[(&'static str, &str)], asking: &[&str]) -> (BTreeSet<String>, bool) {
    let mut files = before();
    let mut known = items(&site(&files));
    for (path, text) in changes {
        if text.is_empty() {
            files.remove(path);
        } else {
            files.insert(path, (*text).to_owned());
        }
    }
    let named = changes
        .iter()
        .map(|(path, _)| *path)
        .chain(asking.iter().copied());
    let named: BTreeSet<&str> = named.collect();
    known.retain(|id, _| !named.contains(id.to_string().as_str()));
    let whole = site(&files).check();
    let partial = site(&files);
    let part = partial.check_knowing(&known);
    assert_eq!(part.invalid, whole.invalid, "{changes:?}");
    assert_eq!(part.set, whole.set, "{changes:?}");
    assert_eq!(part.terms, whole.terms, "{changes:?}");
    assert_eq!(part.files, whole.files, "{changes:?}");
    assert_eq!(part.patterns, whole.patterns, "{changes:?}");
    // Those are few, and always read.
    let mut read = partial.contents_read();
    let few = [
        "patterns/note.md",
        "patterns/unused.md",
        "taxonomies/categories.toml",
    ];
    for few in few {
        assert!(read.remove(few) || !files.contains_key(format!("content/{few}").as_str()));
    }
    (read, whole.invalid.is_none())
}

fn names(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn valid_changes_read_only_what_changed() {
    assert_eq!(changed(&[], &[]), (names(&[]), true));
    let two = front("slug = \"zwei\"", "Zwei.\n");
    let changes = [("content/posts/two.md", two.as_str())];
    assert_eq!(changed(&changes, &[]), (names(&["posts/two.md"]), true));
    let page = front("parent = \"ana\"", "New.\n");
    let changes = [("content/pages/new.md", page.as_str())];
    assert_eq!(changed(&changes, &[]), (names(&["pages/new.md"]), true));
    let changes = [("content/pages/ana.md", ""), ("media/cup.png", "another")];
    assert_eq!(changed(&changes, &[]), (names(&[]), true));
    let changes = [("content/patterns/note.md", "Other.\n")];
    assert_eq!(changed(&changes, &[]), (names(&[]), true));
}

#[test]
fn what_named_something_that_goes_has_its_problem() {
    // Both the post and the pattern, which no item needs to show, link to it.
    let gone = [("content/posts/two.md", "")];
    let asking = ["content/posts/one.md"];
    assert_eq!(changed(&gone, &asking), (names(&["posts/one.md"]), false));
    let gone = [("content/posts/one.md", "")];
    assert_eq!(changed(&gone, &[]), (names(&[]), false));
    let gone = [("media/cup.png", ""), ("media/plan.pdf", "")];
    let asking = ["content/posts/shown.md", "content/posts/file.md"];
    let read = names(&["posts/file.md", "posts/shown.md"]);
    assert_eq!(changed(&gone, &asking), (read, false));
}

#[test]
fn a_file_that_did_not_change_is_read_when_a_problem_is_about_it() {
    // The parent of `team` is gone, and its link too.
    let gone = [("content/pages/about.md", "")];
    let asking = ["content/pages/team.md"];
    let (read, is_valid) = changed(&gone, &asking);
    assert!(read.contains("pages/team.md") && !is_valid);
    // The parent of `ana`, which nothing links to.
    let gone = [("content/pages/team.md", "")];
    assert_eq!(changed(&gone, &[]), (names(&["pages/ana.md"]), false));
    // A loop goes through pages that did not change.
    let about = front("parent = \"ana\"", "Us.\n");
    let looped = [("content/pages/about.md", about.as_str())];
    let (read, is_valid) = changed(&looped, &[]);
    assert!(read.len() > 1 && !is_valid, "{read:?}");
    // The term of a post is gone.
    let coffee = term("coffee");
    let terms = [("content/taxonomies/categories.toml", coffee.as_str())];
    assert_eq!(changed(&terms, &[]), (names(&["posts/one.md"]), false));
    // One address for two, of which the first or the last did not change.
    for (path, slug) in [("content/posts/a.md", "two"), ("content/posts/z.md", "one")] {
        let taken = front(&format!("slug = \"{slug}\""), "Taken.\n");
        let (read, is_valid) = changed(&[(path, taken.as_str())], &[]);
        assert!(!is_valid, "{read:?}");
    }
}

#[test]
fn a_file_that_cannot_be_an_item_is_found_as_ever() {
    let changes = [
        ("content/posts/two.md", "no front matter"),
        ("content/posts/two.txt", "a text"),
    ];
    assert_eq!(changed(&changes, &[]), (names(&["posts/two.md"]), false));
    // Bad patterns are found too, and known items without a file are passed over.
    let changes = [("content/patterns/note.md", "[gone](gone.md)\n")];
    assert_eq!(changed(&changes, &[]), (names(&[]), false));
}
