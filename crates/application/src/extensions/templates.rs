//! Compiling a theme's templates as part of its check (specs/023-template-engine research R8, R16).

use std::collections::BTreeSet;
use std::path::Path;

use domain::extension::{ExtensionKind, HostRequirement, Manifest, PackagePath, Templates};
use domain::template::{TemplateLanguage, TemplateName};
use domain::theme::{
    AssetPath, Offers, Routes,
    hierarchy::{Never, never},
};

use super::contents::{Contents, at};
use super::{Notice, NoticeCode};
use crate::configuration::{Problem, ProblemCode};
use crate::templates::{FieldRead, TemplateEngine, TemplateSource};

/// What came of compiling the templates `T` of a theme.
pub(super) struct Compiled<T> {
    /// The templates, of a theme that has them and no problem.
    pub(super) templates: Option<T>,
    pub(super) problems: Vec<Problem>,
    /// What the theme's author may want to know.
    pub(super) notices: Vec<Notice>,
    /// Those of [`MEDIA_LISTS`] that no template names.
    pub(super) never_named: Vec<&'static str>,
    /// What the theme's author may want to know of [`later_values`].
    pub(super) later: Vec<Notice>,
}

/// The lists of media that an item has on its own page, as templates find them
/// (specs/037-media-references/contracts/host-interface.md).
pub(crate) const MEDIA_LISTS: [&str; 2] = ["gallery", "attachments"];

impl<T> Compiled<T> {
    const fn nothing(problems: Vec<Problem>) -> Self {
        Self {
            templates: None,
            problems,
            notices: Vec::new(),
            never_named: Vec::new(),
            later: Vec::new(),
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
    if theme.parent.is_some() {
        // Its templates mean something only together with those of its parent.
        let paths = contents.templates().keys();
        let others = paths.filter(|path| TemplateName::of(path).is_none());
        problems.extend(others.map(|path| not_html(folder, path)));
        return Compiled::nothing(problems);
    }
    let paths = contents.templates().keys();
    problems.extend(unmatched(theme.routes.as_ref(), paths.clone(), folder));
    let known: BTreeSet<_> = paths.filter_map(TemplateName::of).collect();
    let has = |name: &TemplateName| known.contains(name);
    problems.extend(without_index(&theme.templates, has, folder));
    problems.extend(not_offered(&theme.templates.offers, has, folder));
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
        .map(|((name, _, text), file)| TemplateSource {
            name,
            file,
            text,
            original: false,
        })
        .collect();
    let assets: Vec<&str> = assets.iter().map(AssetPath::name).collect();
    match engine.compile(language, &sources, &assets) {
        Ok(compiled) if problems.is_empty() => {
            let parts: BTreeSet<_> = engine.parts(&compiled).collect();
            let named = named.iter().map(|(name, _, _)| name);
            let named = named.filter(|name| !parts.contains(name));
            let mut notices = never_used(&theme.templates, named, folder);
            for places in Places::ALL {
                let read = engine.fields_read(&compiled, places.value());
                notices.extend(places.undeclared(&theme.templates, &read, folder));
            }
            Compiled {
                notices,
                never_named: engine.never_named(&compiled, &MEDIA_LISTS),
                later: later_values(
                    &engine.fields_read(&compiled, DISCOVERY),
                    &theme.host,
                    folder,
                ),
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

/// The value with what a page tells search engines and browsers, which came with host interface 0.3.15
/// (specs/038-sitemaps-discovery/contracts/host-interface.md).
pub(crate) const DISCOVERY: &str = "discovery";

/// What to know of the templates in `folder` that read something of [`DISCOVERY`], as `read` says, when the theme
/// says that it works with a `host` that does not have it: once for each template.
pub(crate) fn later_values<'r>(
    read: impl IntoIterator<Item = &'r FieldRead>,
    host: &HostRequirement,
    folder: &Path,
) -> Vec<Notice> {
    let since = host.with_discovery();
    if since == *host {
        return Vec::new();
    }
    let mut told = BTreeSet::new();
    let first = { read.into_iter() }.filter(|read| told.insert(&read.template));
    let notices = first.map(|read| Notice {
        code: NoticeCode::LaterValue,
        file: at(folder, &read.template.file()),
        message: format!(
            "the template reads `{DISCOVERY}.{name}` at {line}:{column}, which came with host interface 0.3.15, and \
             the theme says that it works with `{host}`",
            name = read.field,
            line = read.line,
            column = read.column,
        ),
        help: format!(
            "write `host_interface = \"{since}\"` in `extension.toml`, or leave it: an older WhisperCMS writes \
             nothing there"
        ),
    });
    notices.collect()
}

/// The places that a theme can declare, as its templates read them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Places {
    /// Those of menus.
    Locations,
    /// Those of widgets.
    Regions,
}

impl Places {
    /// Each of them.
    pub(crate) const ALL: [Self; 2] = [Self::Locations, Self::Regions];

    /// The value in which templates find what they show.
    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::Locations => "menus",
            Self::Regions => "regions",
        }
    }

    /// What to know of those that the templates in `folder` read, as `read` says, and that the theme, which `says`
    /// this about its templates, does not declare: once for each in a template.
    pub(crate) fn undeclared<'r>(
        self,
        says: &Templates,
        read: impl IntoIterator<Item = &'r FieldRead>,
        folder: &Path,
    ) -> Vec<Notice> {
        let (declared, code, what, key) = match self {
            Self::Locations => (
                &says.locations,
                NoticeCode::UndeclaredLocation,
                "location",
                "locations",
            ),
            Self::Regions => (
                &says.regions,
                NoticeCode::UndeclaredRegion,
                "region",
                "regions",
            ),
        };
        let has = |name: &str| declared.all().keys().any(|one| one.as_str() == name);
        let mut told = BTreeSet::new();
        let read = read.into_iter().filter(|read| !has(&read.field));
        let read = read.filter(|read| told.insert((&read.template, &read.field)));
        let value = self.value();
        let notices = read.map(|read| Notice {
            code,
            file: at(folder, &read.template.file()),
            message: format!(
                "the template reads `{value}.{name}` at {line}:{column}, and the theme declares no {what} `{name}`",
                name = read.field,
                line = read.line,
                column = read.column,
            ),
            help: format!(
                "declare it in `extension.toml` as `[templates.{key}.{}]` with a description, or correct the \
                 name; if your code gives the page a value `{value}`, nothing is wrong",
                read.field
            ),
        });
        notices.collect()
    }
}

/// What to know of the templates `named` that no other includes, which a theme that has `said` that its
/// templates are chosen by their names has for nothing. One that is offered is chosen by authors.
pub(crate) fn never_used<'n>(
    said: &Templates,
    named: impl Iterator<Item = &'n TemplateName>,
    folder: &Path,
) -> Vec<Notice> {
    let offers = said.offers.all();
    let chosen = named.filter(|name| said.hierarchy && !offers.contains_key(*name));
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

/// The problem of a theme whose `routes` are for feeds and that has no template of XML at `paths` to answer
/// with, or such a template and no route that could.
pub(crate) fn unmatched<'p>(
    routes: Option<&Routes>,
    mut paths: impl Iterator<Item = &'p PackagePath>,
    folder: &Path,
) -> Option<Problem> {
    let routes = routes.into_iter().flat_map(Routes::all);
    let route = { routes }.find(|route| route.target.is_feed());
    let is_xml = |path: &&PackagePath| TemplateName::of(path).is_some_and(|name| name.is_xml());
    let template = paths.find(is_xml);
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

/// The problem of a theme that has `said` that WhisperCMS chooses its templates, and that has not the last one
/// of the hierarchy.
fn without_index(
    said: &Templates,
    has: impl Fn(&TemplateName) -> bool,
    folder: &Path,
) -> Option<Problem> {
    let index = TemplateName::new("index").ok();
    let index = index.filter(|index| said.hierarchy && !has(index));
    index.map(|index| {
        let message = format!(
            "the theme leaves the choice of templates to WhisperCMS, and does not have `{}`, which shows \
             every page that no other template fits",
            index.file()
        );
        let file = at(folder, PackagePath::MANIFEST);
        Problem::new(ProblemCode::HierarchyWithoutIndex, &file, message)
            .setting("templates.hierarchy")
            .help(Some("add the template, or delete `hierarchy`".to_owned()))
    })
}

/// The problems of a theme that makes these `offers` of templates that it does not have.
pub(crate) fn not_offered(
    offers: &Offers,
    has: impl Fn(&TemplateName) -> bool,
    folder: &Path,
) -> Vec<Problem> {
    let offers = offers.all().keys();
    let offers = offers.filter(|name| name.is_xml() || !has(name));
    let offers = offers.map(|name| {
        let what = if name.is_xml() {
            "is a template for feeds"
        } else {
            "is not in the theme"
        };
        let message = format!("the theme offers authors the template `{name}`, which {what}");
        let file = at(folder, PackagePath::MANIFEST);
        Problem::new(ProblemCode::OfferWithoutTemplate, &file, message)
            .setting(format!("templates.offers.\"{name}\""))
            .help(Some(
                "correct its name, add the template, or delete the offer".to_owned(),
            ))
    });
    offers.collect()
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
