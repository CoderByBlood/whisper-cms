//! The problems of templates as problems of files (specs/023-template-engine/contracts/library-api.md).

use std::path::Path;

use application::configuration::{Position, Problem, ProblemCode};
use application::templates::TemplateProblem;

/// A problem of `templates/post.html` at `line` and `column`.
fn at(line: u32, column: u32) -> TemplateProblem {
    TemplateProblem {
        code: ProblemCode::TemplateUnsafePlace,
        file: Path::new("templates/post.html").to_path_buf(),
        line,
        column,
        message: "a value inside `<script>`".to_owned(),
        help: Some("move it into an attribute".to_owned()),
    }
}

#[test]
fn a_template_problem_is_a_problem_at_its_place() {
    let problem = Problem::from(at(3, 7));
    assert_eq!(problem.code, ProblemCode::TemplateUnsafePlace);
    assert_eq!(problem.file, Path::new("templates/post.html"));
    assert_eq!(problem.position, Some(Position::new(3, 7)));
    assert_eq!(problem.message, "a value inside `<script>`");
    assert_eq!(problem.help.as_deref(), Some("move it into an attribute"));
    assert_eq!(problem.setting, None);
    assert_eq!(problem.expected, None);
}

#[test]
fn a_problem_of_the_whole_file_has_no_place() {
    assert_eq!(Problem::from(at(0, 0)).position, None);
    // A line without a column is at its start.
    assert_eq!(Problem::from(at(2, 0)).position, Some(Position::new(2, 1)));
}

#[test]
fn every_template_code_is_named_as_the_research_says() {
    let codes = [
        (ProblemCode::TemplateSyntax, "template-syntax"),
        (ProblemCode::TemplateUnknownTag, "template-unknown-tag"),
        (ProblemCode::TemplateUnsafePlace, "template-unsafe-place"),
        (ProblemCode::TemplateUnsafeOutput, "template-unsafe-output"),
        (ProblemCode::TemplateBranches, "template-branches"),
        (ProblemCode::TemplateMissing, "template-missing"),
        (ProblemCode::TemplateCircle, "template-circle"),
        (ProblemCode::TemplateBlockTwice, "template-block-twice"),
        (ProblemCode::TemplateTooDeep, "template-too-deep"),
        (ProblemCode::TemplateTooLarge, "template-too-large"),
        (ProblemCode::TemplateTooMany, "template-too-many"),
        (ProblemCode::TemplateEncoding, "template-encoding"),
        (ProblemCode::TemplateNotHtml, "template-not-html"),
        (ProblemCode::FeedTemplate, "feed-template"),
        (ProblemCode::TemplateAssetMissing, "template-asset-missing"),
        (ProblemCode::AssetType, "asset-type"),
        (ProblemCode::TemplateLanguage, "template-language"),
    ];
    for (code, name) in codes {
        assert_eq!(code.as_str(), name);
        assert_eq!(code.to_string(), name);
    }
}
