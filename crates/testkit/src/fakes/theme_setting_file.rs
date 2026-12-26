//! The fake of the `ThemeSettingFile` port.

use application::configuration::{NotAdded, ThemeSettingFile};
use domain::policy::ExtensionId;

/// Adds the setting by looking at the lines, as far as the texts of tests need.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeThemeSetting;

impl ThemeSettingFile for FakeThemeSetting {
    fn with_theme(&self, text: &str, id: &ExtensionId) -> Result<String, NotAdded> {
        let (mut within_text, mut within_site) = (false, false);
        let (mut end, mut found) = (0, None);
        for line in text.split_inclusive('\n') {
            end += line.len();
            let code = line.split('#').next().unwrap_or_default().trim();
            if !within_text && code.starts_with('[') {
                within_site = code.replace(' ', "") == "[site]";
                found = found.or(within_site.then_some(end));
            }
            if within_site && code.starts_with("theme") {
                return Err(NotAdded::Named);
            }
            within_text ^= line.contains("\"\"\"");
        }
        let (before, after) = text.split_at(found.ok_or(NotAdded::NoTable)?);
        let line = format!("theme = \"{id}\"");
        Ok(match before {
            _ if before.ends_with("\r\n") => format!("{before}{line}\r\n{after}"),
            _ if before.ends_with('\n') => format!("{before}{line}\n{after}"),
            _ => format!("{before}\n{line}{after}"),
        })
    }
}
