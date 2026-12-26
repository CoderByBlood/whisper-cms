//! A template context written in TOML (specs/023-template-engine research R4,
//! contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::path::Path;

use adapter_config::template_context;
use application::configuration::{Invalid, ProblemCode};
use domain::html::RenderedContent;
use domain::template::{CleanedHtml, Decimal, Value};

const FILE: &str = "context.toml";

/// HTML as the markup port would give it back.
fn cleaned(html: &str) -> CleanedHtml {
    CleanedHtml::from(RenderedContent {
        html: html.to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    })
}

/// The context of `text`, with HTML that is cleaned by wrapping it in `<p>`, and the texts that
/// were cleaned.
fn read(text: &str) -> (Result<Value, Invalid>, Vec<String>) {
    let asked = RefCell::new(Vec::new());
    let context = template_context(Path::new(FILE), text, |html| {
        asked.borrow_mut().push(html.to_owned());
        if html.contains("<script>") {
            Err((
                ProblemCode::HtmlNotPermitted,
                "`<script>` is not permitted".to_owned(),
            ))
        } else {
            Ok(cleaned(&format!("<p>{html}</p>")))
        }
    });
    (context, asked.into_inner())
}

/// The code, line, and column of every problem of `invalid`.
fn spots(invalid: &Invalid) -> Vec<(ProblemCode, u32, u32)> {
    let files = invalid.files.iter();
    files
        .flat_map(|(file, problems)| {
            assert_eq!(file, Path::new(FILE));
            problems.iter().map(|problem| {
                let at = problem.position.unwrap();
                (problem.code, at.line, at.column)
            })
        })
        .collect()
}

#[test]
fn every_kind_of_value_is_read() {
    let text = "title = \"Tom & <b>Jerry</b>\"\ncount = 3\nprice = 2.5\nshown = true\n\
                date = 2026-03-01T23:30:00Z\ntags = [\"a\", 1]\n\n[post]\nname = \"Hi\"\n\
                [[related]]\nurl = \"/a/\"\n";
    let (context, asked) = read(text);
    let expected = Value::fields([
        ("title", Value::text("Tom & <b>Jerry</b>")),
        ("count", Value::Integer(3)),
        ("price", Value::Decimal(Decimal::new(2.5).unwrap())),
        ("shown", Value::Bool(true)),
        ("date", Value::text("2026-03-01T23:30:00Z")),
        ("tags", Value::list([Value::text("a"), Value::Integer(1)])),
        ("post", Value::fields([("name", Value::text("Hi"))])),
        (
            "related",
            Value::list([Value::fields([("url", Value::text("/a/"))])]),
        ),
    ]);
    assert_eq!(context, Ok(expected));
    assert_eq!(asked, Vec::<String>::new(), "no text is taken for HTML");
    assert_eq!(read("").0, Ok(Value::fields([])));
}

#[test]
fn a_table_of_one_html_text_is_cleaned_html() {
    let (context, asked) = read("[post]\nbody = { \"$html\" = \"<b>x</b>\" }\n");
    let body = Value::Html(cleaned("<p><b>x</b></p>"));
    assert_eq!(
        context,
        Ok(Value::fields([("post", Value::fields([("body", body)]))]))
    );
    assert_eq!(asked, ["<b>x</b>"]);
}

#[test]
fn every_problem_is_told_with_its_line_and_column() {
    let text = "a = { \"$html\" = 1 }\nb = { \"$html\" = \"x\", other = 1 }\n\
                c = { \"$html\" = \"<script>x</script>\" }\nd = inf\nlist = [nan]\n";
    let (context, asked) = read(text);
    assert_eq!(
        spots(&context.unwrap_err()),
        [
            (ProblemCode::WrongType, 1, 17),
            (ProblemCode::InvalidValue, 2, 5),
            (ProblemCode::HtmlNotPermitted, 3, 17),
            (ProblemCode::InvalidValue, 4, 5),
            (ProblemCode::InvalidValue, 5, 9),
        ]
    );
    assert_eq!(asked, ["<script>x</script>"]);
    let (context, _) = read("a = \nb = [1,\n");
    let syntax = spots(&context.unwrap_err());
    assert!(
        syntax
            .iter()
            .all(|(code, _, _)| *code == ProblemCode::Syntax),
        "{syntax:?}"
    );
    assert_eq!(syntax.first().map(|(_, line, _)| *line), Some(1));
}

#[test]
fn every_problem_has_a_message_and_help() {
    let (context, _) = read("a = { \"$html\" = 1 }\nb = { \"$html\" = \"<script>\" }\nd = inf\n");
    let invalid = context.unwrap_err();
    for (_, problems) in &invalid.files {
        for problem in problems.iter() {
            assert_ne!(problem.message, "");
            assert!(problem.help.is_some(), "{problem:?}");
        }
    }
}
