//! The settings that a test gives an extension, and which of them it expects to be refused
//! (specs/029-extension-configuration/contracts/test-file.md).

use std::collections::BTreeSet;

use super::{Difference, Trial};
use crate::configuration::BaseAddress;
use crate::media::Library;
use crate::setting::{FileValues, SettingDeclarations, Settings, Unresolved};

/// The settings of a test, checked against the manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GivenSettings {
    /// The values that are right.
    pub values: FileValues,
    /// The others, in the order of the file.
    pub refused: Vec<RefusedSetting>,
}

/// A setting for which a server would not load the extension. It never has the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedSetting {
    /// Which, and which part of it, such as `rates[1].country`; [`RefusedSetting::ALL`] when the values are
    /// too large together.
    pub setting: String,
    /// Why, for people.
    pub message: String,
}

impl RefusedSetting {
    /// The name for all settings together.
    pub const ALL: &'static str = "*";
}

/// Why a test has no steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsettled {
    /// The settings that are refused.
    pub refused: Vec<RefusedSetting>,
    /// What differs from those that the test expects to be refused.
    pub differences: Vec<Difference>,
}

impl Trial {
    /// The settings that this gives an extension that declares `declared`, on a site at `base`. What this does
    /// not say is as in `child`, the values that a child theme gives its parent.
    ///
    /// # Errors
    ///
    /// [`Unsettled`] when a setting is refused, or has no value and needs one, or this expects that.
    pub fn settle(
        &self,
        (declared, child): (&SettingDeclarations, &FileValues),
        base: &BaseAddress,
    ) -> Result<Settings, Unsettled> {
        let mut refused = self.settings.refused.clone();
        let settled = Settings::new(
            declared,
            &self.settings.values.over(child),
            base,
            Library::NONE,
        );
        // What is refused has no value either, which is no news.
        let known: BTreeSet<_> = refused.iter().map(|one| root(&one.setting)).collect();
        let more: Vec<_> = match &settled {
            Ok(_) => Vec::new(),
            Err(Unresolved::Missing(names)) => names
                .iter()
                .filter(|name| !known.contains(name.as_str()))
                .map(|name| RefusedSetting {
                    setting: name.to_string(),
                    message: format!("`{name}` needs a value, and has none"),
                })
                .collect(),
            Err(Unresolved::TooLarge(bytes)) => vec![RefusedSetting {
                setting: RefusedSetting::ALL.to_owned(),
                message: format!(
                    "the values take {bytes} bytes, and may take {}",
                    Settings::MAX
                ),
            }],
        };
        refused.extend(more);
        match settled {
            Ok(settings) if refused.is_empty() && self.refused_settings.is_empty() => Ok(settings),
            _ => Err(Unsettled {
                differences: compare(&self.refused_settings, &refused),
                refused,
            }),
        }
    }
}

/// The name of the setting that `place` is a part of.
fn root(place: &str) -> &str {
    place.split_once('[').map_or(place, |(name, _)| name)
}

/// How the settings `found` to be refused differ from those `expected` to be.
fn compare(expected: &BTreeSet<String>, found: &[RefusedSetting]) -> Vec<Difference> {
    let field = |setting: &str| format!("settings.{setting}");
    let others = found.iter().filter(|one| !expected.contains(&one.setting));
    let others = others.map(|one| Difference {
        field: field(&one.setting),
        expected: "a value that is taken".to_owned(),
        found: one.message.clone(),
    });
    let taken = |setting: &&String| !found.iter().any(|one| one.setting == **setting);
    let taken = expected.iter().filter(taken).map(|setting| Difference {
        field: field(setting),
        expected: "a refusal".to_owned(),
        found: "none".to_owned(),
    });
    others.chain(taken).collect()
}
