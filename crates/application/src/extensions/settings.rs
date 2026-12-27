//! The settings of extensions: what an extension declares, and what a site gives it
//! (specs/029-extension-configuration).

mod check;
pub(super) mod declared;
mod files;
mod media;
mod trial;

pub use check::{CheckedSettings, InEnvironment, check_settings};
pub(super) use declared::settings;
pub use declared::{SETTING_SCHEMA, VALUE_SCHEMA, declarations};
pub use files::{SETTINGS_FILE_SCHEMA, SettingsFiles, SettingsReview, SiteSettings};
pub use media::{SettingMedium, review_media};
pub(crate) use trial::child_defaults;
pub use trial::trial_settings;

use std::path::Path;

use domain::content::FieldProblem;
use domain::setting::{Refusal, SettingPart, SettingProblem};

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
        .at(position(node, problem))
        .setting(whole);
    match refusal {
        Refusal::WrongType { expected, .. } => told.expected(expected),
        _ => told,
    }
}

/// Where in `node`, the value of a setting, what `problem` is about is written.
fn position(node: &Node, problem: &SettingProblem) -> Position {
    let (key, value) = place(node, problem.part());
    key.filter(|_| problem.refusal == Refusal::UnknownField)
        .unwrap_or(value)
}

/// Where `part` of `node`, the value of a setting, is written, after where the key of its field is.
fn place(node: &Node, part: SettingPart<'_>) -> (Option<Position>, Position) {
    let entry = item(node, part.entry);
    let field = match &entry.value {
        Value::Table(fields) => {
            let named = |name: &String| part.field == Some(name);
            fields.iter().find(|(key, _)| named(&key.name))
        }
        _ => None,
    };
    field.map_or((None, entry.position), |(key, value)| {
        (Some(key.position), item(value, part.item).position)
    })
}

/// The value `at` of the list `node`, or `node` itself.
fn item(node: &Node, at: Option<usize>) -> &Node {
    match &node.value {
        Value::Array(items) => at.and_then(|at| items.get(at)).unwrap_or(node),
        _ => node,
    }
}
