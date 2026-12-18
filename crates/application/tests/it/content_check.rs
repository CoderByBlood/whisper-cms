//! Contract tests of `check_content` with the fakes (FR-001, FR-006, FR-008, FR-010, FR-014,
//! FR-018 to FR-021).

use crate::support;

use std::path::{Path, PathBuf};

use application::configuration::Problem;
use application::content::{
    CheckedContent, ContentFile, FrontMatterFormat, check_content, write_content_file,
};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentItem, ContentPath, ContentStatus, ContentTitle, Dates, Details, Page, Post, Slug,
};
use domain::policy::{IdentityName, PolicySet};
use support::{abs, policy_set};
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMetrics};

fn repository() -> &'static Path {
    Path::new(abs("/site/repository"))
}

fn content(path: &str) -> PathBuf {
    repository().join("content").join(path)
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn details(slug: &str, author: &str) -> Details {
    Details {
        title: ContentTitle::new("T").unwrap(),
        slug: Slug::new(slug).unwrap(),
        status: ContentStatus::Draft,
        author: IdentityName::new(author).unwrap(),
        dates: Dates::default(),
        excerpt: None,
        featured_image: None,
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn post(path: &str, slug: &str, author: &str) -> ContentItem {
    ContentItem::Post(
        Post::new(
            ContentPath::new(path).unwrap(),
            details(slug, author),
            false,
        )
        .unwrap(),
    )
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn page(path: &str, slug: &str, parent: Option<&str>) -> ContentItem {
    ContentItem::Page(
        Page::new(
            ContentPath::new(path).unwrap(),
            details(slug, "ana"),
            parent.map(|p| ContentPath::new(p).unwrap()),
        )
        .unwrap(),
    )
}

/// A site whose files hold `items`, written by `front_matter`, plus whatever `extra` adds.
fn site(
    front_matter: &FakeFrontMatter,
    items: &[ContentItem],
    extra: impl FnOnce(FakeContentFiles) -> FakeContentFiles,
) -> FakeContentFiles {
    let files = items
        .iter()
        .fold(FakeContentFiles::default(), |files, item| {
            let file = ContentFile {
                format: FrontMatterFormat::Yaml,
                item: item.clone(),
                body: "Body\n".to_owned(),
            };
            let path = format!("{}/{}.md", item.kind().folder(), item.path());
            files.with_file(&content(&path), write_content_file(front_matter, &file))
        });
    extra(files)
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn check(
    files: &FakeContentFiles,
    front_matter: &FakeFrontMatter,
    policy: Option<&PolicySet>,
) -> CheckedContent {
    check_content(
        files,
        front_matter,
        &FakeMetrics::default(),
        repository(),
        &TimeZoneName::parse("UTC").unwrap(),
        policy,
    )
}

/// Each problem as (file under `content/`, code, line).
fn problems(checked: &CheckedContent) -> Vec<(String, &'static str, Option<u32>)> {
    let root = content("");
    checked
        .invalid
        .iter()
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter())
        .map(|p: &Problem| {
            let file = p.file.strip_prefix(&root).unwrap_or(&p.file);
            let file = file.to_string_lossy().replace('\\', "/");
            (file, p.code.as_str(), p.position.map(|p| p.line))
        })
        .collect()
}

#[test]
fn a_site_without_content_has_no_items() {
    let checked = check(
        &FakeContentFiles::default(),
        &FakeFrontMatter::default(),
        None,
    );
    assert!(checked.set.is_empty());
    assert_eq!(checked.invalid, None);
}

#[test]
fn valid_items_are_all_kept() {
    let fm = FakeFrontMatter::default();
    let files = site(
        &fm,
        &[
            post("2026/a", "a", "ana"),
            page("about", "about", None),
            page("about/team", "team", Some("about")),
        ],
        |files| files,
    );
    let checked = check(&files, &fm, Some(&policy_set().unwrap()));
    assert_eq!(checked.invalid, None);
    assert_eq!(checked.set.posts().count(), 1);
    assert_eq!(checked.set.pages().count(), 2);
}

#[test]
fn a_content_folder_that_is_a_file_or_a_link_is_refused() {
    let fm = FakeFrontMatter::default();
    let file = FakeContentFiles::default().with_file(&content(""), "x");
    assert_eq!(
        problems(&check(&file, &fm, None)),
        [(String::new(), "unreadable", None)]
    );
    let link = FakeContentFiles::default().with_link(&content(""));
    assert_eq!(
        problems(&check(&link, &fm, None)),
        [(String::new(), "is-link", None)]
    );
    let inner = FakeContentFiles::default()
        .with_file(&content("posts"), "x")
        .with_link(&content("pages"));
    assert_eq!(
        problems(&check(&inner, &fm, None)),
        [
            ("pages".to_owned(), "is-link", None),
            ("posts".to_owned(), "unexpected-file", None),
        ]
    );
}

#[test]
fn every_file_that_is_not_an_item_is_named_in_path_order_beside_the_valid_ones() {
    let fm = FakeFrontMatter::default();
    let files = site(&fm, &[post("good", "good", "ana")], |files| {
        files
            .with_file(&content("readme.txt"), "x")
            .with_file(&content("other/x.md"), "x")
            .with_file(&content("posts/photo.jpg"), "x")
            .with_file(&content("posts/Upper.MD"), "x")
            .with_file(
                &content("posts/broken.md"),
                "---\nnot known to the fake\n---\n",
            )
            .with_link(&content("posts/linked.md"))
            .with_unreadable(&content("pages/locked"), "permission denied")
            .with_other(&content("pages/pipe.md"))
            .with_file(&content("pages/../x.md"), "x")
    });
    let checked = check(&files, &fm, None);
    assert_eq!(checked.set.len(), 1);
    assert_eq!(
        problems(&checked),
        [
            ("other/x.md".to_owned(), "unexpected-file", None),
            ("pages/../x.md".to_owned(), "unexpected-file", None),
            ("pages/locked".to_owned(), "unreadable", None),
            ("pages/pipe.md".to_owned(), "unexpected-file", None),
            ("posts/Upper.MD".to_owned(), "unexpected-file", None),
            ("posts/broken.md".to_owned(), "syntax", Some(2)),
            ("posts/linked.md".to_owned(), "is-link", None),
            ("posts/photo.jpg".to_owned(), "unexpected-file", None),
            ("readme.txt".to_owned(), "unexpected-file", None),
        ]
    );
    let help = |file: &str| {
        let invalid = checked.invalid.as_ref().unwrap();
        invalid
            .files
            .iter()
            .flat_map(|(_, problems)| problems.iter())
            .find(|p| p.file.ends_with(file))
            .and_then(|p| p.help.clone())
            .unwrap()
    };
    assert!(help("Upper.MD").contains("`.md`"));
    assert!(help("photo.jpg").contains("media/"));
}

#[test]
fn names_starting_with_a_dot_are_ignored() {
    let fm = FakeFrontMatter::default();
    let files = FakeContentFiles::default()
        .with_file(&content(".git/HEAD"), "x")
        .with_file(&content("posts/.draft.md"), "x")
        .with_file(&content("pages/.hidden/x.md"), "x")
        .with_file(&content(".DS_Store"), "x");
    let checked = check(&files, &fm, None);
    assert_eq!(checked.invalid, None);
    assert_eq!(files.reads(), Vec::<PathBuf>::new());
}

#[test]
fn only_files_under_content_are_read() {
    let fm = FakeFrontMatter::default();
    let files = site(&fm, &[post("a", "a", "ana")], |files| {
        files.with_file(&repository().join("policy/roles.toml"), "x")
    });
    let _ = check(&files, &fm, None);
    assert_eq!(files.reads(), [content("posts/a.md")]);
}

#[test]
fn authors_are_checked_only_against_a_policy() {
    let fm = FakeFrontMatter::default();
    let items = [
        post("a", "a", "ana"),
        post("b", "b", "old"),
        post("c", "c", "zoe"),
    ];
    let files = site(&fm, &items, |files| files);
    assert_eq!(check(&files, &fm, None).invalid, None);
    let checked = check(&files, &fm, Some(&policy_set().unwrap()));
    assert_eq!(
        problems(&checked),
        [("posts/c.md".to_owned(), "unknown-author", Some(3))]
    );
    assert_eq!(checked.set.len(), 2);
}

#[test]
fn conflicts_are_placed_at_their_field() {
    let fm = FakeFrontMatter::default();
    let items = [
        post("a", "same", "ana"),
        post("b", "same", "ana"),
        page("child", "child", Some("news")),
        post("news", "news", "ana"),
    ];
    let checked = check(&site(&fm, &items, |files| files), &fm, None);
    assert_eq!(
        problems(&checked),
        [
            ("pages/child.md".to_owned(), "unknown-parent", Some(4)),
            ("posts/a.md".to_owned(), "duplicate-slug", Some(3)),
            ("posts/b.md".to_owned(), "duplicate-slug", Some(3)),
        ]
    );
    let messages: Vec<String> = checked
        .invalid
        .unwrap()
        .files
        .iter()
        .flat_map(|(_, problems)| {
            problems
                .iter()
                .map(|p| p.message.clone())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        messages[0].contains("which is a post, not a page"),
        "{messages:?}"
    );
    assert!(messages[1].contains("content/posts/b"), "{messages:?}");
}

/// Content files whose reads fail with the errors given, and whose folder fails with `root`.
struct Failing {
    files: FakeContentFiles,
    reads: Vec<(PathBuf, application::configuration::ReadError)>,
    root: Option<application::configuration::ReadError>,
}

impl application::content::ContentFiles for Failing {
    fn entries(
        &self,
        root: &Path,
    ) -> Result<Vec<application::content::ContentEntry>, application::configuration::ReadError>
    {
        self.root
            .clone()
            .map_or_else(|| self.files.entries(root), Err)
    }

    fn read(
        &self,
        path: &Path,
        limit: u64,
    ) -> Result<Vec<u8>, application::configuration::ReadError> {
        self.reads
            .iter()
            .find(|(failing, _)| failing == path)
            .map_or_else(
                || self.files.read(path, limit),
                |(_, error)| Err(error.clone()),
            )
    }
}

#[test]
fn files_that_cannot_be_read_are_named_with_why() {
    use application::configuration::ReadError;
    let fm = FakeFrontMatter::default();
    let errors = [
        ("a", ReadError::IsLink, "is-link"),
        ("b", ReadError::TooLarge { limit: 1 }, "too-large"),
        ("c", ReadError::NotFound, "not-found"),
        (
            "d",
            ReadError::Unreadable {
                reason: "locked".to_owned(),
            },
            "unreadable",
        ),
        ("e", ReadError::ByteOrderMark, "unreadable"),
    ];
    let files = errors
        .iter()
        .fold(FakeContentFiles::default(), |files, (name, _, _)| {
            files.with_file(&content(&format!("posts/{name}.md")), "x")
        });
    let failing = Failing {
        files,
        reads: errors
            .iter()
            .map(|(name, error, _)| (content(&format!("posts/{name}.md")), error.clone()))
            .collect(),
        root: None,
    };
    let checked = check_content(
        &failing,
        &fm,
        &FakeMetrics::default(),
        repository(),
        &TimeZoneName::parse("UTC").unwrap(),
        None,
    );
    let codes: Vec<&str> = problems(&checked)
        .into_iter()
        .map(|(_, code, _)| code)
        .collect();
    assert_eq!(codes, errors.map(|(_, _, code)| code));
    let root = Failing {
        files: FakeContentFiles::default(),
        reads: Vec::new(),
        root: Some(ReadError::Unreadable {
            reason: "locked".to_owned(),
        }),
    };
    let checked = check_content(
        &root,
        &fm,
        &FakeMetrics::default(),
        repository(),
        &TimeZoneName::parse("UTC").unwrap(),
        None,
    );
    assert_eq!(problems(&checked), [(String::new(), "unreadable", None)]);
}

#[test]
fn names_that_cannot_be_paths_are_refused() {
    let fm = FakeFrontMatter::default();
    let files = FakeContentFiles::default().with_file(&content("posts/a\u{7}b.md"), "x");
    let found = problems(&check(&files, &fm, None));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, "invalid-value");
}

#[test]
fn every_kind_of_conflict_is_reported_with_its_fix() {
    let fm = FakeFrontMatter::default();
    let mut items = vec![
        post("2026/a", "a", "ana"),
        post("2027/a", "a", "ana"),
        post("Case", "case-1", "ana"),
        post("case", "case-2", "zzzzzzzz"),
        post("near", "near", "anna"),
        page("p0", "p0", None),
        page("p0/x", "same", Some("p0")),
        page("p0/y", "same", Some("p0")),
    ];
    for level in 1..=11 {
        let parent = if level == 1 {
            "p0".to_owned()
        } else {
            format!("d{}", level - 1)
        };
        items.push(page(
            &format!("d{level}"),
            &format!("d{level}"),
            Some(&parent),
        ));
    }
    for step in 0..11 {
        items.push(page(
            &format!("l{step:02}"),
            &format!("l{step:02}"),
            Some(&format!("l{:02}", (step + 1) % 11)),
        ));
    }
    let checked = check(
        &site(&fm, &items, |files| files),
        &fm,
        Some(&policy_set().unwrap()),
    );
    let all: Vec<Problem> = checked
        .invalid
        .unwrap()
        .files
        .into_iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect();
    let find = |code: &str, file: &str| {
        all.iter()
            .find(|p| p.code.as_str() == code && p.file.ends_with(file))
            .cloned()
            .unwrap()
    };
    let slug = find("duplicate-slug", "2026/a.md");
    assert_eq!(slug.position, None, "a slug from the file name has no line");
    assert!(
        find("duplicate-slug", "p0/x.md")
            .help
            .unwrap()
            .contains("same parent")
    );
    assert!(
        find("duplicate-path", "Case.md")
            .message
            .contains("content/posts/case.md")
    );
    assert!(
        find("unknown-author", "case.md")
            .help
            .unwrap()
            .contains("add `zzzzzzzz`")
    );
    assert_eq!(
        find("unknown-author", "near.md").help.as_deref(),
        Some("did you mean `ana`?")
    );
    let deep = find("page-too-deep", "d11.md");
    assert!(deep.message.contains("12 levels deep"), "{}", deep.message);
    let cycle = find("page-cycle", "l00.md");
    assert!(cycle.message.ends_with("l09 → …"), "{}", cycle.message);
}
