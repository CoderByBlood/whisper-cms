//! A theme's own forms of components (specs/036-content-components contracts/host-interface.md). They are put into
//! the bodies of items just before a page's template gets them, so that everything else has the plain form: feeds,
//! the built-in pages, and what is shown when a theme fails.

use std::collections::HashSet;
use std::sync::Arc;

use domain::component::ComponentTag;
use domain::template::{
    CleanedHtml, ComponentForm, RenderReason, TemplateLimits, TemplateName, Value,
};

use super::ActiveTheme;
use crate::telemetry::Metrics;
use crate::templates::{RenderSettings, TemplateEngine, render};

/// The folder of the templates that show components.
const FOLDER: &str = "components/";

/// The name of the template that shows the component `tag`; `None` if it is too long for a file.
fn form_of(tag: &ComponentTag) -> Option<TemplateName> {
    TemplateName::new(&format!("{FOLDER}{tag}")).ok()
}

/// The component that the template `name` shows, if it is one that shows a component.
pub(super) fn shown_by(name: &TemplateName) -> Option<ComponentTag> {
    name.as_str()
        .strip_prefix(FOLDER)
        .and_then(ComponentTag::parse)
}

/// Puts a theme's own forms of components into HTML.
pub(crate) struct Forms<'a, E: TemplateEngine, M, L> {
    engine: &'a E,
    metrics: &'a M,
    theme: &'a ActiveTheme<L, E::Templates>,
    templates: &'a E::Templates,
    settings: RenderSettings<'a>,
    /// The bytes that the forms of a page can still write.
    room: usize,
    /// The components whose form took more than a rendering may: it would again.
    costly: HashSet<ComponentTag>,
}

impl<'a, E: TemplateEngine, M: Metrics, L> Forms<'a, E, M, L> {
    /// The forms of `theme`, whose `templates` are rendered as `settings` say.
    pub(crate) fn new(
        (engine, metrics): (&'a E, &'a M),
        theme: &'a ActiveTheme<L, E::Templates>,
        templates: &'a E::Templates,
        settings: RenderSettings<'a>,
    ) -> Self {
        Self {
            engine,
            metrics,
            theme,
            templates,
            settings,
            room: TemplateLimits::OUTPUT,
            costly: HashSet::new(),
        }
    }

    /// `context`, where each component that the theme has a form for is shown by it. Without such forms, and where
    /// `context` has no such component, it is the same, and nothing is copied.
    pub(crate) fn within(mut self, context: Value) -> Value {
        let has_any =
            { self.engine.names(self.templates) }.any(|name| name.as_str().starts_with(FOLDER));
        let themed = if has_any { self.themed(&context) } else { None };
        themed.unwrap_or(context)
    }

    /// `value` with the theme's forms, unless that is the same.
    fn themed(&mut self, value: &Value) -> Option<Value> {
        match value {
            Value::Html(html) => self.composed(html).map(Value::Html),
            Value::List(items) => {
                let themed: Vec<_> = items.iter().map(|item| self.themed(item)).collect();
                themed.iter().any(Option::is_some).then(|| {
                    let all = themed.into_iter().zip(items.iter());
                    Value::List(
                        all.map(|(new, old)| new.unwrap_or_else(|| old.clone()))
                            .collect(),
                    )
                })
            }
            Value::Fields(fields) => {
                let themed: Vec<_> = { fields.iter() }
                    .filter_map(|(name, value)| Some((name.clone(), self.themed(value)?)))
                    .collect();
                (!themed.is_empty()).then(|| {
                    let mut fields = fields.as_ref().clone();
                    fields.extend(themed);
                    Value::Fields(Arc::new(fields))
                })
            }
            _ => None,
        }
    }

    /// `html` with the theme's forms, unless it has no component with one.
    fn composed(&mut self, html: &CleanedHtml) -> Option<CleanedHtml> {
        let (engine, templates) = (self.engine, self.templates);
        let has =
            |tag: &ComponentTag| form_of(tag).is_some_and(|name| engine.has(templates, &name));
        let has_any = { html.components() }.any(has);
        has_any.then(|| html.with_forms(&mut |one| self.form(one)))
    }

    /// What the theme shows for `one`; `None` where that is the plain form.
    fn form(&mut self, one: ComponentForm<'_>) -> Option<String> {
        let name = form_of(one.tag).filter(|name| self.engine.has(self.templates, name))?;
        if self.costly.contains(one.tag) {
            return None;
        }
        let inside = one.inside.map(|inside| ("inside", Value::Html(inside)));
        let context = Value::fields(
            [
                ("values", Value::Fields(Arc::new(one.values.clone()))),
                ("html", Value::Html(one.plain)),
            ]
            .into_iter()
            .chain(inside),
        );
        let whose = |name: &TemplateName, original| self.theme.whose(name, original);
        let made = render(
            self.engine,
            self.metrics,
            &whose,
            self.templates,
            &name,
            &context,
            &self.settings,
        );
        match made {
            Ok(made) => {
                self.room = self.room.checked_sub(made.len())?;
                Some(made)
            }
            Err(failure) => {
                let costly = [RenderReason::TooLarge, RenderReason::TooMuchWork];
                if costly.contains(&failure.reason) {
                    self.costly.insert(one.tag.clone());
                }
                None
            }
        }
    }
}
