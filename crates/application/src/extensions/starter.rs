//! The files of a new plugin project, filled from their templates as pure text (specs/024-extension-sdk
//! research R15). `whisper extension new` writes them.

use domain::extension::project::Language;
use domain::extension::starter::{StarterFile, StarterSpec};

/// The files of a Rust project, in the order they are written.
const RUST: [&str; 6] = [
    "Cargo.toml",
    "src/lib.rs",
    "tests/hello.toml",
    "tests/hello.rs",
    "README.md",
    ".gitignore",
];

/// The files of an `AssemblyScript` project, in the order they are written.
const ASSEMBLYSCRIPT: [&str; 6] = [
    "package.json",
    "assembly/index.ts",
    "assembly/tsconfig.json",
    "tests/hello.toml",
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

/// The paths of the files of a project in `language`, with `/` between folders.
#[must_use]
pub const fn paths(language: Language) -> &'static [&'static str] {
    match language {
        Language::Rust => &RUST,
        Language::AssemblyScript => &ASSEMBLYSCRIPT,
    }
}

/// The files of the project that `spec` describes: each of [`paths`] with the text of its
/// template, which `template` gives for the language and the path, and its placeholders filled.
///
/// The placeholders are `{{id}}`, `{{name}}` (the name people see), `{{package}}` (the crate's
/// or package's name), `{{sdk}}` (the dependency on the SDK, as the language's settings write
/// it), and `{{sdk_test}}` (the dependency of a Rust project's tests on `whispercms-test`).
///
/// # Errors
///
/// [`StarterError::Missing`] when `template` has no text for a path, and
/// [`StarterError::Unfilled`] for a placeholder that is none of those.
pub fn files(
    spec: &StarterSpec,
    template: fn(Language, &str) -> Option<&'static str>,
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
    paths(spec.language)
        .iter()
        .map(|&path| {
            let text = template(spec.language, path).ok_or(StarterError::Missing { path })?;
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
    let (_, after) = text.split_once(OPEN)?;
    let name = after.split_once(CLOSE).map_or(after, |(name, _)| name);
    Some(format!("{OPEN}{name}{CLOSE}"))
}
