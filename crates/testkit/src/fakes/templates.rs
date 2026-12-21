//! The in-memory fake of the `TemplateEngine` port.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use application::configuration::ProblemCode;
use application::templates::{TemplateEngine, TemplateProblem, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::template::{RenderFailure, RenderReason, TemplateLanguage, TemplateName, Value};

/// Renders each template as its own text, with no tags read, unless a fixed output or failure is set
/// for its name. A template that is not UTF-8 is refused with `template-encoding`, and problems can be
/// set by name. It records the names of every theme it compiled.
#[derive(Clone, Debug, Default)]
pub struct FakeTemplates {
    outputs: BTreeMap<TemplateName, String>,
    failures: BTreeMap<TemplateName, RenderReason>,
    problems: BTreeMap<TemplateName, Vec<(ProblemCode, u32, u32)>>,
    compiled: Arc<Mutex<Vec<Vec<TemplateName>>>>,
}

/// The templates that [`FakeTemplates`] compiled: what each renders as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeCompiled(BTreeMap<TemplateName, Result<String, RenderReason>>);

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

    /// The problems of one template.
    fn problems_of(&self, source: &TemplateSource<'_>) -> Vec<TemplateProblem> {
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
        encoding
            .into_iter()
            .chain(set.map(|&(code, line, column)| problem(code, line, column, "a set problem")))
            .collect()
    }
}

impl TemplateEngine for FakeTemplates {
    type Templates = FakeCompiled;

    fn compile(
        &self,
        _language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
    ) -> Result<FakeCompiled, Vec<TemplateProblem>> {
        let problems: Vec<_> = sources
            .iter()
            .flat_map(|source| self.problems_of(source))
            .collect();
        if !problems.is_empty() {
            return Err(problems);
        }
        let compiled: BTreeMap<_, _> = sources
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
        Ok(FakeCompiled(compiled))
    }

    fn render(
        &self,
        templates: &FakeCompiled,
        name: &TemplateName,
        _context: &Value,
        _time_zone: &TimeZoneName,
        out: &mut String,
    ) -> Result<(), RenderFailure> {
        let failure = |reason, line| RenderFailure {
            reason,
            template: name.clone(),
            line,
            column: line,
        };
        match templates.0.get(name) {
            None => Err(failure(RenderReason::NoTemplate, 0)),
            Some(Err(reason)) => Err(failure(*reason, 1)),
            Some(Ok(output)) => {
                out.push_str(output);
                Ok(())
            }
        }
    }

    fn names<'t>(&self, templates: &'t FakeCompiled) -> impl Iterator<Item = &'t TemplateName> {
        templates.0.keys()
    }
}
