//! The settings of a test (specs/029-extension-configuration/contracts/test-file.md).

use std::path::Path;

use domain::extension::trial::{GivenSettings, RefusedSetting};
use domain::setting::SettingDeclarations;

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
