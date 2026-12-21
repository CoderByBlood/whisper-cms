//! The engine: `minijinja` with the escapers, filters, and limits of templates (research R1).

use domain::template::TemplateLimits;
use minijinja::syntax::SyntaxConfig;
use minijinja::{AutoEscape, Environment, UndefinedBehavior};

use crate::{escape, filters};

/// The engine with the escapers, filters, and limits of templates.
pub(crate) fn environment() -> Environment<'static> {
    let mut environment = Environment::empty();
    environment.set_auto_escape_callback(|_| AutoEscape::Html);
    environment.set_undefined_behavior(UndefinedBehavior::Chainable);
    environment.set_fuel(Some(TemplateLimits::WORK));
    environment.set_debug(false);
    environment.set_syntax(
        SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .build()
            .unwrap_or_default(),
    );
    escape::register(&mut environment);
    filters::register(&mut environment);
    environment
}
