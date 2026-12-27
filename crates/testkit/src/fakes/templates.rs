//! The in-memory fake of the `TemplateEngine` port.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use application::configuration::ProblemCode;
use application::templates::{
    FieldRead, RenderSettings, TemplateEngine, TemplateProblem, TemplateSource,
};
use domain::template::{
    PARENT, RenderFailure, RenderReason, TemplateLanguage, TemplateName, Value,
};

/// Renders each template as its own text, with no tags read but `{{ asset("…") }}`, unless a fixed
/// output or failure is set for its name. One can be forgotten once it is compiled. A template that is not UTF-8 is refused with `template-encoding`, and problems can be
/// set by name. It records the names of every theme it compiled.
/// An original is only checked, if the text of another template names it.
#[derive(Clone, Debug, Default)]
pub struct FakeTemplates {
    outputs: BTreeMap<TemplateName, String>,
    failures: BTreeMap<TemplateName, RenderReason>,
    problems: BTreeMap<TemplateName, Vec<(ProblemCode, u32, u32)>>,
    forgotten: BTreeSet<TemplateName>,
    parts: BTreeSet<TemplateName>,
    compiled: Arc<Mutex<Vec<Vec<TemplateName>>>>,
    rendered: Arc<Mutex<Vec<(TemplateName, Value)>>>,
}

/// The templates that [`FakeTemplates`] compiled: what each renders as, those that others include, and the
/// text of each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeCompiled(
    BTreeMap<TemplateName, Result<String, RenderReason>>,
    BTreeSet<TemplateName>,
    BTreeMap<TemplateName, String>,
);

impl FakeTemplates {
    /// This fake, rendering the template `name` as `output`.
    #[must_use]
    pub fn rendering(mut self, name: &TemplateName, output: &str) -> Self {
        self.outputs.insert(name.clone(), output.to_owned());
        self
    }

    /// This fake, failing to render the template `name` for `reason`, at line 1, column 1.
    #[must_use]
    pub fn failing(mut self, name: &TemplateName, reason: RenderReason) -> Self {
        self.failures.insert(name.clone(), reason);
        self
    }

    /// This fake, without the template `name` after compiling it, as if it was never there.
    #[must_use]
    pub fn forgetting(mut self, name: &TemplateName) -> Self {
        self.forgotten.insert(name.clone());
        self
    }

    /// This fake, with the template `name` as one that others include.
    #[must_use]
    pub fn including(mut self, name: &TemplateName) -> Self {
        self.parts.insert(name.clone());
        self
    }

    /// This fake, finding a problem `code` at `line` and `column` of the template `name`.
    #[must_use]
    pub fn finding(
        mut self,
        name: &TemplateName,
        code: ProblemCode,
        line: u32,
        column: u32,
    ) -> Self {
        self.problems
            .entry(name.clone())
            .or_default()
            .push((code, line, column));
        self
    }

    /// The names of the templates of each theme compiled so far, in order.
    #[must_use]
    pub fn compiled(&self) -> Vec<Vec<TemplateName>> {
        self.compiled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The template and the context of every rendering so far, in order.
    #[must_use]
    pub fn rendered(&self) -> Vec<(TemplateName, Value)> {
        self.rendered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The problems of one template of a theme with `assets`.
    fn problems_of(&self, source: &TemplateSource<'_>, assets: &[&str]) -> Vec<TemplateProblem> {
        let problem = |code, line, column, message: &str| TemplateProblem {
            code,
            file: source.file.to_path_buf(),
            line,
            column,
            message: message.to_owned(),
            help: Some("change the template".to_owned()),
        };
        let encoding = std::str::from_utf8(source.text).is_err().then(|| {
            problem(
                ProblemCode::TemplateEncoding,
                0,
                0,
                "the template is not UTF-8",
            )
        });
        let set = self.problems.get(source.name).into_iter().flatten();
        let text = String::from_utf8_lossy(source.text);
        let missing = named_assets(&text)
            .filter(|(_, name)| !assets.contains(name))
            .map(|(at, _)| {
                let before = text.get(..at).unwrap_or_default();
                let (line, column) = place(before);
                problem(
                    ProblemCode::TemplateAssetMissing,
                    line,
                    column,
                    "the theme has no such asset",
                )
            });
        encoding
            .into_iter()
            .chain(missing)
            .chain(set.map(|&(code, line, column)| problem(code, line, column, "a set problem")))
            .collect()
    }
}

/// The line and the column of what comes after `before`, from 1.
fn place(before: &str) -> (u32, u32) {
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.chars().count())
        + 1;
    let number = |count| u32::try_from(count).unwrap_or(u32::MAX);
    (number(line), number(column))
}

/// Before the name of an asset in a template, and after it.
const ASSET: (&str, &str) = ("{{ asset(\"", "\") }}");

/// The assets that `text` names, each with the offset of its name's quote.
fn named_assets(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.match_indices(ASSET.0).filter_map(|(at, before)| {
        let from = at + before.len();
        text.get(from..)
            .and_then(|rest| rest.split_once(ASSET.1))
            .map(|(name, _)| (from - 1, name))
    })
}

impl TemplateEngine for FakeTemplates {
    type Templates = FakeCompiled;

    fn compile(
        &self,
        _language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
        assets: &[&str],
    ) -> Result<FakeCompiled, Vec<TemplateProblem>> {
        let (originals, own): (Vec<&TemplateSource<'_>>, Vec<_>) =
            sources.iter().partition(|one| one.original);
        // Problems are set for the templates of the theme, and an original has the name of one.
        let used = originals.into_iter().filter(|original| {
            let named = format!("\"{PARENT}{}\"", original.name);
            let texts = own.iter().map(|one| String::from_utf8_lossy(one.text));
            texts.into_iter().any(|text| text.contains(&named))
        });
        let encoding = used.flat_map(|one| Self::default().problems_of(one, assets));
        let problems: Vec<_> = own
            .iter()
            .flat_map(|source| self.problems_of(source, assets))
            .chain(encoding)
            .collect();
        if !problems.is_empty() {
            return Err(problems);
        }
        let compiled: BTreeMap<_, _> = own
            .iter()
            .map(|source| {
                let text = String::from_utf8_lossy(source.text).into_owned();
                let output = self.failures.get(source.name).map_or_else(
                    || Ok(self.outputs.get(source.name).cloned().unwrap_or(text)),
                    |&reason| Err(reason),
                );
                (source.name.clone(), output)
            })
            .collect();
        self.compiled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(compiled.keys().cloned().collect());
        let texts = own.iter().map(|source| {
            let text = String::from_utf8_lossy(source.text).into_owned();
            (source.name.clone(), text)
        });
        Ok(FakeCompiled(compiled, self.parts.clone(), texts.collect()))
    }

    fn render(
        &self,
        templates: &FakeCompiled,
        name: &TemplateName,
        context: &Value,
        settings: &RenderSettings<'_>,
        out: &mut String,
    ) -> Result<(), RenderFailure> {
        self.rendered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((name.clone(), context.clone()));
        let failure = |reason, line| RenderFailure {
            reason,
            template: name.clone(),
            original: false,
            line,
            column: line,
        };
        match templates.0.get(name) {
            None => Err(failure(RenderReason::NoTemplate, 0)),
            Some(Err(reason)) => Err(failure(*reason, 1)),
            Some(Ok(output)) => {
                let shown = named_assets(output).fold(output.clone(), |shown, (_, name)| {
                    let address = settings.assets.get(name).unwrap_or_default();
                    shown.replace(&format!("{}{name}{}", ASSET.0, ASSET.1), address)
                });
                out.push_str(&shown);
                Ok(())
            }
        }
    }

    fn names<'t>(&self, templates: &'t FakeCompiled) -> impl Iterator<Item = &'t TemplateName> {
        templates.0.keys()
    }

    fn has(&self, templates: &FakeCompiled, name: &TemplateName) -> bool {
        templates.0.contains_key(name) && !self.forgotten.contains(name)
    }

    fn parts<'t>(&self, templates: &'t FakeCompiled) -> impl Iterator<Item = &'t TemplateName> {
        templates.1.iter()
    }

    /// Finds only fields that are written with a point.
    fn fields_read(&self, templates: &FakeCompiled, value: &str) -> Vec<FieldRead> {
        let named = |character: char| character.is_alphanumeric() || character == '_';
        let written = format!("{value}.");
        let texts = templates.2.iter();
        let reads = texts.flat_map(|(name, text)| {
            let found = text.match_indices(&written).filter_map(|(at, _)| {
                let before = text.get(..at).unwrap_or_default();
                let after = text.get(at + written.len()..).unwrap_or_default();
                let field = after.split(|character| !named(character)).next();
                let (line, column) = place(before);
                let alone = !before.ends_with(|character| named(character) || character == '.');
                alone.then(|| FieldRead {
                    template: name.clone(),
                    original: false,
                    field: field.unwrap_or_default().to_owned(),
                    line,
                    column,
                })
            });
            found.collect::<Vec<_>>()
        });
        reads.collect()
    }

    /// Looks for the words anywhere in the texts.
    fn never_named<'w>(&self, templates: &FakeCompiled, words: &[&'w str]) -> Vec<&'w str> {
        let is_named = |word: &str| templates.2.iter().any(|(_, text)| text.contains(word));
        { words.iter().copied() }
            .filter(|word| !is_named(word))
            .collect()
    }
}
