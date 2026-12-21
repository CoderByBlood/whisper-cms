//! The limits of templates (research R6).

/// What a theme's templates may be, and what one rendering may take. Every limit is counted, never
/// timed, so every machine decides alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplateLimits;

impl TemplateLimits {
    /// The bytes of one template.
    pub const TEMPLATE: u64 = 1 << 20;
    /// The templates of one theme.
    pub const TEMPLATES: usize = 1_000;
    /// Tags inside each other in one template.
    pub const NESTING: usize = 64;
    /// Partials and layouts inside each other; checked when compiling.
    pub const DEPTH: usize = 32;
    /// The bytes that one rendering writes.
    pub const OUTPUT: usize = 8 << 20;
    /// The work of one rendering, in steps of the engine.
    pub const WORK: u64 = 2_000_000;
    /// The items of one range.
    pub const RANGE: usize = 10_000;
}
