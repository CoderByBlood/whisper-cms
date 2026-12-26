//! docs/guide/child-themes.md says what is true: its example is made, tested, and shown by its own commands and
//! files (specs/033-child-themes FR-032, SC-002).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, add_to, commit_files, test_site};
use crate::extensions::{Shop, acme};
use crate::process::text;
use crate::sdk_serve::files_of;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};
use crate::theme_docs::blocks;

const DOCS: &str = include_str!("../../../../docs/guide/child-themes.md");

/// The commands of the block `name`, each as the arguments of `whisper`.
fn commands(name: &str) -> Vec<Vec<String>> {
    let mut all = blocks(DOCS, "child").into_iter();
    let (_, block) = all.find(|(one, _)| *one == name).unwrap();
    let lines = block.lines().map(str::to_owned).collect::<Vec<_>>();
    let lines = lines
        .iter()
        .filter_map(|line| line.strip_prefix("whisper "));
    let words = |line: &str| line.split_whitespace().map(str::to_owned).collect();
    lines.map(words).collect()
}

/// Runs the commands of the block `name` in `shop`, which must all succeed.
fn follow(shop: &Shop, name: &str) -> String {
    let runs = commands(name).into_iter().map(|args| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = shop.whisper(&args, &[("PATH", "")]);
        assert_status(&output, 0);
        text(&output.stdout)
    });
    runs.collect()
}

#[test]
fn the_example_of_the_guide_is_shown_as_it_says() {
    let shop = Shop::new();
    follow(&shop, "new");
    let project = shop.work().join("harbour");
    let before = files_of(&project);
    follow(&shop, "take");
    // One file is taken over and edited for the footer, and that is all (SC-002).
    let taken = files_of(&project).len() - before.len();
    assert_eq!(taken, 1);
    let files = blocks(DOCS, "file");
    let paths: Vec<_> = files.iter().map(|(name, _)| *name).collect();
    let expected = [
        "templates/parts/footer.html",
        "templates/layout.html",
        "assets/harbour.css",
        "templates/category-news.html",
    ];
    assert_eq!(paths, expected);
    for (name, block) in &files {
        let place = name
            .split('/')
            .fold(project.clone(), |all, part| all.join(part));
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, block).unwrap();
    }
    let built = follow(&shop, "build");
    assert!(
        built.contains("  overrides templates/parts/footer.html\n"),
        "{built}"
    );
    assert!(
        built.contains("  adds      templates/category-news.html\n"),
        "{built}"
    );
    let seal = commands("seal");
    let sealed: Vec<&str> = seal
        .iter()
        .filter_map(|args| args.get(1))
        .map(String::as_str)
        .collect();
    assert_eq!(sealed, ["seal", "validate"]);

    let package = files_of(&project.join("package")).into_iter();
    let package = package.fold(child(""), |all, (path, bytes)| all.with(&path, &bytes));
    package
        .clone()
        .signed(&acme())
        .unwrap()
        .write(&project.join("package"))
        .unwrap();
    let blog = shop.work().join("blog/repository");
    fs::create_dir_all(blog.parent().unwrap()).unwrap();
    fs::rename(shop.site(), &blog).unwrap();
    follow(&shop, "install");
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    let terms = fs::read_to_string(test_site().join("content/taxonomies/categories.toml")).unwrap();
    let news = format!("{terms}\n[[terms]]\npath = \"news\"\nname = \"News\"\n");
    let post = "---\ntitle: Pier\nauthor: ana\nstatus: published\ndate: 2026-12-19T00:00:00Z\n\
                categories: [news]\n---\nA new pier.\n";
    site.commit(
        "main",
        &[
            ("content/taxonomies/categories.toml", news.as_bytes()),
            ("content/posts/pier.md", post.as_bytes()),
        ],
    );
    add_to(&site);
    show(&site, package);
    let named = blocks(DOCS, "child").into_iter();
    let named = named
        .filter(|(name, _)| *name == "site.toml")
        .map(|(_, block)| block);
    assert_eq!(
        named.collect::<String>(),
        format!("[site]\ntheme = \"{CHILD}\"\n")
    );
    let server = Serving::start(&site, &["--development"]);
    let news = server.get("/category/news/");
    assert_eq!(news.header("x-whisper-template-theme"), Some(CHILD));
    let page = news.text();
    assert!(page.contains("What is new at the harbour"), "{page}");
    assert!(page.contains(">Pier</a>"), "{page}");
    let other = server.get("/category/boats/");
    assert_eq!(other.header("x-whisper-template-theme"), Some(DEFAULT));
    for page in [page, other.text()] {
        assert!(page.contains("Come and see us at the harbour."), "{page}");
        let (_, style) = page.split_once("href=\"/assets/harbour.css?v=").unwrap();
        let (version, _) = style.split_once('"').unwrap();
        let style = server.get(&format!("/assets/harbour.css?v={version}"));
        assert!(style.text().contains("--link: light-dark("));
    }
}

/// Each problem that the guide explains is one that `whisper` has.
#[test]
fn the_guide_explains_problems_that_exist() {
    let guides = [
        include_str!("../../../../docs/guide/extensions.md"),
        include_str!("../../../../docs/guide/configuration.md"),
        include_str!("../../../../docs/guide/templates.md"),
        include_str!("../../../../docs/guide/usage.md"),
    ];
    let column = crate::theme_docs::column_of(DOCS, "## When something does not fit", 0);
    let named: Vec<_> = column
        .into_iter()
        .flat_map(crate::theme_docs::codes)
        .collect();
    assert!(named.len() > 10, "{named:?}");
    for code in named {
        let code = format!("`{code}`");
        assert!(guides.iter().any(|guide| guide.contains(&code)), "{code}");
    }
}
