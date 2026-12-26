//! A test of a plugin's components: they are shown as on a site that has this plugin alone, and none of its code runs
//! (specs/036-content-components contracts/sdk.md).

use std::path::Path;

use domain::component::Components;
use domain::configuration::TimeZoneName;
use domain::content::{LinkTarget, PatternName};
use domain::extension::Manifest;
use domain::extension::trial::{ComponentUse, Difference};
use domain::html::{AddressUse, PermittedHtml};

use crate::components::told;
use crate::markup::{ContentMarkup, LinkAnswer, MarkupRules, Source};

/// The file that the Markdown of a test is taken to be in.
const FILE: &str = "content/posts/test.md";

/// The addresses of a site that has every file.
struct MadeUp;

impl Source for MadeUp {
    fn address(&mut self, _: Option<&PatternName>, written: &str, used: AddressUse) -> LinkAnswer {
        match LinkTarget::in_file(FILE, written, used) {
            Err(error) => LinkAnswer::Refused(error.to_string()),
            Ok(LinkTarget::ContentFile { path, suffix }) => {
                let name = path.as_str().rsplit('/').next().unwrap_or_default();
                let name = name.strip_suffix(".md").unwrap_or(name);
                LinkAnswer::Leads(format!("/{name}/{suffix}"))
            }
            Ok(LinkTarget::Media { path, suffix }) => LinkAnswer::Leads(format!("/{path}{suffix}")),
            Ok(_) => LinkAnswer::Leads(written.to_owned()),
        }
    }

    fn pattern(&mut self, _: &PatternName) -> Option<String> {
        None
    }
}

/// How what `markup` makes of `test`, with the components of the plugin that `manifest` describes, differs from what
/// the test expects.
pub(super) fn compared(
    markup: &impl ContentMarkup,
    manifest: &Manifest,
    test: &ComponentUse,
) -> Vec<Difference> {
    let components = Components::new([(manifest.id().clone(), manifest.components.clone())]);
    let (html, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let rules = MarkupRules {
        html: &html,
        components: Some((&components, &zone)),
    };
    match markup.render(&test.body, rules, MadeUp) {
        Ok(rendered) => {
            let problems = rendered.problems.into_iter().map(|problem| {
                let problem = told((Path::new(FILE), 0), problem, &components, &<_>::default());
                (problem.code.as_str(), problem.message)
            });
            let problems: Vec<_> = problems.collect();
            test.compare(&rendered.content.html, &problems)
        }
        Err(excess) => vec![Difference {
            field: "component".to_owned(),
            expected: "Markdown that a site takes".to_owned(),
            found: format!("a body that {excess}"),
        }],
    }
}
