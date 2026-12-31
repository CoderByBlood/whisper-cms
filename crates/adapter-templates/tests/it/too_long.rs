//! Rendering a theme's templates, and templates that work too long.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::path::PathBuf;

use adapter_templates::{Compiled, Templates};
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::template::{RenderReason, TemplateLanguage, TemplateName, Value};
use testkit::blog::Theme;

/// The compiled templates of `theme`.
pub fn compiled(theme: Theme<'_>) -> Compiled {
    let names: Vec<(TemplateName, PathBuf, &str)> = theme
        .iter()
        .map(|(name, text)| {
            let name = TemplateName::new(name).unwrap();
            let file = PathBuf::from(name.file());
            (name, file, *text)
        })
        .collect();
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    Templates
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .unwrap()
}

/// Renders `name` of `templates` with `context`.
pub fn render(templates: &Compiled, name: &str, context: &Value) -> Result<String, RenderReason> {
    let mut out = String::new();
    Templates
        .render(
            templates,
            &TemplateName::new(name).unwrap(),
            context,
            &RenderSettings::new(&TimeZoneName::utc()),
            &mut out,
        )
        .map(|()| out)
        .map_err(|failure| failure.reason)
}

/// Templates that do all the work they may, each by another way.
pub const TOO_LONG: Theme<'static> = &[
    (
        "loops",
        "{% for a in range(10000) %}{% for b in range(10000) %}{% endfor %}{% endfor %}",
    ),
    (
        "writes",
        "{% for a in range(10000) %}{% for b in range(10000) %}{{ b }}{% endfor %}{% endfor %}",
    ),
    (
        "filters",
        "{% for a in range(10000) %}{% for b in range(10000) %}{{ a ~ b|upper|lower }}{% endfor %}{% endfor %}",
    ),
];
