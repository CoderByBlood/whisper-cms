//! What nobody thought of: in the pages of rough random templates that the guard accepts, a browser finds the
//! same code whatever the values are (specs/089-page-feed-repairs SC-002, FR-008).

use std::ops::Range;
use std::path::Path;

use adapter_templates::Templates;
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::template::{TemplateLanguage, TemplateName, Value};
use testkit::random_templates::{Rough, code, rough};

/// The page of `theme` with its hostile values and with its plain ones; `None` when it is refused.
fn pages(theme: &Rough) -> Option<[String; 2]> {
    let names = theme.templates.each_ref();
    let names = names.map(|(name, _)| TemplateName::new(name).ok());
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .flatten()
        .zip(&theme.templates)
        .map(|(name, (_, text))| TemplateSource {
            name,
            file: Path::new("a.html"),
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    let compiled = Templates
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .ok()?;
    let page = |context: &Value| {
        let mut out = String::new();
        let zone = TimeZoneName::utc();
        let settings = RenderSettings::new(&zone);
        let shown = sources
            .first()
            .map(|source| Templates.render(&compiled, source.name, context, &settings, &mut out));
        assert_eq!(shown, Some(Ok(())), "{:?}", theme.templates);
        out
    };
    Some([page(&theme.hostile), page(&theme.plain)])
}

/// Checks the rough templates of `seeds`, and gives how many the guard accepts.
pub fn rough_templates_run_no_value(seeds: Range<u64>) -> usize {
    seeds
        .filter(|seed| {
            let theme = rough(*seed);
            let pages = pages(&theme);
            if let Some([hostile, plain]) = &pages {
                assert_eq!(
                    code(hostile),
                    code(plain),
                    "seed {seed}: {:#?}\n{hostile}\n{plain}",
                    theme.templates
                );
            }
            pages.is_some()
        })
        .count()
}

#[test]
fn of_ten_thousand_rough_templates_none_runs_a_value() {
    let accepted = rough_templates_run_no_value(0..10_000);
    assert!(accepted >= 1_000, "only {accepted} are accepted");
}
