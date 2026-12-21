//! Compiling a theme's templates as part of its check (specs/023-template-engine research R8, R16).

use std::path::Path;

use domain::extension::{ExtensionKind, Manifest, PackagePath};
use domain::template::{TemplateLanguage, TemplateName};

use super::contents::{Contents, at};
use crate::configuration::{Problem, ProblemCode};
use crate::templates::{TemplateEngine, TemplateSource};

/// The compiled templates of the theme in `folder` whose manifest is `manifest`, and the problems
/// of its templates. A package that is no theme, has no templates, or whose manifest could not be
/// read compiles nothing; a plugin with templates is refused elsewhere.
pub(super) fn compile_templates<E: TemplateEngine>(
    engine: &E,
    manifest: Option<&Manifest>,
    contents: &Contents,
    folder: &Path,
) -> (Option<E::Templates>, Vec<Problem>) {
    let theme = manifest.filter(|manifest| manifest.kind == ExtensionKind::Theme);
    let Some(theme) = theme.filter(|_| !contents.templates().is_empty()) else {
        return (None, Vec::new());
    };
    let Some(language) = theme.template_language else {
        return (None, vec![unnamed(folder)]);
    };
    let mut problems = Vec::new();
    let named: Vec<(TemplateName, &PackagePath, &[u8])> = contents
        .templates()
        .iter()
        .filter_map(|(path, text)| {
            let name = TemplateName::of(path);
            if name.is_none() {
                problems.push(not_html(folder, path));
            }
            name.map(|name| (name, path, text.as_slice()))
        })
        .collect();
    let files: Vec<_> = named
        .iter()
        .map(|(_, path, _)| at(folder, path.as_str()))
        .collect();
    let sources: Vec<TemplateSource<'_>> = named
        .iter()
        .zip(&files)
        .map(|((name, _, text), file)| TemplateSource { name, file, text })
        .collect();
    match engine.compile(language, &sources) {
        Ok(compiled) if problems.is_empty() => (Some(compiled), problems),
        Ok(_) => (None, problems),
        Err(found) => {
            problems.extend(found.into_iter().map(Problem::from));
            (None, problems)
        }
    }
}

/// The problem of a theme with templates whose manifest does not name their language.
fn unnamed(folder: &Path) -> Problem {
    let languages: Vec<_> = TemplateLanguage::ALL
        .iter()
        .map(|language| format!("`{language}`"))
        .collect();
    Problem::new(
        ProblemCode::TemplateLanguage,
        &at(folder, PackagePath::MANIFEST),
        "the theme has templates, but does not name the language they are written in",
    )
    .setting("template_language")
    .help(Some(format!(
        "add `template_language = \"jinja\"` to `extension.toml`; the languages are {}",
        languages.join(", ")
    )))
}

/// The problem of a file in `templates/` that is not a template.
fn not_html(folder: &Path, path: &PackagePath) -> Problem {
    Problem::new(
        ProblemCode::TemplateNotHtml,
        &at(folder, path.as_str()),
        "a file in `templates/` is a template, whose name ends in `.html`",
    )
    .help(Some(
        "rename it to end in `.html`, or move it to `assets/` if it is not a template".to_owned(),
    ))
}
