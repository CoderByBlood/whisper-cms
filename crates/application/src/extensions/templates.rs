//! Compiling a theme's templates as part of its check (specs/023-template-engine research R8, R16).

use std::collections::BTreeSet;
use std::path::Path;

use domain::extension::{ExtensionKind, Manifest, PackagePath};
use domain::template::{TemplateLanguage, TemplateName};
use domain::theme::{
    AssetPath, Routes,
    hierarchy::{Never, never},
};

use super::contents::{Contents, at};
use super::{Notice, NoticeCode};
use crate::configuration::{Problem, ProblemCode};
use crate::templates::{TemplateEngine, TemplateSource};

/// What came of compiling the templates `T` of a theme.
pub(super) struct Compiled<T> {
    /// The templates, of a theme that has them and no problem.
    pub(super) templates: Option<T>,
    pub(super) problems: Vec<Problem>,
    /// What the theme's author may want to know.
    pub(super) notices: Vec<Notice>,
}

impl<T> Compiled<T> {
    const fn nothing(problems: Vec<Problem>) -> Self {
        Self {
            templates: None,
            problems,
            notices: Vec::new(),
        }
    }
}

/// The compiled templates of the theme in `folder` whose manifest is `manifest`, and the problems
/// of its assets and templates. A package that is no theme, has no templates, or whose manifest could not be
/// read compiles nothing; a plugin with templates is refused elsewhere.
pub(super) fn compile_templates<E: TemplateEngine>(
    engine: &E,
    manifest: Option<&Manifest>,
    contents: &Contents,
    folder: &Path,
) -> Compiled<E::Templates> {
    let theme = manifest.filter(|manifest| manifest.kind == ExtensionKind::Theme);
    let Some(theme) = theme else {
        return Compiled::nothing(Vec::new());
    };
    let (mut assets, mut problems) = (Vec::new(), Vec::new());
    for path in contents.assets() {
        match AssetPath::of(path) {
            Some(asset) => assets.push(asset),
            None => problems.push(unknown_type(folder, path)),
        }
    }
    problems.extend(unmatched(theme, contents, folder));
    problems.extend(unchosen(theme, contents, folder));
    if contents.templates().is_empty() {
        return Compiled::nothing(problems);
    }
    let Some(language) = theme.template_language else {
        problems.push(unnamed(folder));
        return Compiled::nothing(problems);
    };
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
    let assets: Vec<&str> = assets.iter().map(AssetPath::name).collect();
    match engine.compile(language, &sources, &assets) {
        Ok(compiled) if problems.is_empty() => {
            let parts: BTreeSet<_> = engine.parts(&compiled).collect();
            let named = named.iter().map(|(name, _, _)| name);
            let named = named.filter(|name| !parts.contains(name));
            Compiled {
                notices: never_used(theme, named, folder),
                templates: Some(compiled),
                problems,
            }
        }
        Ok(_) => Compiled::nothing(problems),
        Err(found) => {
            problems.extend(found.into_iter().map(Problem::from));
            Compiled::nothing(problems)
        }
    }
}

/// What to know of the templates `named` that no other includes, which a `theme` whose templates are
/// chosen by their names has for nothing. One that is offered is chosen by authors.
fn never_used<'n>(
    theme: &Manifest,
    named: impl Iterator<Item = &'n TemplateName>,
    folder: &Path,
) -> Vec<Notice> {
    let offers = theme.templates.offers.all();
    let chosen = named.filter(|name| theme.templates.hierarchy && !offers.contains_key(*name));
    let found = chosen.filter_map(|name| Some(name).zip(never(name)));
    let notice = |(name, never): (&TemplateName, Never)| Notice {
        code: NoticeCode::TemplateNeverUsed,
        file: at(folder, &name.file()),
        message: format!("WhisperCMS never chooses the template `{name}`, whatever a page shows"),
        help: format!(
            "if it is meant to be `{}`, rename it; if your code names it, nothing is wrong",
            never.closest()
        ),
    };
    found.map(notice).collect()
}

/// The problem of a `theme` that has routes for feeds and no template of XML to answer with, or such a
/// template and no route that could.
fn unmatched(theme: &Manifest, contents: &Contents, folder: &Path) -> Option<Problem> {
    let routes = theme.routes.iter().flat_map(Routes::all);
    let route = { routes }.find(|route| route.target.is_feed());
    let is_xml = |path: &&PackagePath| TemplateName::of(path).is_some_and(|name| name.is_xml());
    let template = contents.templates().keys().find(is_xml);
    let (file, message, help) = match (route, template) {
        (Some(route), None) => (
            PackagePath::MANIFEST,
            format!("the theme has the route `{route}`, but no template of XML to answer it with"),
            "add a template whose name ends in `.xml`, such as `templates/feed.xml`, or delete the route",
        ),
        (None, Some(path)) => (
            path.as_str(),
            "the theme has a template of XML, but no route for feeds that could use it".to_owned(),
            "add a route such as `GET feed`, or delete the template; without the route, WhisperCMS \
             makes the feeds itself",
        ),
        _ => return None,
    };
    let problem = Problem::new(ProblemCode::FeedTemplate, &at(folder, file), message);
    Some(problem.help(Some(help.to_owned())))
}

/// The problems of a `theme` whose manifest names templates that it does not have: the last one of the
/// hierarchy, or one that it offers.
fn unchosen(theme: &Manifest, contents: &Contents, folder: &Path) -> Vec<Problem> {
    let has = |name: &TemplateName| {
        let mut all = contents.templates().keys().filter_map(TemplateName::of);
        all.any(|one| one == *name)
    };
    let problem = |code, message: String, setting: String, help: &str| {
        Problem::new(code, &at(folder, PackagePath::MANIFEST), message)
            .setting(setting)
            .help(Some(help.to_owned()))
    };
    let index = TemplateName::new("index").ok();
    let index = index.filter(|index| theme.templates.hierarchy && !has(index));
    let index = index.map(|index| {
        let message = format!(
            "the theme leaves the choice of templates to WhisperCMS, and does not have `{}`, which shows \
             every page that no other template fits",
            index.file()
        );
        problem(
            ProblemCode::HierarchyWithoutIndex,
            message,
            "templates.hierarchy".to_owned(),
            "add the template, or delete `hierarchy`",
        )
    });
    let offers = theme.templates.offers.all().keys();
    let offers = offers.filter(|name| name.is_xml() || !has(name));
    let offers = offers.map(|name| {
        let what = if name.is_xml() {
            "is a template for feeds"
        } else {
            "is not in the theme"
        };
        problem(
            ProblemCode::OfferWithoutTemplate,
            format!("the theme offers authors the template `{name}`, which {what}"),
            format!("templates.offers.\"{name}\""),
            "correct its name, add the template, or delete the offer",
        )
    });
    index.into_iter().chain(offers).collect()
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

/// The problem of a file in `assets/` that visitors could not be given.
fn unknown_type(folder: &Path, path: &PackagePath) -> Problem {
    Problem::new(
        ProblemCode::AssetType,
        &at(folder, path.as_str()),
        "the name of the asset ends as that of no type that assets may have",
    )
    .help(Some(
        "rename it to end as files of its type do, such as `.css`, `.js`, or `.woff2`, or delete it"
            .to_owned(),
    ))
}

/// The problem of a file in `templates/` that is not a template.
fn not_html(folder: &Path, path: &PackagePath) -> Problem {
    Problem::new(
        ProblemCode::TemplateNotHtml,
        &at(folder, path.as_str()),
        "a file in `templates/` is a template, whose name ends in `.html`, or in `.xml` for a feed",
    )
    .help(Some(
        "rename it to end in `.html` or `.xml`, or move it to `assets/` if it is not a template"
            .to_owned(),
    ))
}
