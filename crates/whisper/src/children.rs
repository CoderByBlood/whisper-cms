//! What reports say of a child theme and its parent (specs/033-child-themes contracts/whisper-cli.md).

use std::fmt::Write as _;

use application::themes::ResolvedTheme;
use domain::extension::PackagePath;
use serde_json::{Value, json};

/// The report for people on `theme`: the two themes, and each file that is the child's.
pub fn lines<T>(theme: &ResolvedTheme<T>) -> String {
    let ((child, version), (parent, of)) = (&theme.child, &theme.code);
    let mut text = format!("{child} {version}, with its parent {parent} {of}\n");
    for (word, files) in [("overrides", &theme.overrides), ("adds     ", &theme.adds)] {
        for file in files {
            let _ = writeln!(text, "  {word} {file}");
        }
    }
    text
}

/// The same for programs.
pub fn json<T>(theme: &ResolvedTheme<T>) -> Value {
    let files =
        |files: &[PackagePath]| -> Vec<String> { files.iter().map(ToString::to_string).collect() };
    json!({
        "id": theme.child.0.to_string(),
        "version": theme.child.1.to_string(),
        "parent": { "id": theme.code.0.to_string(), "version": theme.code.1.to_string() },
        "overrides": files(&theme.overrides),
        "adds": files(&theme.adds),
    })
}
