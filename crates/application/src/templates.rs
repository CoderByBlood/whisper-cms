//! Theme templates: the port that compiles and renders them, and what it reports
//! (specs/023-template-engine/contracts/library-api.md).

mod port;
mod render;

pub use port::{FieldRead, RenderSettings, TemplateEngine, TemplateProblem, TemplateSource};
pub use render::render;
