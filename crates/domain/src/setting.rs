//! The settings of extensions: what an extension declares, the values that a site gives it, and which of
//! them applies in an environment (specs/029-extension-configuration/data-model.md).
//!
//! A value exists only once it was checked against its declaration:
//!
//! ```compile_fail
//! let value = domain::setting::SettingValue(5);
//! ```

mod declared;
mod kind;
mod place;
mod resolved;
mod toml;
mod value;

pub use crate::content::FieldName as SettingName;
pub use declared::{
    About, Group, GroupField, SettingChange, SettingDeclaration, SettingDeclarations, Shape, Single,
};
pub use kind::SettingType;
pub use place::{SETTINGS_DIRECTORY, SETTINGS_FILE_SCHEMA, SettingsPlace};
pub use resolved::{FileValues, Reading, Settings, Source, Unresolved};
pub(crate) use toml::table;
pub use value::{Color, Refusal, SettingAddress, SettingPart, SettingProblem, SettingValue};
