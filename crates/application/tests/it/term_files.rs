//! Contract tests of the term files of `content/taxonomies/` (specs/012-taxonomies research R2,
//! data-model.md `TERMS_SCHEMA`), through `check_content` with the fakes.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::path::{Path, PathBuf};

use application::configuration::{Node, Position, Problem, Value};
use application::content::{CheckedContent, FrontMatterFormat, MAX_TERMS_A_FILE, check_content};
use domain::configuration::TimeZoneName;
use domain::content::{TaxonomySlug, Term, TermDescription, TermId, TermName, TermPath};
use support::{abs, entry, table, text};
use testkit::content::sample_taxonomies;
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMetrics};

fn repository() -> &'static Path {
    Path::new(abs("/site/repository"))
}

fn content(path: &str) -> PathBuf {
    repository().join("content").join(path)
}

/// A `[[terms]]` table starting on `line`, its settings on the lines after.
pub(crate) fn term(line: u32, settings: &[(&str, Value)]) -> Node {
    let entries = settings
        .iter()
        .zip(line + 1..)
        .map(|((name, value), at)| entry(at, name, value.clone()))
        .collect();
    Node {
        position: Position::new(line, 1),
        value: table(entries),
    }
}

/// A term with a path and a name.
pub(crate) fn named(line: u32, path: &str, name: &str) -> Node {
    term(line, &[("path", text(path)), ("name", text(name))])
}

/// A term file whose `terms` are `tables`.
pub(crate) fn terms(tables: Vec<Node>) -> Node {
    Node {
        position: Position::new(1, 1),
        value: table(vec![entry(1, "terms", Value::Array(tables))]),
    }
}

/// A site holding, under `content/taxonomies/`, each file of `files` with its document.
pub(crate) fn site(front_matter: &FakeFrontMatter, files: Vec<(&str, Node)>) -> FakeContentFiles {
    with_term_files(FakeContentFiles::default(), front_matter, files)
}

/// `site`, with each file of `files` under `content/taxonomies/`, with its document.
pub(crate) fn with_term_files(
    site: FakeContentFiles,
    front_matter: &FakeFrontMatter,
    files: Vec<(&str, Node)>,
) -> FakeContentFiles {
    files.into_iter().fold(site, |site, (name, root)| {
        let text = format!("the terms of {name}\n");
        front_matter.register(FrontMatterFormat::Toml, &text, root);
        site.with_file(&content(&format!("taxonomies/{name}")), text)
    })
}

fn check(files: &FakeContentFiles, front_matter: &FakeFrontMatter) -> CheckedContent {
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
            taxonomies: &sample_taxonomies(),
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
    )
}

/// Every problem.
fn problems(checked: &CheckedContent) -> Vec<Problem> {
    checked
        .invalid
        .iter()
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect()
}

/// The problems of one file of `name` holding `root`, as (code, line, setting, help).
fn defects(name: &str, root: Node) -> Vec<(String, Option<u32>, Option<String>, String)> {
    let front_matter = FakeFrontMatter::default();
    let checked = check(&site(&front_matter, vec![(name, root)]), &front_matter);
    problems(&checked)
        .into_iter()
        .map(|p| {
            assert_eq!(p.file, content(&format!("taxonomies/{name}")));
            (
                p.code.as_str().to_owned(),
                p.position.map(|at| at.line),
                p.setting,
                p.help.unwrap_or_default(),
            )
        })
        .collect()
}

fn id(taxonomy: &str, path: &str) -> TermId {
    TermId::new(
        TaxonomySlug::new(taxonomy).unwrap(),
        TermPath::new(path).unwrap(),
    )
}

#[test]
fn a_term_file_defines_its_taxonomy_s_terms() {
    let front_matter = FakeFrontMatter::default();
    let categories = terms(vec![
        named(2, "guides", "Guides"),
        term(
            5,
            &[
                ("path", text("guides/rust")),
                ("name", text("Rust")),
                ("description", text("All about\nRust.")),
            ],
        ),
    ]);
    let tags = terms(vec![named(2, "release", "Release")]);
    let files = site(
        &front_matter,
        vec![("categories.toml", categories), ("tags.toml", tags)],
    );
    let checked = check(&files, &front_matter);
    assert_eq!(checked.invalid, None);
    let defined: Vec<Term> = checked
        .terms
        .terms(&TaxonomySlug::categories())
        .cloned()
        .collect();
    assert_eq!(
        defined,
        [
            Term::defined(
                id("categories", "guides"),
                TermName::new("Guides").unwrap(),
                None
            ),
            Term::defined(
                id("categories", "guides/rust"),
                TermName::new("Rust").unwrap(),
                Some(TermDescription::new("All about\nRust.").unwrap())
            ),
        ]
    );
    assert_eq!(checked.terms.terms(&TaxonomySlug::tags()).count(), 1);
}

#[test]
fn an_empty_term_file_defines_nothing() {
    let front_matter = FakeFrontMatter::default();
    let empty = Node {
        position: Position::new(1, 1),
        value: table(Vec::new()),
    };
    let checked = check(
        &site(&front_matter, vec![("tags.toml", empty)]),
        &front_matter,
    );
    assert_eq!(checked.invalid, None);
    assert_eq!(checked.terms.terms(&TaxonomySlug::tags()).count(), 0);
}

#[test]
fn the_settings_of_a_term_file_are_checked() {
    let found = defects(
        "tags.toml",
        Node {
            position: Position::new(1, 1),
            value: table(vec![entry(1, "term", text("x"))]),
        },
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "unknown-setting");
    assert!(found[0].3.contains("did you mean `terms`?"), "{found:?}");
    let found = defects(
        "tags.toml",
        Node {
            position: Position::new(1, 1),
            value: table(vec![entry(1, "terms", text("release"))]),
        },
    );
    assert_eq!(found[0].0, "wrong-type");
    assert!(found[0].3.contains("[[terms]]"), "{found:?}");
    let mixed = terms(vec![
        named(2, "a", "A"),
        Node {
            position: Position::new(5, 1),
            value: text("b"),
        },
    ]);
    let found = defects("tags.toml", mixed);
    assert_eq!(found[0].0, "wrong-type");
    assert!(found[0].3.contains("[[terms]]"), "{found:?}");
}

/// What was found is quoted, unless it is nothing.
#[test]
fn a_wrong_value_of_a_term_is_quoted() {
    let front_matter = FakeFrontMatter::default();
    let root = terms(vec![named(2, "Guides", "Guides"), named(5, "ok", "")]);
    let files = site(&front_matter, vec![("categories.toml", root)]);
    let found = problems(&check(&files, &front_matter));
    let quoted: Vec<_> = { found.iter() }
        .map(|one| one.message.contains("(found "))
        .collect();
    assert_eq!(quoted, [true, false], "{found:?}");
    assert!(found[0].message.ends_with("(found `Guides`)"));
}

#[test]
fn each_term_needs_a_path_and_a_name_and_nothing_else() {
    let found = defects(
        "categories.toml",
        terms(vec![
            term(2, &[("name", text("No path"))]),
            term(5, &[("path", text("no-name"))]),
            term(
                8,
                &[
                    ("path", text("a")),
                    ("nmae", text("A")),
                    ("colour", text("red")),
                ],
            ),
        ]),
    );
    let codes: Vec<(&str, Option<&str>)> = found
        .iter()
        .map(|(code, _, setting, _)| (code.as_str(), setting.as_deref()))
        .collect();
    assert_eq!(
        codes,
        // In position order; a missing setting has none, so comes last.
        [
            ("unknown-setting", Some("nmae")),
            ("unknown-setting", Some("colour")),
            ("missing-setting", Some("path")),
            ("missing-setting", Some("name")),
            ("missing-setting", Some("name")),
        ]
    );
    assert!(found[0].3.contains("did you mean `name`?"), "{found:?}");
    assert!(found.iter().all(|(_, _, _, help)| !help.is_empty()));
}

#[test]
fn every_value_of_a_term_is_checked_where_it_is() {
    let deep = ["a"; TermPath::MAX_DEPTH + 1].join("/");
    let found = defects(
        "categories.toml",
        terms(vec![
            named(2, "Guides", "Guides"),
            named(5, &deep, "Deep"),
            named(8, "a//b", "Empty"),
            named(11, "ok", ""),
            term(
                14,
                &[
                    ("path", text("fine")),
                    ("name", text("Fine")),
                    ("description", text("\u{7}")),
                ],
            ),
            term(18, &[("path", Value::Integer(1)), ("name", text("One"))]),
        ]),
    );
    let summary: Vec<(&str, Option<u32>, &str)> = found
        .iter()
        .map(|(code, line, _, help)| (code.as_str(), *line, help.as_str()))
        .collect();
    assert_eq!(summary.len(), 6, "{found:?}");
    assert_eq!(
        summary[0],
        ("invalid-value", Some(3), "use `guides` for that slug")
    );
    assert_eq!(
        summary[1],
        ("invalid-value", Some(6), "use a path of at most 10 slugs")
    );
    assert_eq!(summary[2].1, Some(9));
    assert!(summary[2].2.contains("separated by `/`"), "{found:?}");
    assert_eq!(summary[3].1, Some(13));
    assert!(summary[3].2.contains("1–200 characters"), "{found:?}");
    assert_eq!(summary[4].1, Some(17));
    assert!(summary[4].2.contains("plain text"), "{found:?}");
    assert_eq!((summary[5].0, summary[5].1), ("wrong-type", Some(19)));
}

#[test]
fn a_file_defines_at_most_10000_terms() {
    let tables = |count: usize| {
        let all = (0..count).map(|n| named(2, &format!("t{n}"), "T"));
        terms(all.collect())
    };
    assert_eq!(defects("tags.toml", tables(MAX_TERMS_A_FILE)), []);
    let found = defects("tags.toml", tables(MAX_TERMS_A_FILE + 1));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "invalid-value");
    assert!(found[0].3.contains("remove unused ones"), "{found:?}");
}

#[test]
fn a_term_file_that_is_not_toml_or_not_utf8_is_refused() {
    let front_matter = FakeFrontMatter::default().with_errors(
        FrontMatterFormat::Toml,
        "broken\n",
        vec![(Position::new(1, 7), "expected `=`".to_owned())],
    );
    let files = FakeContentFiles::default()
        .with_file(&content("taxonomies/tags.toml"), "broken\n")
        .with_file(&content("taxonomies/categories.toml"), vec![0xff, 0xfe]);
    let found = problems(&check(&files, &front_matter));
    let codes: Vec<(&str, Option<u32>)> = found
        .iter()
        .map(|p| (p.code.as_str(), p.position.map(|at| at.line)))
        .collect();
    assert_eq!(codes, [("not-utf8", None), ("syntax", Some(1))]);
    assert!(found.iter().all(|p| p.help.is_some()));
}

#[test]
fn only_term_files_of_declared_taxonomies_may_be_in_the_folder() {
    let front_matter = FakeFrontMatter::default();
    let files = FakeContentFiles::default()
        .with_file(&content("taxonomies/categorie.toml"), "x")
        .with_file(&content("taxonomies/colours.toml"), "x")
        .with_file(&content("taxonomies/Tags.toml"), "x")
        .with_file(&content("taxonomies/notes.txt"), "x")
        .with_file(&content("taxonomies/more/tags.toml"), "x")
        .with_link(&content("taxonomies/series.toml"));
    let found = problems(&check(&files, &front_matter));
    let summary: Vec<(String, &str, String)> = found
        .iter()
        .map(|p| {
            let name = p.file.strip_prefix(content("taxonomies")).unwrap();
            (
                name.to_string_lossy().replace('\\', "/"),
                p.code.as_str(),
                p.help.clone().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(summary.len(), 6, "{summary:?}");
    assert!(summary.iter().all(|(_, code, help)| {
        ["unexpected-file", "is-link"].contains(code) && !help.is_empty()
    }));
    let help = |name: &str| {
        summary
            .iter()
            .find(|(file, _, _)| file == name)
            .map(|(_, _, help)| help.clone())
            .unwrap()
    };
    assert_eq!(help("categorie.toml"), "did you mean `categories.toml`?");
    assert!(help("colours.toml").contains("[taxonomies.colours]"));
    assert!(help("notes.txt").contains("move it out"));
    assert!(help("more/tags.toml").contains("move it out"));
}
