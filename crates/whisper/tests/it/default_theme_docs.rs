//! What docs/guide/default-theme.md says is so, and so is the table of names in docs/guide/themes.md
//! (specs/032-default-theme FR-031).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use domain::address::{ArchiveDate, Target};
use domain::content::{ContentKind, Slug, TaxonomySlug, TermId, TermPath, TypeSlug};
use domain::policy::IdentityName;
use domain::theme::hierarchy::{Step, names};

use crate::default_theme::{shown_by_default, test_site};
use crate::process::text;
use crate::serving::Serving;
use crate::site::{Sandbox, arg};
use crate::site_repository::{assert_status, signer};
use crate::theme_docs::{blocks, codes, column_of};

const DOCS: &str = include_str!("../../../../docs/guide/default-theme.md");
const THEMES: &str = include_str!("../../../../docs/guide/themes.md");

/// The block `name` of `kind`.
fn block(kind: &str, name: &str) -> String {
    let mut all = blocks(DOCS, kind).into_iter();
    all.find(|(one, _)| *one == name).unwrap().1
}

/// The site of the first steps has the theme and is valid, and the second command finds nothing to add.
#[test]
fn a_new_site_is_made_as_the_guide_says() {
    let sandbox = Sandbox::new().unwrap();
    let key = sandbox.work().join("key.pub");
    fs::write(&key, signer("ana").key().to_string()).unwrap();
    let command = block("new site", "init").replace("~/.ssh/id_ed25519.pub", &arg(&key));
    let args: Vec<&str> = command.split_whitespace().skip(1).collect();
    let made = sandbox.run(&args, &[]).unwrap();
    assert_status(&made, 0);
    let made = text(&made.stdout);
    assert!(
        made.contains("\nadded the theme whispercms/default "),
        "{made}"
    );

    let site = sandbox.work().join("blog/repository");
    let post = "content/posts/hello.md";
    fs::create_dir_all(site.join("content/posts")).unwrap();
    fs::write(site.join(post), block("new site", post)).unwrap();
    let valid = sandbox.run(&["validate"], &[]).unwrap();
    assert_status(&valid, 0);
    let valid = text(&valid.stdout);
    assert!(valid.contains("checked 1 post and 0 pages\n"), "{valid}");
    assert!(valid.contains("checked 1 extension\n"), "{valid}");

    let command = block("site", "add");
    let site = arg(&site);
    let args = command.split_whitespace().skip(1).chain(["--site", &site]);
    let added = sandbox.run(&args.collect::<Vec<_>>(), &[]).unwrap();
    assert_status(&added, 0);
    assert!(text(&added.stdout).ends_with("nothing was changed\n"));
    // Everything that the command adds is in the table.
    for cell in column_of(DOCS, "\n## A site that you have already\n", 1) {
        let path = codes(cell).last().unwrap();
        assert!(
            sandbox.work().join("blog/repository").join(path).exists(),
            "{path}"
        );
    }
}

/// The page of the guide is at the front, without its details, and the posts are where it says.
#[test]
fn a_page_is_at_the_front_as_the_guide_says() {
    let site = shown_by_default(&test_site());
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let settings = format!("{settings}\n{}", block("front page", "site.toml"));
    let about = "content/pages/about.md";
    let page = block("front page", about);
    let news = "---\ntitle: News\nauthor: ana\nstatus: published\n---\nWhat happens.\n";
    let files = [
        ("site.toml", settings.as_bytes()),
        (about, page.as_bytes()),
        ("content/pages/news.md", news.as_bytes()),
    ];
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(&site, &[]);
    let front = server.get("/").text();
    assert!(front.contains(">We build boats</h2>"), "{front}");
    assert!(
        front.contains("<h1 class=\"hidden\">About us</h1>"),
        "{front}"
    );
    assert!(!front.contains("rel=\"author\""), "{front}");
    // Its pages are found below its own address, though it is at another one.
    assert!(
        front.contains("<a href=\"/about/team/\">Team</a>"),
        "{front}"
    );
    let posts = server.get("/news/").text();
    assert!(posts.contains("<h1>News</h1>"), "{posts}");
    assert!(posts.contains(">Third</a>"), "{posts}");
}

/// The names that the guide has for each kind of page are those that WhisperCMS tries.
#[test]
fn the_table_of_names_is_that_of_whispercms() {
    let slug = |text: &str| Slug::new(text).unwrap();
    let term = |taxonomy: &str| {
        let taxonomy = TaxonomySlug::new(taxonomy).unwrap();
        Target::Term(TermId::new(taxonomy, TermPath::new("s-l-u-g").unwrap()))
    };
    let recipes = ContentKind::Custom(TypeSlug::new("t-y-p-e").unwrap());
    let of = |target: &Target| Step::of(Some(target)).unwrap();
    let steps = [
        of(&Target::Listing(ContentKind::Post)),
        Step::item(ContentKind::Post, slug("s-l-u-g")),
        Step::item(recipes, slug("s-l-u-g")),
        Step::item(ContentKind::Page, slug("s-l-u-g")),
        of(&term("categories")),
        of(&term("tags")),
        of(&term("t-a-x")),
        of(&Target::Listing(recipes)),
        of(&Target::Author {
            kind: ContentKind::Post,
            name: IdentityName::new("n-a-m-e").unwrap(),
        }),
        of(&Target::Date {
            kind: ContentKind::Post,
            date: ArchiveDate::new(2026, None, None).unwrap(),
        }),
        of(&Target::Search),
        Step::of(None).unwrap(),
    ];
    let named: Vec<Vec<String>> = steps
        .iter()
        .map(|step| {
            let names = names(step).into_iter().map(|name| {
                let name = name.to_string();
                [
                    ("s-l-u-g", "<slug>"),
                    ("t-y-p-e", "<type>"),
                    ("t-a-x", "<taxonomy>"),
                    ("n-a-m-e", "<name>"),
                ]
                .into_iter()
                .fold(name, |name, (from, to)| name.replace(from, to))
            });
            names.collect()
        })
        .collect();
    // The first row is of the front page, which has one more name before those of what it shows.
    let rows = column_of(THEMES, "\n### Which template shows a page\n", 1)
        .into_iter()
        .skip(1);
    let told: Vec<Vec<&str>> = rows.map(|cell| codes(cell).collect()).collect();
    assert_eq!(told, named);
}
