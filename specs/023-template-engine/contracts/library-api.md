# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Rust signatures that tests are written against. Behavior and errors are documented on each item.

## domain

```rust
pub mod template {
    pub enum TemplateLanguage { Jinja }              // more languages may be added later
    impl TemplateLanguage {
        pub const ALL: &'static [Self];
        pub const fn as_str(self) -> &'static str;          // "jinja"
        pub fn named(name: &str) -> Option<Self>;
    }
    /// A template's name: its path below `templates/` without `.html`, such as `partials/post-summary`; one that ends in `.xml` keeps its ending (feature 31).
    pub struct TemplateName(/* … */);
    impl TemplateName {
        pub fn new(name: &str) -> Result<Self, InvalidValue>;     // no `..`, no leading `/`, the rules of package paths
        pub fn of(path: &PackagePath) -> Option<Self>;            // `templates/x.html` → `x`
        pub fn as_str(&self) -> &str;
    }
    pub enum Value { Text(String), Integer(i64), Decimal(f64), Bool(bool), List(Vec<Value>), Fields(BTreeMap<String, Value>), Html(CleanedHtml) }
    pub struct CleanedHtml(/* … */);
    impl From<RenderedContent> for CleanedHtml;
    impl CleanedHtml { pub fn as_str(&self) -> &str; }
    pub struct TemplateLimits;   // TEMPLATE, TEMPLATES, NESTING, DEPTH, OUTPUT, WORK, RANGE (research R6)
    pub enum RenderReason { TooLarge, TooMuchWork, WrongKind, NoTemplate }
    impl RenderReason { pub const fn as_str(self) -> &'static str; }
    pub struct RenderFailure { pub reason: RenderReason, pub template: TemplateName, pub line: u32, pub column: u32 }
    pub struct Filter { pub name: &'static str, /* argument kinds, documentation */ }
    pub const FILTERS: &[Filter];
}
// changed
pub struct Manifest { /* … */ pub template_language: Option<TemplateLanguage> }
```

## application

```rust
pub mod templates {
    pub struct TemplateSource<'a> { pub name: &'a TemplateName, pub file: &'a Path, pub text: &'a [u8] }
    pub struct TemplateProblem { pub code: ProblemCode, pub file: PathBuf, pub line: u32, pub column: u32, pub message: String, pub help: Option<String> }
    impl From<TemplateProblem> for Problem;

    /// Compiles and renders templates. Implementations are pure: the same sources and context give the same result.
    pub trait TemplateEngine {
        type Templates: Send + Sync + 'static;
        /// Every problem of every template, or the compiled templates. Errors: the codes of research R10.
        fn compile(&self, language: TemplateLanguage, sources: &[TemplateSource<'_>]) -> Result<Self::Templates, Vec<TemplateProblem>>;
        /// Appends `name` rendered with `context` to `out`, within `TemplateLimits`. On failure `out` holds a prefix to discard.
        fn render(&self, templates: &Self::Templates, name: &TemplateName, context: &Value, time_zone: &TimeZoneName, out: &mut String) -> Result<(), RenderFailure>;
        /// The names of the compiled templates, in order.
        fn names<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName>;
    }

    /// Renders and tells: the span, the counter, the duration, and the warning of research R10.
    pub fn render<E: TemplateEngine, M: Metrics>(engine: &E, metrics: &M, theme: &ExtensionId, templates: &E::Templates, name: &TemplateName, context: &Value, time_zone: &TimeZoneName) -> Result<String, RenderFailure>;
}

pub mod extensions {
    // changed: one more port, which compiles the templates of themes
    pub struct CheckPorts<'a, F, D, V, W, M, E> { /* … */ pub templates: &'a E }
    // changed: the compiled templates of a theme that has any
    pub struct LoadedExtension<L, T> { /* … */ pub templates: Option<T> }
    /// Checks the package at `folder` as `seal_package` does before signing (a signature is not needed), and compiles its templates.
    /// Errors: `CheckError` with every problem, the templates' among them.
    pub fn try_templates<F, D, V, W, M, E: TemplateEngine>(ports: &CheckPorts<'_, F, D, V, W, M, E>, folder: &Path) -> Result<(Manifest, Option<E::Templates>), CheckError>;
}

// changed: problem codes of research R10
pub enum ProblemCode { /* … */ TemplateSyntax, TemplateUnknownTag, TemplateUnsafePlace, TemplateUnsafeOutput, TemplateBranches,
    TemplateMissing, TemplateCircle, TemplateBlockTwice, TemplateTooDeep, TemplateTooLarge, TemplateTooMany, TemplateEncoding, TemplateNotHtml, TemplateLanguage }
```

## adapter-config

```rust
/// A context written in TOML, the file `file`; `{ "$html" = "…" }` tables are handed to `clean`, which gives the HTML or refuses
/// it with a code and a message. Never yields `Value::Html` otherwise. Errors: every problem, each at its line and column.
pub fn template_context(file: &Path, text: &str, clean: impl FnMut(&str) -> Result<CleanedHtml, (ProblemCode, String)>) -> Result<Value, Invalid>;
```

## whisper

`theme_render::context_from_json(text, clean)`: the same, for JSON with `serde_json`; non-finite numbers are refused.

## adapter-templates

```rust
/// The engine: the guard in front of minijinja; a value without state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Templates;
impl TemplateEngine for Templates { type Templates = Compiled; /* … */ }
/// A theme's templates: a minijinja environment holding the rewritten templates, and the guard's maps of positions.
pub struct Compiled { /* … */ }
```

## testkit

```rust
pub mod fakes::templates { pub struct FakeTemplates { /* fixed outputs and failures by name */ } }
pub mod conformance::template_engine { pub fn check<E: TemplateEngine>(engine: &E) -> Result<(), String>; }
pub mod random_templates { pub struct RandomPage { pub template: String, pub places: Vec<Place> } pub fn page(seed: u64) -> RandomPage; }
```
