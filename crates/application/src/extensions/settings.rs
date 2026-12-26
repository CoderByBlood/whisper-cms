//! The settings of extensions: what an extension declares, and what a site gives it
//! (specs/029-extension-configuration).

mod check;
pub(super) mod declared;
mod files;
mod trial;

pub use check::{CheckedSettings, InEnvironment, check_settings};
pub(super) use declared::settings;
pub use declared::{SETTING_SCHEMA, VALUE_SCHEMA, declarations};
pub use files::{SETTINGS_FILE_SCHEMA, SettingsFiles, SettingsReview, SiteSettings};
pub(crate) use trial::child_defaults;
pub use trial::trial_settings;

use std::path::Path;

use domain::content::FieldProblem;
use domain::setting::{Refusal, SettingProblem};

use crate::configuration::validate::code_of;
use crate::configuration::{Node, Position, Problem, ProblemCode, Value};

/// The problem that the value at `node` of the setting `setting`, in `file`, is refused as `problem` says,
/// at the part of it that is wrong. It never has the value (FR-012).
fn refused(file: &Path, setting: &str, node: &Node, problem: &SettingProblem) -> Problem {
    let whole = format!("{setting}{}", problem.part());
    let refusal = &problem.refusal;
    let code = match refusal {
        Refusal::WrongType { .. } => ProblemCode::WrongType,
        Refusal::Invalid(error) => code_of(error),
        Refusal::Rule(FieldProblem::Missing) => ProblemCode::MissingSetting,
        Refusal::Rule(_) => ProblemCode::InvalidValue,
        Refusal::UnknownSetting | Refusal::UnknownField => ProblemCode::UnknownSetting,
    };
    let told = Problem::new(code, file, format!("`{whole}` {refusal}"))
        .at(place(node, problem))
        .setting(whole);
    match refusal {
        Refusal::WrongType { expected, .. } => told.expected(expected),
        _ => told,
    }
}

/// Where in `node`, the value of a setting, what `problem` is about is written.
fn place(node: &Node, problem: &SettingProblem) -> Position {
    let entry = item(node, problem.entry);
    let field = match &entry.value {
        Value::Table(fields) => {
            let named = |name: &String| problem.field.as_ref() == Some(name);
            fields.iter().find(|(key, _)| named(&key.name))
        }
        _ => None,
    };
    match field {
        None => entry.position,
        Some((key, _)) if problem.refusal == Refusal::UnknownField => key.position,
        Some((_, value)) => item(value, problem.item).position,
    }
}

/// The value `at` of the list `node`, or `node` itself.
fn item(node: &Node, at: Option<usize>) -> &Node {
    match &node.value {
        Value::Array(items) => at.and_then(|at| items.get(at)).unwrap_or(node),
        _ => node,
    }
}
