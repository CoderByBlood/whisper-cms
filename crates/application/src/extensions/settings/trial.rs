//! The settings of a test (specs/029-extension-configuration/contracts/test-file.md).

use std::path::Path;

use domain::extension::trial::{GivenSettings, RefusedSetting};
use domain::setting::{FileValues, SettingDeclarations};

use super::files::{told, values};
use crate::configuration::{Key, Node, Problem};

/// What the settings `given` in a test are to an extension that declares `declared`, with the messages that
/// `whisper validate` has for those that are refused.
#[must_use]
pub fn trial_settings(declared: &SettingDeclarations, given: &[(Key, Node)]) -> GivenSettings {
    let (values, found) = values(declared, given);
    let refused = found.iter().map(|one| {
        let problem = told(Path::new(""), given, one, declared);
        RefusedSetting {
            setting: problem.setting.clone().unwrap_or_default(),
            message: message(&problem),
        }
    });
    GivenSettings {
        refused: refused.collect(),
        values,
    }
}

/// What the values `given` in the `table` of the manifest `file` of a child theme are to its parent, which
/// declares `declared`, as those of a settings file (specs/033-child-themes research R7).
pub(crate) fn child_defaults(
    (file, table): (&Path, &str),
    declared: &SettingDeclarations,
    given: &[(Key, Node)],
) -> (FileValues, Vec<Problem>) {
    let (values, found) = values(declared, given);
    let problems = found.iter().map(|one| {
        let mut problem = told(file, given, one, declared);
        problem.setting = problem.setting.map(|name| format!("{table}.{name}"));
        problem
    });
    (values, problems.collect())
}

/// All that `problem` says, in one line.
fn message(problem: &Problem) -> String {
    let Problem {
        message,
        expected,
        help,
        ..
    } = problem;
    // The message about a wrong type has it already.
    let expected = expected.iter().filter(|one| !message.contains(*one));
    let expected = expected.map(|one| format!("expected {one}"));
    let parts: Vec<_> = std::iter::once(message.clone())
        .chain(expected)
        .chain(help.clone())
        .collect();
    parts.join("; ")
}
