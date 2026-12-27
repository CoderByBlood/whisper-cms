//! The port of template engines.

use std::path::{Path, PathBuf};

use domain::configuration::TimeZoneName;
use domain::template::{RenderFailure, TemplateLanguage, TemplateName, Value};
use domain::theme::AssetAddresses;

use crate::configuration::{Position, Problem, ProblemCode};

/// One template of a theme, as it is read from the package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplateSource<'a> {
    /// Its name.
    pub name: &'a TemplateName,
    /// Its file, for problems.
    pub file: &'a Path,
    /// Its bytes, which may not be UTF-8.
    pub text: &'a [u8],
    /// Whether it is the parent theme's own template, for a child theme's that names it as
    /// `parent:<name>` (specs/033-child-themes research R4). It may have the name of another.
    pub original: bool,
}

/// What a rendering needs besides its context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderSettings<'a> {
    /// The time zone in which dates are shown.
    pub time_zone: &'a TimeZoneName,
    /// The addresses of the theme's assets.
    pub assets: &'a AssetAddresses,
}

impl<'a> RenderSettings<'a> {
    /// Those of a theme without assets.
    #[must_use]
    pub const fn new(time_zone: &'a TimeZoneName) -> Self {
        Self {
            time_zone,
            assets: AssetAddresses::none(),
        }
    }
}

/// A problem of a template, at its place in the file. It never holds a value of a context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateProblem {
    /// What kind of problem it is: one of the `Template…` codes.
    pub code: ProblemCode,
    /// The file it is in.
    pub file: PathBuf,
    /// The line, from 1; 0 for a problem of the whole file.
    pub line: u32,
    /// The column in characters, from 1; 0 for a problem of the whole file.
    pub column: u32,
    /// What is wrong, in one sentence.
    pub message: String,
    /// How to fix it, when there is a specific fix.
    pub help: Option<String>,
}

impl From<TemplateProblem> for Problem {
    fn from(problem: TemplateProblem) -> Self {
        let position =
            (problem.line > 0).then(|| Position::new(problem.line, problem.column.max(1)));
        let found = Self::new(problem.code, &problem.file, problem.message).help(problem.help);
        match position {
            Some(position) => found.at(position),
            None => found,
        }
    }
}

/// Where a template reads a field of a value, by a name that it writes itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRead {
    /// The template.
    pub template: TemplateName,
    /// Whether it is the parent theme's own, as in [`TemplateSource::original`].
    pub original: bool,
    /// The name of the field.
    pub field: String,
    /// The line, from 1.
    pub line: u32,
    /// The column in characters, from 1.
    pub column: u32,
}

/// Compiles and renders the templates of a theme. Implementations are pure: the same sources give
/// the same templates or problems, and the same templates, name, context, and settings give the
/// same bytes or failure, on every machine.
pub trait TemplateEngine {
    /// A theme's compiled templates, shared by every rendering.
    type Templates: Send + Sync + 'static;

    /// The compiled templates of a theme that has `assets`, each by its path below `assets/`, or
    /// every problem of every template (research R10 of
    /// specs/023-template-engine), in the order of the files and of their places in them.
    ///
    /// A source that is an [`original`](TemplateSource::original) is compiled only if another that is
    /// none names it as [`PARENT`](domain::template::PARENT) and its name. Otherwise it has no problem,
    /// and it is never among the [`Self::names`] or the [`Self::parts`].
    ///
    /// # Errors
    ///
    /// The problems, each with a `Template…` code.
    fn compile(
        &self,
        language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
        assets: &[&str],
    ) -> Result<Self::Templates, Vec<TemplateProblem>>;

    /// Appends the template `name`, rendered with `context`, to `out`, within
    /// [`domain::template::TemplateLimits`], as `settings` say.
    ///
    /// # Errors
    ///
    /// Why and where the rendering stopped; `out` then holds part of the page, to be thrown away.
    fn render(
        &self,
        templates: &Self::Templates,
        name: &TemplateName,
        context: &Value,
        settings: &RenderSettings<'_>,
        out: &mut String,
    ) -> Result<(), RenderFailure>;

    /// The names of the compiled templates, in order.
    fn names<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName>;

    /// Whether `name` is one of the [`Self::names`], without looking at all of them.
    fn has(&self, templates: &Self::Templates, name: &TemplateName) -> bool;

    /// The names of the templates that others include or build on, in order.
    fn parts<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName>;

    /// Each field of the context's `value` that a template reads by a name of its own, as in
    /// `menus.primary`, in the order of the templates and of the places in them. What a template reads
    /// by a name that it finds out, as in `menus[name]`, is not known. A template that gives a value of
    /// that name itself reads none.
    fn fields_read(&self, templates: &Self::Templates, value: &str) -> Vec<FieldRead>;

    /// Those of `words` that no template has in an output or a tag, as a name or as a whole text, in their order:
    /// what the templates surely never read, whatever the value is called in which it is.
    fn never_named<'w>(&self, templates: &Self::Templates, words: &[&'w str]) -> Vec<&'w str>;
}

/// An engine that is lent.
impl<E: TemplateEngine> TemplateEngine for &E {
    type Templates = E::Templates;

    fn compile(
        &self,
        language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
        assets: &[&str],
    ) -> Result<Self::Templates, Vec<TemplateProblem>> {
        E::compile(self, language, sources, assets)
    }

    fn render(
        &self,
        templates: &Self::Templates,
        name: &TemplateName,
        context: &Value,
        settings: &RenderSettings<'_>,
        out: &mut String,
    ) -> Result<(), RenderFailure> {
        E::render(self, templates, name, context, settings, out)
    }

    fn names<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName> {
        E::names(self, templates)
    }

    fn has(&self, templates: &Self::Templates, name: &TemplateName) -> bool {
        E::has(self, templates, name)
    }

    fn parts<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName> {
        E::parts(self, templates)
    }

    fn fields_read(&self, templates: &Self::Templates, value: &str) -> Vec<FieldRead> {
        E::fields_read(self, templates, value)
    }

    fn never_named<'w>(&self, templates: &Self::Templates, words: &[&'w str]) -> Vec<&'w str> {
        E::never_named(self, templates, words)
    }
}
