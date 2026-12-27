//! The `TemplateEngine` conformance suite: the fake passes it, and one that breaks each rule does
//! not.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::cell::Cell;
use std::path::Path;

use application::configuration::ProblemCode;
use application::templates::{
    FieldRead, RenderSettings, TemplateEngine, TemplateProblem, TemplateSource,
};
use domain::configuration::TimeZoneName;
use domain::template::{RenderFailure, RenderReason, TemplateLanguage, TemplateName, Value};
use testkit::conformance::template_engine;
use testkit::fakes::{FakeCompiled, FakeTemplates};

/// The rule a [`Broken`] fake breaks.
#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Empty,
    Order,
    Plain,
    Missing,
    Encoding,
    Pure,
    Asset,
    Has,
    Parts,
    Original,
    Fields,
}

/// The fake, but for one rule.
struct Broken {
    rule: Rule,
    calls: Cell<u32>,
}

impl TemplateEngine for Broken {
    type Templates = (FakeCompiled, Vec<TemplateName>, u32);

    fn compile(
        &self,
        language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
        assets: &[&str],
    ) -> Result<Self::Templates, Vec<TemplateProblem>> {
        self.calls.set(self.calls.get() + 1);
        if self.rule == Rule::Encoding {
            let plain: Vec<_> = sources
                .iter()
                .map(|source| TemplateSource {
                    text: b"x",
                    ..*source
                })
                .collect();
            return self.compile_names(language, &plain, assets);
        }
        if self.rule == Rule::Original {
            let own: Vec<_> = sources
                .iter()
                .map(|source| TemplateSource {
                    original: false,
                    ..*source
                })
                .collect();
            return self.compile_names(language, &own, assets);
        }
        if self.rule == Rule::Empty && sources.is_empty() {
            return Err(Vec::new());
        }
        self.compile_names(language, sources, assets)
    }

    fn render(
        &self,
        templates: &Self::Templates,
        name: &TemplateName,
        context: &Value,
        settings: &RenderSettings<'_>,
        out: &mut String,
    ) -> Result<(), RenderFailure> {
        match self.rule {
            Rule::Plain if templates.1.contains(name) => {
                out.clear();
                out.push_str("<p>Plain &amp; simple</p>\n");
                Ok(())
            }
            Rule::Missing if !templates.1.contains(name) => Err(RenderFailure {
                reason: RenderReason::WrongKind,
                template: name.clone(),
                original: false,
                line: 0,
                column: 0,
            }),
            Rule::Pure if templates.2 > 2 => {
                out.push('!');
                Ok(())
            }
            _ => FakeTemplates::default().render(&templates.0, name, context, settings, out),
        }
    }

    fn names<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName> {
        templates.1.iter()
    }

    fn has(&self, templates: &Self::Templates, name: &TemplateName) -> bool {
        self.rule == Rule::Has || templates.1.contains(name)
    }

    fn parts<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName> {
        let broken = self.rule == Rule::Parts;
        templates.1.iter().filter(move |_| broken)
    }

    fn fields_read(&self, templates: &Self::Templates, value: &str) -> Vec<FieldRead> {
        let value = if self.rule == Rule::Fields {
            "site"
        } else {
            value
        };
        FakeTemplates::default().fields_read(&templates.0, value)
    }

    fn never_named<'w>(&self, templates: &Self::Templates, words: &[&'w str]) -> Vec<&'w str> {
        if self.rule == Rule::Fields {
            return words.to_vec();
        }
        FakeTemplates::default().never_named(&templates.0, words)
    }
}

impl Broken {
    /// The fake's templates, with their names in the order of `sources` when the rule is
    /// [`Rule::Order`], and the number of this compilation.
    fn compile_names(
        &self,
        language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
        assets: &[&str],
    ) -> Result<<Self as TemplateEngine>::Templates, Vec<TemplateProblem>> {
        let own = sources.iter().filter(|source| !source.original);
        let mut names: Vec<_> = own.map(|source| source.name.clone()).collect();
        if self.rule != Rule::Order {
            names.sort();
        }
        let assets = if self.rule == Rule::Asset {
            &["a.png", "img/a.png"]
        } else {
            assets
        };
        FakeTemplates::default()
            .compile(language, sources, assets)
            .map(|compiled| (compiled, names, self.calls.get()))
    }
}

#[test]
fn the_fake_honors_the_contract() {
    assert_eq!(template_engine::check(&FakeTemplates::default()), Ok(()));
}

#[test]
fn each_broken_rule_is_named() {
    for (rule, part) in [
        (Rule::Empty, "1: a theme without templates"),
        (Rule::Order, "2: the names"),
        (Rule::Plain, "3: a template without tags"),
        (Rule::Missing, "4: a name that the theme does not have"),
        (Rule::Encoding, "5: a template that is not UTF-8"),
        (Rule::Pure, "6: compiling and rendering twice"),
        (Rule::Asset, "7: `asset` gives the address"),
        (Rule::Has, "8: a theme has the templates"),
        (Rule::Parts, "9: templates that name no others"),
        (Rule::Original, "10: a parent's own template"),
        (Rule::Fields, "11: the fields of a value"),
    ] {
        let broken = Broken {
            rule,
            calls: Cell::new(0),
        };
        let message = template_engine::check(&broken).expect_err(part);
        assert!(message.contains(part), "{part}: {message}");
    }
}

/// A template's name.
fn name(text: &str) -> TemplateName {
    TemplateName::new(text).unwrap()
}

#[test]
fn the_fake_renders_what_it_is_told_and_records_what_it_compiled() {
    let (post, page) = (name("post"), name("page"));
    let fake = FakeTemplates::default()
        .rendering(&post, "<h1>Fixed</h1>")
        .failing(&page, RenderReason::TooMuchWork);
    let file = Path::new("templates/post.html");
    let sources = [
        TemplateSource {
            name: &post,
            file,
            text: b"{{ title }}",
            original: false,
        },
        TemplateSource {
            name: &page,
            file,
            text: b"",
            original: false,
        },
    ];
    let compiled = fake
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .unwrap();
    let mut out = String::new();
    let zone = TimeZoneName::utc();
    fake.render(
        &compiled,
        &post,
        &Value::fields([]),
        &RenderSettings::new(&zone),
        &mut out,
    )
    .unwrap();
    assert_eq!(out, "<h1>Fixed</h1>");
    let failed = fake
        .render(
            &compiled,
            &page,
            &Value::fields([]),
            &RenderSettings::new(&zone),
            &mut out,
        )
        .unwrap_err();
    assert_eq!(
        (failed.reason, failed.template, failed.line, failed.column),
        (RenderReason::TooMuchWork, page.clone(), 1, 1)
    );
    assert_eq!(fake.compiled(), [vec![page, post]]);
}

#[test]
fn the_fake_finds_the_problems_it_is_told_of() {
    let post = name("post");
    let fake = FakeTemplates::default()
        .finding(&post, ProblemCode::TemplateSyntax, 2, 5)
        .finding(&name("other"), ProblemCode::TemplateMissing, 1, 1);
    let file = Path::new("templates/post.html");
    let sources = [TemplateSource {
        name: &post,
        file,
        text: b"{{",
        original: false,
    }];
    let problems = fake
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .unwrap_err();
    let found: Vec<_> = problems
        .iter()
        .map(|problem| {
            (
                problem.code,
                problem.line,
                problem.column,
                problem.file.as_path(),
            )
        })
        .collect();
    assert_eq!(found, [(ProblemCode::TemplateSyntax, 2, 5, file)]);
    assert_eq!(fake.compiled(), Vec::<Vec<TemplateName>>::new());
}

#[test]
fn the_rules_of_jinja_find_an_engine_without_the_language() {
    let verbatim = template_engine::check_jinja(&FakeTemplates::default()).unwrap_err();
    assert!(
        verbatim.contains("a value is shown escaped: gave Ok(\"<p>{{ title }}</p>\")"),
        "{verbatim}"
    );
    let refusing =
        FakeTemplates::default().finding(&name("page"), ProblemCode::TemplateSyntax, 1, 1);
    let refused = template_engine::check_jinja(&refusing).unwrap_err();
    assert!(
        refused.contains("a value is shown escaped: gave Err(\"[TemplateProblem"),
        "{refused}"
    );
}

#[test]
fn the_problems_of_jinja_find_an_engine_that_finds_none() {
    let message = template_engine::check_problems(&FakeTemplates::default()).unwrap_err();
    assert!(
        message.contains("a tag that is not closed: gave Err(())"),
        "{message}"
    );
    assert!(
        !message.contains("every template of a theme that compiles renders"),
        "{message}"
    );
}

#[test]
fn the_limits_find_an_engine_without_limits() {
    let message = template_engine::check_limits(&FakeTemplates::default()).unwrap_err();
    for rule in [
        "a page of more than 8388608 bytes is too large",
        "a page of 8,300,000 bytes renders",
        "loops that would run for long are too much work",
        "a range of more than 10000 numbers is too much work",
        "renderings at the same time are each their own",
    ] {
        assert!(message.contains(rule), "{rule}: {message}");
    }
    let refusing =
        FakeTemplates::default().finding(&name("page"), ProblemCode::TemplateSyntax, 1, 1);
    let refused = template_engine::check_limits(&refusing).unwrap_err();
    assert!(refused.starts_with("[TemplateProblem"), "{refused}");
}

#[test]
fn the_rules_of_child_themes_find_an_engine_that_cannot_name_a_parent() {
    let message = template_engine::check_child(&FakeTemplates::default()).unwrap_err();
    for rule in [
        "a partial wraps the parent's",
        "an original that is not there",
        "only originals that are named count",
    ] {
        assert!(message.contains(rule), "{rule}: {message}");
    }
}
