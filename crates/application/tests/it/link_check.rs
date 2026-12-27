//! Contract tests of what `check_content` reports about the bodies of items: links that lead
//! nowhere, HTML that is not permitted, and bodies over a limit (specs/016-content-rendering
//! FR-010, SC-007, contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use application::configuration::{Position, Problem};
use application::content::{
    CheckedContent, ContentFile, Formats, FrontMatterFormat, SiteRules, check_content,
    write_content_file,
};
use application::markup::{
    ContentMarkup, Excess, MarkupReport, MarkupRules, Refused, RefusedHtml, Rendered, Source,
};
use application::media::PictureReader;
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle, Details, Page, Post, Slug,
};
use domain::html::{AttributeName, ElementName, PermittedHtml};
use domain::media::PictureSize;
use domain::policy::IdentityName;
use support::abs;
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMarkup, FakeMetrics};

fn repository() -> &'static Path {
    Path::new(abs("/site/repository"))
}

fn content(path: &str) -> PathBuf {
    repository().join("content").join(path)
}

fn details(slug: &str) -> Details {
    Details {
        fields: domain::content::Fields::default(),
        title: ContentTitle::new("T").unwrap(),
        slug: Slug::new(slug).unwrap(),
        status: ContentStatus::Draft,
        author: IdentityName::new("ana").unwrap(),
        dates: domain::content::Dates::default(),
        excerpt: None,
        featured_image: None,
        gallery: domain::media::Gallery::default(),
        attachments: domain::media::Attachments::default(),
        template: None,
        terms: domain::content::Assignments::default(),
    }
}

/// The draft at `path`, such as `pages/about`: hidden, as its links are checked all the same.
fn item(path: &str) -> ContentItem {
    let (folder, path) = path.split_once('/').unwrap();
    let slug = path.rsplit('/').next().unwrap().to_lowercase();
    let path = ContentPath::new(path).unwrap();
    if folder == "pages" {
        ContentItem::Page(Page::new(ContentKind::Page, path, details(&slug), None).unwrap())
    } else {
        ContentItem::Post(Post::new(ContentKind::Post, path, details(&slug), false).unwrap())
    }
}

/// A site of drafts, each with its body.
struct Site {
    files: FakeContentFiles,
    front_matter: FakeFrontMatter,
    html: PermittedHtml,
}

impl Site {
    fn new(items: &[(&str, &str)]) -> Self {
        Self::written(FrontMatterFormat::Toml, items)
    }

    fn written(format: FrontMatterFormat, items: &[(&str, &str)]) -> Self {
        let front_matter = FakeFrontMatter::default();
        let files = items
            .iter()
            .fold(FakeContentFiles::default(), |files, (path, body)| {
                let file = ContentFile {
                    format,
                    item: item(path),
                    body: (*body).to_owned(),
                };
                let text = write_content_file(&front_matter, &file);
                files.with_file(&content(&format!("{path}.md")), text)
            });
        Self {
            files,
            front_matter,
            html: PermittedHtml::built_in(),
        }
    }

    fn check(&self, markup: &(impl ContentMarkup + PictureReader)) -> CheckedContent {
        check_content(
            &self.files,
            Formats {
                front_matter: &self.front_matter,
                markup,
            },
            &FakeMetrics::default(),
            repository(),
            SiteRules {
                zone: &TimeZoneName::utc(),
                taxonomies: &testkit::content::sample_taxonomies(),
                types: &testkit::content::sample_types(),
                permalinks: testkit::content::default_permalinks(),
                redirects: testkit::content::default_redirects(),
                base: testkit::content::sample_base(),
                html: &self.html,
                language: None,
                components: domain::component::Components::NONE,
                library: domain::media::Library::NONE,
                files: domain::discovery::DiscoveryFiles::default(),
                icon: None,
            },
            None,
        )
    }

    fn problems(&self) -> Vec<Problem> {
        self.problems_in(&FakeMarkup)
    }

    fn problems_in(&self, markup: &(impl ContentMarkup + PictureReader)) -> Vec<Problem> {
        self.check(markup)
            .invalid
            .iter()
            .flat_map(|invalid| &invalid.files)
            .flat_map(|(_, problems)| problems.iter().cloned())
            .collect()
    }
}

/// A format whose bodies all hold the same.
struct Fixed(MarkupReport);

impl PictureReader for Fixed {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        FakeMarkup.size(beginning)
    }
}

impl ContentMarkup for Fixed {
    fn inspect(&self, _: &str, _: MarkupRules<'_>) -> MarkupReport {
        self.0.clone()
    }

    fn render(&self, _: &str, _: MarkupRules<'_>, _: impl Source) -> Result<Rendered, Excess> {
        Ok(Rendered::default())
    }
}

/// The only problem of a post with the body `body`, on a site with the page `About`.
fn only(body: &str) -> Problem {
    let site = Site::new(&[("pages/About", ""), ("posts/2026/hello", body)]);
    let mut problems = site.problems();
    assert_eq!(problems.len(), 1, "{body}: {problems:?}");
    let problem = problems.remove(0);
    assert_eq!(problem.file, content("posts/2026/hello.md"));
    problem
}

/// Checks that `mistake` in a body is the only problem of the site, with the code `code` and
/// `message` and `help` in its texts, and without the body's text.
fn reported([mistake, code, message, help]: [&str; 4]) {
    let body = format!("Words.\n\n{mistake}\n");
    let problem = only(&body);
    assert_eq!(problem.code.as_str(), code, "{body}");
    assert!(problem.message.contains(message), "{}", problem.message);
    assert!(problem.help.as_ref().unwrap().contains(help), "{problem:?}");
    assert!(problem.position.is_some(), "{problem:?}");
    for part in ["secret", "gone", "alert", "my-own", "zz"] {
        assert!(!format!("{problem:?}").contains(part), "{problem:?}");
    }
}

#[test]
fn each_mistake_in_a_link_is_reported_with_its_fix() {
    for mistake in [
        [
            "[a](gone.md)",
            "unknown-link",
            "the link names no item of the site",
            "check the path; it starts from this file's folder",
        ],
        [
            "[a](../../taxonomies/tags.md)",
            "unknown-link",
            "the link names no item of the site",
            "check the path",
        ],
        [
            "[a](../../pages/about.md#team)",
            "unknown-link",
            "the link differs from `content/pages/About.md` in capitals",
            "write it as the file is named",
        ],
        [
            "[a](../../Pages/About.md)",
            "unknown-link",
            "the link differs from `content/pages/About.md` in capitals",
            "write it as the file is named",
        ],
        [
            "[a](../../pages/About)",
            "bad-link",
            "the address is a relative path that is neither a content file nor in `media/`",
            "link to the item's `.md` file, or write the whole address, starting with `/`",
        ],
        [
            "[a](../../../site.toml)",
            "bad-link",
            "the address leads out of the folders `content/` and `media/`",
            "it starts from this file's folder",
        ],
        [
            "[a](javascript:alert)",
            "bad-link",
            "the address does not start with `https:`, `http:`, `mailto:`, or `tel:`",
            "`https://example.com/`",
        ],
        [
            "[a](%zz)",
            "bad-link",
            "the address is not a valid address",
            "`%20`",
        ],
        [
            "![a](../../pages/About.md)",
            "bad-link",
            "the address must be a file in `media/` or an `https://` address",
            "add the file to `media/`",
        ],
        [
            "![a](http://example.com/x.png)",
            "insecure-address",
            "the address must not use `http://` for what the page loads by itself",
            "use `https://`, or add the file to `media/`",
        ],
        [
            "[a](https://ana:secret@example.com/)",
            "credential-in-address",
            "the address must not contain a user name or password",
            "remove",
        ],
    ] {
        reported(mistake);
    }
}

#[test]
fn each_kind_of_html_that_is_not_permitted_is_reported_with_its_fix() {
    for mistake in [
        [
            "<iframe>x</iframe>",
            "html-not-permitted",
            "`<iframe>` is not permitted",
            "remove it, or permit it in `[html.elements]` of `site.toml`",
        ],
        [
            "<script>x</script>",
            "html-not-permitted",
            "`<script>` is never permitted",
            "remove it",
        ],
        [
            "<my-own>x</my-own>",
            "html-not-permitted",
            "an element that HTML does not have",
            "to show it as text, write it between backticks, or write `&lt;` for `<`",
        ],
        [
            "<p class=\"x\">x</p>",
            "html-not-permitted",
            "the attribute `class`, or its value, is not permitted here",
            "remove it, or permit it in `[html]` of `site.toml`",
        ],
        [
            "<p onclick=\"x\">x</p>",
            "html-not-permitted",
            "the attribute `onclick` is never permitted",
            "remove it",
        ],
        [
            "<p secret-words=\"x\">x</p>",
            "html-not-permitted",
            "an attribute is not permitted here",
            "remove it, or permit it in `[html]` of `site.toml`",
        ],
    ] {
        reported(mistake);
    }
}

#[test]
fn html_that_is_cut_off_and_styles_are_reported_with_their_fix() {
    for (what, message, help) in [
        (
            Refused::StyleProperty,
            "a property of an inline `style` is not permitted",
            "docs/guide/configuration.md",
        ),
        (
            Refused::Unfinished,
            "a tag is not finished, so what follows it would be lost",
            "or write `&lt;` for `<`",
        ),
    ] {
        let position = Position::new(1, 4);
        let site = Site::new(&[("posts/hello", "")]);
        let problems = site.problems_in(&Fixed(MarkupReport {
            refused: vec![RefusedHtml { what, position }],
            ..MarkupReport::default()
        }));
        let [problem] = problems.as_slice() else {
            panic!("{problems:?}");
        };
        assert_eq!(problem.code.as_str(), "html-not-permitted");
        assert_eq!(problem.message, message);
        assert!(problem.help.as_ref().unwrap().contains(help), "{problem:?}");
        assert_eq!(problem.position.unwrap().column, 4);
    }
}

#[test]
fn a_body_over_a_limit_is_reported_once() {
    let problem = only(&format!("{} deep\n", ">".repeat(101)));
    assert_eq!(problem.code.as_str(), "too-complex");
    assert_eq!(
        problem.message,
        "the body has more than 100 elements inside each other"
    );
    for (excess, help) in [
        (Excess::Nesting, "lists and quotes"),
        (Excess::Attributes, "attributes"),
        (Excess::Formatting, "close"),
        (Excess::Text, "paragraphs"),
    ] {
        let site = Site::new(&[("posts/hello", "")]);
        let problems = site.problems_in(&Fixed(MarkupReport {
            excess: Some(excess),
            ..MarkupReport::default()
        }));
        let [problem] = problems.as_slice() else {
            panic!("{problems:?}");
        };
        assert_eq!(problem.code.as_str(), "too-complex");
        assert_eq!(problem.message, format!("the body {excess}"));
        assert!(problem.help.as_ref().unwrap().contains(help), "{problem:?}");
    }
}

#[test]
fn positions_are_counted_from_the_start_of_the_file() {
    let body = "One.\n[a](gone.md)\n\n<script>x</script>\n";
    for format in FrontMatterFormat::ALL {
        let site = Site::written(format, &[("posts/hello", body)]);
        let text = write_content_file(
            &site.front_matter,
            &ContentFile {
                format,
                item: item("posts/hello"),
                body: body.to_owned(),
            },
        );
        let line = |part: &str| {
            let before = text.split_once(part).unwrap().0;
            u32::try_from(before.matches('\n').count()).unwrap() + 1
        };
        let found: Vec<(&str, Option<Position>)> = site
            .problems()
            .iter()
            .map(|problem| (problem.code.as_str(), problem.position))
            .collect();
        assert_eq!(
            found,
            [
                ("unknown-link", Some(Position::new(line("[a]"), 1))),
                (
                    "html-not-permitted",
                    Some(Position::new(line("<script"), 1))
                ),
            ],
            "{format:?}"
        );
    }
}

#[test]
fn links_that_lead_somewhere_are_not_reported() {
    let body = "[a](../../pages/About.md)\n\
        [a](../../pages/About.md?x=1#team)\n\
        [a](hello.md)\n\
        [a](#top)\n\
        [a](/anything/at/all/)\n\
        [a](https://example.com/)\n\
        [a](http://example.com/)\n\
        [a](mailto:ana@example.com)\n\
        [a](tel:+123)\n\
        [a](../../../media/gone.pdf)\n\
        ![a](../../../media/2026/gone.jpg)\n\
        ![a](https://example.com/x.png)\n\
        [a](../../posts/2026/caf%C3%A9.md)\n\
        [a](../../posts/2026/cafe\u{301}.md)\n\
        Words <b> and `<script>`.\n";
    let site = Site::new(&[
        ("pages/About", ""),
        ("posts/2026/café", ""),
        ("posts/2026/hello", body),
    ]);
    let site = ["media/gone.pdf", "media/2026/gone.jpg"]
        .into_iter()
        .fold(site, |site, path| Site {
            files: site.files.with_file(&repository().join(path), "medium"),
            ..site
        });
    assert_eq!(site.problems(), []);
}

#[test]
fn a_link_to_an_item_with_problems_of_its_own_is_known() {
    let mut site = Site::new(&[("posts/hello", "[a](broken.md)\n")]);
    site.files = site
        .files
        .with_file(&content("posts/broken.md"), "no front matter");
    let codes: Vec<&str> = site.problems().iter().map(|p| p.code.as_str()).collect();
    assert_eq!(codes, ["missing-front-matter"]);
}

#[test]
fn a_site_that_stops_permitting_an_element_hears_of_every_item_using_it() {
    let body = "<iframe src=\"https://example.com/\">x</iframe>\n";
    let mut site = Site::new(&[
        ("posts/a", body),
        ("posts/b", body),
        ("posts/c", "Words.\n"),
    ]);
    let names = |names: &[&str]| -> BTreeSet<AttributeName> {
        let parsed = names.iter().map(|name| AttributeName::parse(name));
        parsed.collect::<Result<_, _>>().unwrap()
    };
    let iframe = (ElementName::parse("iframe").unwrap(), names(&["src"]));
    site.html = PermittedHtml::built_in()
        .with(BTreeSet::new(), BTreeMap::from([iframe]))
        .unwrap();
    assert_eq!(site.problems(), []);
    site.html = PermittedHtml::built_in();
    let files: Vec<PathBuf> = site.problems().into_iter().map(|p| p.file).collect();
    assert_eq!(files, [content("posts/a.md"), content("posts/b.md")]);
}

#[test]
fn every_file_with_a_broken_link_is_reported() {
    let site = Site::new(&[
        ("pages/About", "[a](../posts/gone.md)\n[a](about.md)\n"),
        ("posts/a", "[a](gone.md)\n"),
    ]);
    let found: Vec<(PathBuf, &str)> = site
        .problems()
        .into_iter()
        .map(|problem| (problem.file, problem.code.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (content("pages/About.md"), "unknown-link"),
            (content("pages/About.md"), "unknown-link"),
            (content("posts/a.md"), "unknown-link"),
        ]
    );
}

#[test]
fn an_item_below_the_media_address_is_refused() {
    let site = Site::new(&[("pages/media", "")]);
    assert_eq!(site.problems(), [], "a page at `/media/` itself is fine");
    let front_matter = FakeFrontMatter::default();
    let child = ContentItem::Page(
        Page::new(
            ContentKind::Page,
            ContentPath::new("soup").unwrap(),
            details("soup"),
            Some(ContentPath::new("media").unwrap()),
        )
        .unwrap(),
    );
    let files = [item("pages/media"), child].into_iter().fold(
        FakeContentFiles::default(),
        |files, item| {
            let path = format!("pages/{}.md", item.path());
            let file = ContentFile {
                format: FrontMatterFormat::Yaml,
                item,
                body: String::new(),
            };
            files.with_file(&content(&path), write_content_file(&front_matter, &file))
        },
    );
    let site = Site {
        files,
        front_matter,
        html: PermittedHtml::built_in(),
    };
    let problems = site.problems();
    let [problem] = problems.as_slice() else {
        panic!("{problems:?}");
    };
    assert_eq!(problem.code.as_str(), "reserved-address");
    assert_eq!(problem.file, content("pages/soup.md"));
    assert_eq!(
        problem.message,
        "`/media/soup/` is below the address of the site's media"
    );
}
