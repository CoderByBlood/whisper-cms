//! Contract tests of the patterns of a site: their files, what is wrong with them and with their uses
//! (specs/036-content-components contracts/configuration.md, US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::content::{Formats, SiteRules, check_content};
use application::markup::{ContentMarkup as _, LinkAnswer, MarkupRules, UseFault};
use domain::configuration::TimeZoneName;
use domain::html::PermittedHtml;
use testkit::components::of_plugins;
use testkit::fakes::{FakeContentFiles, FakeMarkup, FakeMetrics};

use crate::component_review::{Uses, line};
use crate::history::{History, SITE, settings};

/// What refuses a commit with `files`.
fn refused(files: &[(&str, &str)]) -> Vec<String> {
    let uses = Uses::of(files);
    let invalid = uses.checked.invalid.unwrap();
    let problems = invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter());
    problems.map(line).collect()
}

const FINE: (&str, &str) = ("patterns/opening-hours.md", "Open *every* day.\n");

/// Files and names.
#[test]
fn only_bodies_with_names_are_patterns() {
    let uses = Uses::of(&[
        FINE,
        ("patterns/a.md", ""),
        ("patterns/rule.md", "---\n\nA rule.\n"),
        ("posts/a.md", "<use-pattern name=\"a\" />\n"),
    ]);
    assert!(uses.checked.invalid.is_none(), "{:?}", uses.checked.invalid);
    let names: Vec<_> = uses
        .checked
        .patterns
        .keys()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, ["a", "opening-hours", "rule"]);
    assert_eq!(uses.checked.set.items().count(), 1);

    let place = "only `<name>.md` files may be in `content/patterns/` | give it a name such as `opening-hours.md`";
    let name = " | rename it to small letters, digits, and `-`, such as `opening-hours.md`";
    // A name that starts with a dot is passed over, as everywhere in `content/`.
    assert!(
        Uses::of(&[("patterns/.md", "x\n"), FINE])
            .checked
            .invalid
            .is_none()
    );
    for (path, expected) in [
        ("patterns/hours.txt", place),
        ("patterns/deep/hours.md", place),
        ("patterns/Hours.md", name),
        ("patterns/two words.md", name),
    ] {
        let found = Uses::of(&[(path, "x\n"), FINE]).checked.invalid.unwrap();
        let problems: Vec<_> = found
            .files
            .iter()
            .flat_map(|(_, problems)| problems.iter())
            .collect();
        assert_eq!(problems.len(), 1, "{path}: {problems:?}");
        let told = problems
            .iter()
            .map(|one| format!("{} | {}", one.message, one.help.as_deref().unwrap()));
        assert!(
            told.collect::<String>().contains(expected),
            "{path}: {problems:?}"
        );
    }
}

/// What is wrong with a pattern itself refuses the commit, as with the body of an item.
#[test]
fn a_pattern_is_checked_as_a_body() {
    let front_matter = "a pattern has no front matter: it is a part of the items that show it | delete the lines from \
                        the first `---` or `+++` to the second";
    for (body, expected) in [
        (
            "---\ntitle: x\n---\nx\n",
            format!("content/patterns/bad.md:1:1 pattern-front-matter {front_matter}"),
        ),
        (
            "+++\ntitle = \"x\"\n+++\n",
            format!("content/patterns/bad.md:1:1 pattern-front-matter {front_matter}"),
        ),
        (
            "x\n\n[a](../posts/gone.md)\n",
            "content/patterns/bad.md:3:1 unknown-link the link names no item of the site | check the path; it starts \
             from this file's folder"
                .to_owned(),
        ),
        ("<button>x</button>\n", "content/patterns/bad.md:1:1 html-not-permitted `<button>` is not permitted".to_owned()),
    ] {
        let found = refused(&[("patterns/bad.md", body), FINE]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found.iter().all(|one| one.starts_with(&expected)), "{found:?}\n{expected}");
    }
    // Text that is none.
    let large = format!("---\n{}\n", "x".repeat(2 << 20));
    assert_eq!(refused(&[("patterns/large.md", &large)]).len(), 1);
}

/// The place of a mistake is that of the use; a mistake in a pattern is one of the pattern.
#[test]
fn wrong_uses_of_patterns_are_told_where_they_are_and_do_not_refuse_a_commit() {
    let uses = Uses::of(&[
        FINE,
        ("patterns/one.md", "<use-pattern name=\"two\" />\n"),
        ("patterns/two.md", "x\n\n<use-pattern name=\"three\" />\n"),
        ("patterns/three.md", "<use-pattern name=\"one\" />\n"),
        ("patterns/wrong.md", "<acme-shop-facts />\n"),
        (
            "posts/a.md",
            "<use-pattern name=\"opening-hour\" />\n<use-pattern name=\"nothing\" />\n<use-pattern />\n\
             <use-pattern name=\"Not one\" />\n<use-pattern name=\"wrong\" />\n<use-pattern name=\"one\" />\n\
             <use-pattern name=\"wrong\" kind=\"x\" />\n",
        ),
    ]);
    assert!(uses.checked.invalid.is_none(), "{:?}", uses.checked.invalid);
    let (errors, notices) = uses.told();
    let named = "unknown-pattern `<use-pattern>` does not have the name of a pattern | write the name of a file in \
                 `content/patterns/`, without `.md`: `<use-pattern name=\"…\" />`";
    let away = "| take one of these uses away";
    assert_eq!(
        errors,
        [
            format!("content/patterns/one.md:1:1 pattern-loop the pattern shows itself: two → three → one → two {away}"),
            format!("content/patterns/three.md:1:1 pattern-loop the pattern shows itself: one → two → three → one {away}"),
            format!("content/patterns/two.md:3:1 pattern-loop the pattern shows itself: three → one → two → three {away}"),
            "content/patterns/wrong.md:1:1 missing-value `time` of `<acme-shop-facts>` is required | it can be: whole \
             number, from 1 to 100"
                .to_owned(),
            "content/posts/a.md:7:1 unknown-pattern there is no pattern `opening-hour` | did you mean `opening-hours`?"
                .to_owned(),
            "content/posts/a.md:8:1 unknown-pattern there is no pattern `nothing` | add the file \
             `content/patterns/nothing.md`, or take the tag away"
                .to_owned(),
            format!("content/posts/a.md:9:1 {named}"),
            format!("content/posts/a.md:10:1 {named}"),
            format!("content/posts/a.md:12:1 pattern-loop the pattern shows itself: one → two → three → one {away}"),
            "content/posts/a.md:13:1 unknown-value `<use-pattern>` has no value `kind` | take it away, or write `name`"
                .to_owned(),
        ]
    );
    assert_eq!(
        notices,
        [
            "content/patterns/opening-hours.md unused-pattern nothing shows the pattern `opening-hours` | write \
             `<use-pattern name=\"opening-hours\" />` where it belongs, or delete it"
        ]
    );
}

/// A file that is no text, or cannot be read, refuses the commit too.
#[test]
fn a_pattern_that_cannot_be_read_is_told() {
    let top = Path::new("/work/example");
    let file = top.join("content/patterns/hours.md");
    let bad = FakeContentFiles::default().with_file(&file, b"Open \xff\n");
    let gone = FakeContentFiles::default()
        .with_folder(&top.join("content/patterns"))
        .with_unreadable(&file, "denied");
    // More than a file of content can have.
    let long = FakeContentFiles::default().with_file(&file, vec![b'a'; 17 << 20]);
    for (files, code) in [(bad, "not-utf8"), (gone, "unreadable"), (long, "too-large")] {
        let history = History::of(&[]);
        let formats = Formats {
            front_matter: &history.front_matter,
            markup: &FakeMarkup,
        };
        let site = settings(SITE);
        let rules = SiteRules::of(&site);
        let checked = check_content(&files, formats, &FakeMetrics::default(), top, rules, None);
        let invalid = checked.invalid.unwrap();
        let problems = { invalid.files.iter() }.flat_map(|(_, problems)| problems.iter());
        let codes: Vec<_> = problems.map(|one| one.code.to_string()).collect();
        assert_eq!(codes, [code]);
        assert_eq!(checked.patterns.len(), 0);
    }
}

/// What only answers addresses has no patterns.
#[test]
fn a_function_is_a_source_without_patterns() {
    let (html, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let shop = of_plugins(&["acme/shop"]);
    let rules = MarkupRules {
        html: &html,
        components: Some((&shop, &zone)),
    };
    let body = "<use-pattern name=\"hours\" />\n";
    let rendered = FakeMarkup.render(body, rules, |_: &str, _| LinkAnswer::Nowhere);
    let faults: Vec<_> = { rendered.unwrap().problems.into_iter() }
        .map(|one| one.fault)
        .collect();
    assert_eq!(faults, [UseFault::NoPattern]);
}
