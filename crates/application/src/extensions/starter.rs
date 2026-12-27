//! The files of a new project, of a plugin or a theme, filled from their templates as pure text
//! (specs/024-extension-sdk research R15, specs/025-theme-runtime FR-027). `whisper extension new` writes them.

use domain::extension::project::Language;
use domain::extension::starter::{StarterFile, StarterSpec, display_name};
use domain::extension::{ExtensionKind, ExtensionVersion};
use domain::policy::ExtensionId;

/// The files of a plugin in Rust, in the order they are written.
const RUST: [&str; 7] = [
    "Cargo.toml",
    "src/lib.rs",
    "tests/hello.toml",
    "tests/notice.toml",
    "tests/hello.rs",
    "README.md",
    ".gitignore",
];

/// The files of a plugin in `AssemblyScript`, in the order they are written.
const ASSEMBLYSCRIPT: [&str; 7] = [
    "package.json",
    "assembly/index.ts",
    "assembly/tsconfig.json",
    "tests/hello.toml",
    "tests/notice.toml",
    "README.md",
    ".gitignore",
];

/// The files of a plugin in Rust that provides media, in the order they are written.
const RUST_MEDIA: [&str; 5] = [
    "Cargo.toml",
    "src/lib.rs",
    "tests/media.toml",
    "README.md",
    ".gitignore",
];

/// The files of a plugin in `AssemblyScript` that provides media, in the order they are written.
const ASSEMBLYSCRIPT_MEDIA: [&str; 6] = [
    "package.json",
    "assembly/index.ts",
    "assembly/tsconfig.json",
    "tests/media.toml",
    "README.md",
    ".gitignore",
];

/// The files of a theme in Rust, in the order they are written.
const RUST_THEME: [&str; 71] = [
    "Cargo.toml",
    "src/lib.rs",
    "templates/layout.html",
    "templates/index.html",
    "templates/home.html",
    "templates/archive.html",
    "templates/search.html",
    "templates/404.html",
    "templates/single.html",
    "templates/page.html",
    "templates/landing.html",
    "templates/parts/say.html",
    "templates/parts/words.html",
    "templates/parts/above.html",
    "templates/parts/below.html",
    "templates/parts/date.html",
    "templates/parts/entry.html",
    "templates/parts/list.html",
    "templates/parts/pages.html",
    "templates/parts/item.html",
    "templates/parts/media.html",
    "templates/parts/sort.html",
    "templates/parts/menu.html",
    "templates/parts/footer-menu.html",
    "templates/parts/missing.html",
    "templates/parts/footer.html",
    "templates/parts/sidebar.html",
    "templates/parts/widget.html",
    "templates/parts/widgets/recent-posts.html",
    "templates/parts/widgets/categories.html",
    "templates/parts/widgets/tag-cloud.html",
    "templates/parts/widgets/search.html",
    "templates/parts/widgets/archives.html",
    "templates/parts/widgets/menu.html",
    "templates/parts/widgets/html.html",
    "assets/site.css",
    "assets/mode.js",
    "tests/pages.toml",
    "tests/site/site.toml",
    "tests/site/media/boat.svg",
    "tests/site/media/tides.csv",
    "tests/site/content/posts/first.md",
    "tests/site/content/posts/second.md",
    "tests/site/content/posts/third.md",
    "tests/site/content/posts/long-title.md",
    "tests/site/content/posts/a-hundred-tags.md",
    "tests/site/content/posts/wide.md",
    "tests/site/content/posts/right-to-left.md",
    "tests/site/content/pages/about.md",
    "tests/site/content/pages/team.md",
    "tests/site/content/pages/sail-with-us.md",
    "tests/site/content/recipes/soup.md",
    "tests/site/content/taxonomies/categories.toml",
    "tests/front-page.toml",
    "tests/front-page/site.toml",
    "tests/front-page/content/pages/welcome.md",
    "tests/front-page/content/pages/news.md",
    "tests/front-page/content/posts/older.md",
    "tests/front-page/content/posts/newer.md",
    "tests/menus.toml",
    "tests/menus/site.toml",
    "tests/menus/content/pages/about.md",
    "tests/menus/content/pages/team.md",
    "tests/menus/content/pages/plans.md",
    "tests/widgets.toml",
    "tests/widgets/site.toml",
    "tests/widgets/content/posts/a-boat.md",
    "tests/widgets/content/taxonomies/categories.toml",
    "tests/pages.rs",
    "README.md",
    ".gitignore",
];

/// The files of a theme in `AssemblyScript`, in the order they are written.
const ASSEMBLYSCRIPT_THEME: [&str; 71] = [
    "package.json",
    "assembly/index.ts",
    "assembly/tsconfig.json",
    "templates/layout.html",
    "templates/index.html",
    "templates/home.html",
    "templates/archive.html",
    "templates/search.html",
    "templates/404.html",
    "templates/single.html",
    "templates/page.html",
    "templates/landing.html",
    "templates/parts/say.html",
    "templates/parts/words.html",
    "templates/parts/above.html",
    "templates/parts/below.html",
    "templates/parts/date.html",
    "templates/parts/entry.html",
    "templates/parts/list.html",
    "templates/parts/pages.html",
    "templates/parts/item.html",
    "templates/parts/media.html",
    "templates/parts/sort.html",
    "templates/parts/menu.html",
    "templates/parts/footer-menu.html",
    "templates/parts/missing.html",
    "templates/parts/footer.html",
    "templates/parts/sidebar.html",
    "templates/parts/widget.html",
    "templates/parts/widgets/recent-posts.html",
    "templates/parts/widgets/categories.html",
    "templates/parts/widgets/tag-cloud.html",
    "templates/parts/widgets/search.html",
    "templates/parts/widgets/archives.html",
    "templates/parts/widgets/menu.html",
    "templates/parts/widgets/html.html",
    "assets/site.css",
    "assets/mode.js",
    "tests/pages.toml",
    "tests/site/site.toml",
    "tests/site/media/boat.svg",
    "tests/site/media/tides.csv",
    "tests/site/content/posts/first.md",
    "tests/site/content/posts/second.md",
    "tests/site/content/posts/third.md",
    "tests/site/content/posts/long-title.md",
    "tests/site/content/posts/a-hundred-tags.md",
    "tests/site/content/posts/wide.md",
    "tests/site/content/posts/right-to-left.md",
    "tests/site/content/pages/about.md",
    "tests/site/content/pages/team.md",
    "tests/site/content/pages/sail-with-us.md",
    "tests/site/content/recipes/soup.md",
    "tests/site/content/taxonomies/categories.toml",
    "tests/front-page.toml",
    "tests/front-page/site.toml",
    "tests/front-page/content/pages/welcome.md",
    "tests/front-page/content/pages/news.md",
    "tests/front-page/content/posts/older.md",
    "tests/front-page/content/posts/newer.md",
    "tests/menus.toml",
    "tests/menus/site.toml",
    "tests/menus/content/pages/about.md",
    "tests/menus/content/pages/team.md",
    "tests/menus/content/pages/plans.md",
    "tests/widgets.toml",
    "tests/widgets/site.toml",
    "tests/widgets/content/posts/a-boat.md",
    "tests/widgets/content/taxonomies/categories.toml",
    "README.md",
    ".gitignore",
];

/// The files of a child theme, in the order they are written.
pub const CHILD: [&str; 7] = [
    "extension.toml",
    "tests/pages.toml",
    "tests/site/site.toml",
    "tests/site/content/posts/first.md",
    "tests/site/content/pages/about.md",
    "README.md",
    ".gitignore",
];

/// How a placeholder starts and ends in a template.
const OPEN: &str = "{{";
const CLOSE: &str = "}}";

/// Why the files could not be made: a fault of the templates, never of what was asked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StarterError {
    /// There is no template for a file.
    #[error("there is no template for `{path}`")]
    Missing {
        /// The file.
        path: &'static str,
    },
    /// A template has a placeholder that nothing fills.
    #[error("the template for `{path}` has the placeholder `{placeholder}`, which nothing fills")]
    Unfilled {
        /// The file.
        path: &'static str,
        /// The placeholder, with its braces.
        placeholder: String,
    },
}

/// The paths of the files of the project that `spec` describes, with `/` between folders.
#[must_use]
pub const fn paths(spec: &StarterSpec) -> &'static [&'static str] {
    match (spec.kind, spec.language) {
        (ExtensionKind::Plugin, Language::Rust) if spec.media => &RUST_MEDIA,
        (ExtensionKind::Plugin, Language::AssemblyScript) if spec.media => &ASSEMBLYSCRIPT_MEDIA,
        (ExtensionKind::Plugin, Language::Rust) => &RUST,
        (ExtensionKind::Plugin, Language::AssemblyScript) => &ASSEMBLYSCRIPT,
        (ExtensionKind::Theme, Language::Rust) => &RUST_THEME,
        (ExtensionKind::Theme, Language::AssemblyScript) => &ASSEMBLYSCRIPT_THEME,
    }
}

/// The files of the project that `spec` describes: each of [`paths`] with the text of its
/// template, which `template` gives for `spec` and the path, and its placeholders filled.
///
/// The placeholders are `{{id}}`, `{{name}}` (the name people see), `{{package}}` (the crate's
/// or package's name), `{{sdk}}` (the dependency on the SDK, as the language's settings write
/// it), and `{{sdk_test}}` (the dependency of a Rust project's tests on `whispercms-test`).
/// `{{ title }}`, with spaces, is an expression of a theme's own templates, and stays.
///
/// # Errors
///
/// [`StarterError::Missing`] when `template` has no text for a path, and
/// [`StarterError::Unfilled`] for a placeholder that is none of those.
pub fn files(
    spec: &StarterSpec,
    template: fn(&StarterSpec, &str) -> Option<&'static str>,
) -> Result<Vec<StarterFile>, StarterError> {
    let sdk = match spec.language {
        Language::Rust => spec.sdk.cargo("crates/sdk"),
        Language::AssemblyScript => spec.sdk.npm(),
    };
    let values = [
        ("id", spec.id.to_string()),
        ("name", spec.display_name()),
        ("package", spec.package_name()),
        ("sdk", sdk),
        ("sdk_test", spec.sdk.cargo("crates/sdk-test")),
    ];
    let template = |path: &str| template(spec, path);
    filled(paths(spec), template, &values)
}

/// The files of the project of the child theme `id`, for the version `version` of `parent` and those after it that
/// fit: each of [`CHILD`] with the text that `template` gives for its path, and its placeholders filled.
///
/// The placeholders are `{{id}}`, `{{name}}` (the name people see), `{{parent}}`, and `{{version}}` (the parent's).
///
/// # Errors
///
/// As [`files`].
pub fn child_files(
    id: &ExtensionId,
    (parent, version): (&ExtensionId, &ExtensionVersion),
    template: fn(&str) -> Option<&'static str>,
) -> Result<Vec<StarterFile>, StarterError> {
    let values = [
        ("id", id.to_string()),
        ("name", display_name(id)),
        ("parent", parent.to_string()),
        ("version", version.to_string()),
    ];
    filled(&CHILD, template, &values)
}

/// Each of `paths` with the text of its `template`, whose placeholders are filled with `values`.
fn filled(
    paths: &[&'static str],
    template: impl Fn(&str) -> Option<&'static str>,
    values: &[(&str, String)],
) -> Result<Vec<StarterFile>, StarterError> {
    paths
        .iter()
        .map(|&path| {
            let text = template(path).ok_or(StarterError::Missing { path })?;
            let filled = values.iter().fold(text.to_owned(), |text, (name, value)| {
                text.replace(&format!("{OPEN}{name}{CLOSE}"), value)
            });
            match unfilled(&filled) {
                Some(placeholder) => Err(StarterError::Unfilled { path, placeholder }),
                None => Ok(StarterFile { path, text: filled }),
            }
        })
        .collect()
}

/// The first placeholder left in `text`, with its braces.
fn unfilled(text: &str) -> Option<String> {
    let mut opened = text.split(OPEN).skip(1);
    let after = opened.find(|after| !after.starts_with(' '))?;
    let name = after.split_once(CLOSE).map_or(after, |(name, _)| name);
    Some(format!("{OPEN}{name}{CLOSE}"))
}
