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
    Assignments, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle, Dates,
    Details, Page, Post, Slug,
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
        fields: domain::content::Fields::default(),
        title: ContentTitle::new("T").unwrap(),
        slug: Slug::new(slug).unwrap(),
        status: ContentStatus::Draft,
        author: IdentityName::new(author).unwrap(),
        dates: Dates::default(),
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: Assignments::default(),
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn post(path: &str, slug: &str, author: &str) -> ContentItem {
    ContentItem::Post(
        Post::new(
            ContentKind::Post,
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
            ContentKind::Page,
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
        application::content::Formats {
            front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository(),
        application::content::SiteRules {
            zone: &TimeZoneName::parse("UTC").unwrap(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &testkit::content::sample_types(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        policy,
    )
}

/// The kind of the sample type `slug`: `recipes`, dated, or `docs`, hierarchical.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn kind(slug: &str) -> ContentKind {
    ContentKind::Custom(domain::content::TypeSlug::new(slug).unwrap())
}

/// A recipe, dated as a post is.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn recipe(path: &str, slug: &str) -> ContentItem {
    ContentItem::Post(
        Post::new(
            kind("recipes"),
            ContentPath::new(path).unwrap(),
            details(slug, "ana"),
            false,
        )
        .unwrap(),
    )
}

/// A doc, with a parent as a page has.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn doc(path: &str, slug: &str, parent: Option<&str>) -> ContentItem {
    ContentItem::Page(
        Page::new(
            kind("docs"),
            ContentPath::new(path).unwrap(),
            details(slug, "ana"),
            parent.map(|p| ContentPath::new(p).unwrap()),
        )
        .unwrap(),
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

    fn beginning(
        &self,
        path: &Path,
        most: usize,
    ) -> Result<application::repository::Beginning, application::configuration::ReadError> {
        self.files.beginning(path, most)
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
    // A term file is read the same way.
    let terms = content("taxonomies/tags.toml");
    let files = errors
        .iter()
        .fold(FakeContentFiles::default(), |files, (name, _, _)| {
            files.with_file(&content(&format!("posts/{name}.md")), "x")
        })
        .with_file(&terms, "x");
    let failing = Failing {
        files,
        reads: errors
            .iter()
            .map(|(name, error, _)| (content(&format!("posts/{name}.md")), error.clone()))
            .chain([(terms, ReadError::NotFound)])
            .collect(),
        root: None,
    };
    let checked = check_content(
        &failing,
        application::content::Formats {
            front_matter: &fm,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository(),
        application::content::SiteRules {
            zone: &TimeZoneName::parse("UTC").unwrap(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    );
    let codes: Vec<&str> = problems(&checked)
        .into_iter()
        .map(|(_, code, _)| code)
        .collect();
    let expected: Vec<&str> = errors
        .iter()
        .map(|(_, _, code)| *code)
        .chain(["not-found"])
        .collect();
    assert_eq!(codes, expected);
    let root = Failing {
        files: FakeContentFiles::default(),
        reads: Vec::new(),
        root: Some(ReadError::Unreadable {
            reason: "locked".to_owned(),
        }),
    };
    let checked = check_content(
        &root,
        application::content::Formats {
            front_matter: &fm,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository(),
        application::content::SiteRules {
            zone: &TimeZoneName::parse("UTC").unwrap(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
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

/// `item` listing, for each taxonomy, the references given.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn listing(item: ContentItem, lists: &[(&str, &[&str])]) -> ContentItem {
    let terms = lists
        .iter()
        .fold(Assignments::default(), |terms, (taxonomy, references)| {
            let references = references
                .iter()
                .map(|text| domain::content::TermPath::new(text).unwrap())
                .collect();
            terms
                .with(
                    domain::content::TaxonomySlug::new(*taxonomy).unwrap(),
                    references,
                )
                .unwrap()
        });
    item.with_terms(terms)
}

/// The categories `guides`, `guides/rust`, `news`, `news/rust`, and `lost/child`, whose parent
/// is missing, then `guides` again; and the tags `release` and `a/b`.
fn term_files(front_matter: &FakeFrontMatter, files: FakeContentFiles) -> FakeContentFiles {
    use crate::term_files::{named, terms, with_term_files};
    let categories = terms(vec![
        named(2, "guides", "Guides"),
        named(5, "guides/rust", "Rust"),
        named(8, "news", "News"),
        named(11, "news/rust", "Rust news"),
        named(14, "lost/child", "Orphan"),
        named(17, "guides", "Guides again"),
    ]);
    let tags = terms(vec![named(2, "release", "Release"), named(5, "a/b", "A")]);
    with_term_files(
        files,
        front_matter,
        vec![("categories.toml", categories), ("tags.toml", tags)],
    )
}

/// A problem as (file under `content/`, code, line, setting, help).
type Reported = (String, &'static str, Option<u32>, Option<String>, String);

/// Each problem.
fn term_problems(checked: &CheckedContent) -> Vec<Reported> {
    let root = content("");
    checked
        .invalid
        .iter()
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter())
        .map(|p: &Problem| {
            let file = p.file.strip_prefix(&root).unwrap_or(&p.file);
            (
                file.to_string_lossy().replace('\\', "/"),
                p.code.as_str(),
                p.position.map(|p| p.line),
                p.setting.clone(),
                p.help.clone().unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn every_term_conflict_is_reported_at_its_place() {
    let front_matter = FakeFrontMatter::default();
    let items = [
        listing(
            post("a", "a", "ana"),
            &[("categories", &["gudes", "rust", "zzz-nothing-alike"])],
        ),
        listing(
            post("b", "b", "ana"),
            &[
                ("categories", &["guides/rust", "guides"]),
                ("tags", &["release", "new"]),
            ],
        ),
        listing(
            post("c", "c", "ana"),
            &[("categories", &["guides/rust"]), ("series", &["intro"])],
        ),
    ];
    let files = term_files(&front_matter, site(&front_matter, &items, |files| files));
    let checked = check(&files, &front_matter, None);
    let found = term_problems(&checked);
    let summary: Vec<(&str, &str, Option<u32>, Option<&str>)> = found
        .iter()
        .map(|(file, code, line, setting, _)| (file.as_str(), *code, *line, setting.as_deref()))
        .collect();
    assert_eq!(
        summary,
        [
            // The fake writes each field on its own line, after the opening delimiter.
            ("posts/a.md", "unknown-term", Some(4), Some("categories")),
            ("posts/a.md", "ambiguous-term", Some(4), Some("categories")),
            ("posts/a.md", "unknown-term", Some(4), Some("categories")),
            ("posts/c.md", "unknown-term", Some(5), Some("series")),
            (
                "taxonomies/categories.toml",
                "missing-parent",
                Some(15),
                Some("path")
            ),
            (
                "taxonomies/categories.toml",
                "duplicate-term",
                Some(18),
                Some("path")
            ),
            ("taxonomies/tags.toml", "wrong-kind", Some(6), Some("path")),
        ]
    );
    let help = |at: usize| found[at].4.as_str();
    assert_eq!(help(0), "did you mean `guides`?");
    assert_eq!(help(1), "write the term's whole path");
    assert_eq!(help(2), "define it in `content/taxonomies/categories.toml`");
    assert!(found[1].4.contains("whole path"));
    assert_eq!(help(3), "define it in `content/taxonomies/series.toml`");
    assert!(help(4).contains("define `lost` too"));
    assert!(help(5).contains("remove one of them"));
    assert!(help(6).contains("use one slug, such as `b`"));
    // The term set holds every term without a conflict, and each item's terms.
    let id = |taxonomy: &str, path: &str| {
        domain::content::TermId::new(
            domain::content::TaxonomySlug::new(taxonomy).unwrap(),
            domain::content::TermPath::new(path).unwrap(),
        )
    };
    let b = domain::content::ContentId::new(
        domain::content::ContentKind::Post,
        ContentPath::new("b").unwrap(),
    );
    assert_eq!(
        checked.terms.item_terms(&b),
        [
            id("categories", "guides"),
            id("categories", "guides/rust"),
            id("tags", "new"),
            id("tags", "release")
        ]
    );
    // Conflicted items stay in the set: only their references are left out.
    assert_eq!(checked.set.posts().count(), 3);
}

#[test]
fn two_references_to_one_term_are_a_duplicate() {
    let front_matter = FakeFrontMatter::default();
    let items = [listing(
        post("a", "a", "ana"),
        &[
            ("categories", &["guides/rust", "guides"]),
            ("tags", &["release"]),
        ],
    )];
    let only_rust = |front_matter: &FakeFrontMatter, files| {
        use crate::term_files::{named, terms, with_term_files};
        let categories = terms(vec![named(2, "guides", "G"), named(5, "guides/rust", "R")]);
        with_term_files(files, front_matter, vec![("categories.toml", categories)])
    };
    let files = only_rust(&front_matter, site(&front_matter, &items, |files| files));
    assert_eq!(check(&files, &front_matter, None).invalid, None);
    let twice = [listing(
        post("a", "a", "ana"),
        &[("categories", &["guides/rust", "rust"])],
    )];
    let files = only_rust(&front_matter, site(&front_matter, &twice, |files| files));
    let found = term_problems(&check(&files, &front_matter, None));
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].1, found[0].2), ("duplicate-term", Some(4)));
    assert_eq!(found[0].4, "remove one of them");
}

#[test]
fn references_of_a_taxonomy_whose_file_is_invalid_are_not_reported() {
    let front_matter = FakeFrontMatter::default();
    let items = [listing(
        post("a", "a", "ana"),
        &[("categories", &["guides"])],
    )];
    let broken = crate::term_files::terms(vec![crate::term_files::named(2, "Guides", "G")]);
    let files = crate::term_files::with_term_files(
        site(&front_matter, &items, |files| files),
        &front_matter,
        vec![("categories.toml", broken)],
    );
    let found = term_problems(&check(&files, &front_matter, None));
    let codes: Vec<(&str, &str)> = found.iter().map(|p| (p.0.as_str(), p.1)).collect();
    assert_eq!(codes, [("taxonomies/categories.toml", "invalid-value")]);
}

#[test]
fn an_undefined_default_category_is_reported_in_the_site_configuration() {
    let front_matter = FakeFrontMatter::default();
    let files = site(&front_matter, &[post("a", "a", "ana")], |files| files);
    let taxonomies = domain::content::Taxonomies::new(
        Vec::new(),
        Some(domain::content::TermPath::new("news").unwrap()),
    )
    .unwrap();
    let checked = check_content(
        &files,
        application::content::Formats {
            front_matter: &front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository(),
        application::content::SiteRules {
            zone: &TimeZoneName::parse("UTC").unwrap(),
            taxonomies: &taxonomies,
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    );
    let invalid = checked.invalid.unwrap();
    let problem = invalid.files[0].1.iter().next().unwrap();
    assert_eq!(problem.file, repository().join("site.toml"));
    assert_eq!(problem.code.as_str(), "unknown-term");
    assert_eq!(problem.setting.as_deref(), Some("site.default_category"));
    assert_eq!(problem.position, None);
    assert!(problem.message.contains("`news`"), "{}", problem.message);
}

#[test]
fn items_of_declared_types_are_checked_and_kept_as_posts_and_pages_are() {
    let fm = FakeFrontMatter::default();
    let files = site(
        &fm,
        &[
            post("a", "a", "ana"),
            page("a", "a", None),
            recipe("a", "a"),
            recipe("2026/soup", "soup"),
            doc("a", "a", None),
            doc("a/install", "install", Some("a")),
        ],
        |files| files,
    );
    let checked = check(&files, &fm, Some(&policy_set().unwrap()));
    assert_eq!(
        checked.invalid, None,
        "one slug or path in each kind is no conflict"
    );
    assert_eq!(checked.set.count(kind("recipes")), 2);
    assert_eq!(checked.set.count(kind("docs")), 2);
    assert_eq!(checked.set.count(ContentKind::Post), 1);
    let ancestors = checked
        .set
        .ancestors(kind("docs"), &ContentPath::new("a/install").unwrap());
    assert_eq!(ancestors.len(), 1);
}

#[test]
fn slugs_parents_cycles_and_depth_are_checked_within_each_declared_type() {
    let fm = FakeFrontMatter::default();
    let mut items = vec![
        recipe("2026/a", "a"),
        recipe("2027/a", "a"),
        page("guide", "guide", None),
        // A doc's parent is a doc: the page `guide` is not one.
        doc("intro", "intro", Some("guide")),
        doc("x", "x", Some("y")),
        doc("y", "y", Some("x")),
        doc("d0", "d0", None),
    ];
    for level in 1..=11 {
        items.push(doc(
            &format!("d{level}"),
            &format!("d{level}"),
            Some(&format!("d{}", level - 1)),
        ));
    }
    let checked = check(&site(&fm, &items, |files| files), &fm, None);
    let found = problems(&checked);
    let has = |file: &str, code: &str| found.iter().any(|(at, c, _)| at == file && *c == code);
    assert!(has("recipes/2026/a.md", "duplicate-slug"), "{found:?}");
    assert!(has("docs/intro.md", "unknown-parent"), "{found:?}");
    assert!(has("docs/x.md", "page-cycle"), "{found:?}");
    assert!(has("docs/d11.md", "page-too-deep"), "{found:?}");
    assert!(
        !found.iter().any(|(at, _, _)| at.starts_with("pages/")),
        "{found:?}"
    );
}

#[test]
fn a_folder_of_no_declared_type_is_unexpected_with_the_closest_type_as_help() {
    let fm = FakeFrontMatter::default();
    let files = FakeContentFiles::default()
        .with_file(&content("events/a.md"), "x")
        .with_file(&content("recipe/b.md"), "x");
    let checked = check(&files, &fm, None);
    assert_eq!(
        problems(&checked),
        [
            ("events/a.md".to_owned(), "unexpected-file", None),
            ("recipe/b.md".to_owned(), "unexpected-file", None),
        ]
    );
    let all: Vec<Problem> = checked
        .invalid
        .unwrap()
        .files
        .into_iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect();
    let events = &all[0];
    assert!(events.message.contains("`events`"), "{}", events.message);
    assert!(
        events.message.contains("`recipes`") && events.message.contains("`docs`"),
        "the declared folders are named: {}",
        events.message
    );
    assert!(
        events.help.as_deref().unwrap().contains("[types.events]"),
        "{events:?}"
    );
    assert!(
        all[1]
            .help
            .as_deref()
            .unwrap()
            .contains("did you mean `recipes`?"),
        "{:?}",
        all[1]
    );
}

#[test]
fn a_declared_type_without_a_folder_is_valid() {
    let fm = FakeFrontMatter::default();
    let files = site(&fm, &[post("a", "a", "ana")], |files| files);
    let checked = check(&files, &fm, None);
    assert_eq!(checked.invalid, None);
    assert_eq!(checked.set.count(kind("recipes")), 0);
}

// US3 (specs/014-permalinks-url-resolution research R7): addresses that cannot collide.

/// `check` under the sample taxonomies and types, with posts at `structure`.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn check_under(
    files: &FakeContentFiles,
    front_matter: &FakeFrontMatter,
    structure: &str,
) -> CheckedContent {
    let permalinks = domain::address::Permalinks {
        posts: domain::address::Structure::parse(structure).unwrap(),
        ..domain::address::Permalinks::default()
    };
    check_content(
        files,
        application::content::Formats {
            front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        repository(),
        application::content::SiteRules {
            zone: &TimeZoneName::parse("UTC").unwrap(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &testkit::content::sample_types(),
            permalinks: &permalinks,
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    )
}

/// Each problem as (file under `content/`, code, setting, message).
fn address_problems(
    checked: &CheckedContent,
) -> Vec<(String, &'static str, Option<String>, String)> {
    let root = content("");
    checked
        .invalid
        .iter()
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter())
        .map(|p: &Problem| {
            let file = p.file.strip_prefix(&root).unwrap_or(&p.file);
            (
                file.to_string_lossy().replace('\\', "/"),
                p.code.as_str(),
                p.setting.clone(),
                p.message.clone(),
            )
        })
        .collect()
}

/// `item` published on `date`.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn published(item: ContentItem, date: &str) -> ContentItem {
    let zone = TimeZoneName::parse("UTC").unwrap();
    let date = domain::content::ContentDate::new(
        domain::content::WrittenDate::parse(date).unwrap(),
        &zone,
    )
    .unwrap();
    let details = Details {
        status: ContentStatus::Published,
        dates: Dates::new(Some(date), None).unwrap(),
        ..item.details().clone()
    };
    match item {
        ContentItem::Post(post) => ContentItem::Post(
            Post::new(post.kind(), post.path().clone(), details, post.sticky()).unwrap(),
        ),
        ContentItem::Page(page) => ContentItem::Page(
            Page::new(
                page.kind(),
                page.path().clone(),
                details,
                page.parent().cloned(),
            )
            .unwrap(),
        ),
    }
}

#[test]
fn two_items_of_different_kinds_at_one_address_collide_at_both_files() {
    let fm = FakeFrontMatter::default();
    // Under `/{slug}/`, a post and a page of one slug share `/about/`.
    let files = site(
        &fm,
        &[post("about", "about", "ana"), page("about", "about", None)],
        |files| files,
    );
    let found = address_problems(&check_under(&files, &fm, "/{slug}/"));
    assert_eq!(
        found,
        [
            (
                "pages/about.md".to_owned(),
                "address-collision",
                Some("slug".to_owned()),
                "`/about/` is also the address of `content/posts/about.md`".to_owned(),
            ),
            (
                "posts/about.md".to_owned(),
                "address-collision",
                Some("slug".to_owned()),
                "`/about/` is also the address of `content/pages/about.md`".to_owned(),
            ),
        ]
    );
}

#[test]
fn an_item_at_a_term_archive_or_a_type_s_listing_collides_with_it() {
    let fm = FakeFrontMatter::default();
    // The page `category/guides` is at the archive of the category `guides`, and the page
    // `recipes` at the recipes' listing.
    let files = site(
        &fm,
        &[
            listing(post("p", "p", "ana"), &[("categories", &["guides"])]),
            page("category", "category", None),
            page("category/guides", "guides", Some("category")),
            page("recipes", "recipes", None),
        ],
        |files| term_files(&fm, files),
    );
    let found: Vec<_> = address_problems(&check_under(&files, &fm, "/{slug}/"))
        .into_iter()
        .filter(|(file, ..)| file.starts_with("pages/"))
        .map(|(file, code, _, message)| (file, code, message))
        .collect();
    assert_eq!(
        found,
        [
            (
                "pages/category/guides.md".to_owned(),
                "address-collision",
                "`/category/guides/` is also the archive of the category `guides`".to_owned(),
            ),
            (
                "pages/category.md".to_owned(),
                "reserved-address",
                "`/category/` is reserved for term archives (`permalinks.category_base`)"
                    .to_owned(),
            ),
            (
                "pages/recipes.md".to_owned(),
                "address-collision",
                "`/recipes/` is also the listing of `recipes`".to_owned(),
            ),
        ]
    );
}

#[test]
fn an_address_of_the_shape_of_an_archive_or_a_numbered_page_is_reserved() {
    let fm = FakeFrontMatter::default();
    let files = site(
        &fm,
        &[
            page("author", "author", None),
            page("page", "page", None),
            page("page/2", "2", Some("page")),
            page("2026", "2026", None),
            // Under `/{year}/{slug}/`, the post `12` of 2026 is at `/2026/12/`.
            published(post("twelve", "12", "ana"), "2026-05-01"),
        ],
        |files| files,
    );
    let found: Vec<_> = address_problems(&check_under(&files, &fm, "/{year}/{slug}/"))
        .into_iter()
        .collect();
    let reserved = |file: &str, message: &str| {
        (
            file.to_owned(),
            "reserved-address",
            Some("slug".to_owned()),
            message.to_owned(),
        )
    };
    assert_eq!(
        found,
        [
            reserved("pages/2026.md", "`/2026/` has the shape of a date archive"),
            reserved(
                "pages/author.md",
                "`/author/` is reserved for author archives (`permalinks.author_base`)"
            ),
            reserved(
                "pages/page/2.md",
                "`/page/2/` has the shape of a numbered page (`permalinks.page_base`)"
            ),
            reserved(
                "posts/twelve.md",
                "`/2026/12/` has the shape of a date archive"
            ),
        ]
    );
}

#[test]
fn a_post_without_a_category_under_a_structure_with_one_has_no_address() {
    let fm = FakeFrontMatter::default();
    let files = site(
        &fm,
        &[
            published(post("loose", "loose", "ana"), "2026-05-01"),
            // A draft, and a post with a category, are not reported.
            post("draft", "draft", "ana"),
            listing(
                published(post("filed", "filed", "ana"), "2026-05-02"),
                &[("categories", &["news"])],
            ),
        ],
        |files| term_files(&fm, files),
    );
    let found: Vec<_> = address_problems(&check_under(&files, &fm, "/{category}/{slug}/"))
        .into_iter()
        .filter(|(_, code, ..)| *code == "no-address")
        .collect();
    assert_eq!(
        found,
        [(
            "posts/loose.md".to_owned(),
            "no-address",
            Some("categories".to_owned()),
            "the post has no category and the site no default category, so `{category}` has no \
             value"
                .to_owned(),
        )]
    );
}

#[test]
fn an_item_at_a_tag_s_or_a_site_taxonomy_s_archive_collides_with_it() {
    let fm = FakeFrontMatter::default();
    let files = site(
        &fm,
        &[
            listing(
                post("p", "p", "ana"),
                &[("tags", &["release"]), ("audience", &["experts"])],
            ),
            page("tag", "tag", None),
            page("tag/release", "release", Some("tag")),
            page("audience", "audience", None),
            page("audience/experts", "experts", Some("audience")),
        ],
        |files| files,
    );
    let found: Vec<_> = address_problems(&check_under(&files, &fm, "/{slug}/"))
        .into_iter()
        .filter(|(_, code, ..)| *code == "address-collision")
        .map(|(file, _, _, message)| (file, message))
        .collect();
    assert_eq!(
        found,
        [
            (
                "pages/audience/experts.md".to_owned(),
                "`/audience/experts/` is also the archive of the `audience` term `experts`"
                    .to_owned(),
            ),
            (
                "pages/tag/release.md".to_owned(),
                "`/tag/release/` is also the archive of the tag `release`".to_owned(),
            ),
        ]
    );
}

/// A clone of `value`, also of one that a caller would copy.
fn again<T: Clone>(value: &T) -> T {
    value.clone()
}

#[test]
fn a_copy_of_the_formats_reads_with_the_same_readers() {
    let front_matter = FakeFrontMatter::default();
    let formats = application::content::Formats {
        front_matter: &front_matter,
        markup: &testkit::fakes::FakeMarkup,
    };
    assert!(std::ptr::eq(
        again(&formats).front_matter,
        formats.front_matter
    ));
}
