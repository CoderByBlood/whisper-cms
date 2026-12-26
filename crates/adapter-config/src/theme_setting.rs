//! The `ThemeSettingFile` port: names a theme in the text of a `site.toml`, and changes nothing else in it
//! (specs/032-default-theme research R13).

use application::configuration::{NotAdded, ThemeSettingFile};
use domain::policy::ExtensionId;
use toml::{Table, Value};

use crate::TomlFiles;

/// The table of the setting, and its name.
const SITE: &str = "site";
const THEME: &str = "theme";

impl ThemeSettingFile for TomlFiles {
    fn with_theme(&self, text: &str, id: &ExtensionId) -> Result<String, NotAdded> {
        let mut wanted: Table = text.parse().map_err(|_| NotAdded::NoTable)?;
        let Some(Value::Table(site)) = wanted.get_mut(SITE) else {
            return Err(NotAdded::NoTable);
        };
        if site.contains_key(THEME) {
            return Err(NotAdded::Named);
        }
        site.insert(THEME.to_owned(), Value::String(id.to_string()));
        // What looks like the line of the table may be within a text or an array. So the result is read,
        // and must be what is wanted.
        headers(text)
            .map(|at| added(text, at, id))
            .find(|text| text.parse::<Table>().as_ref() == Ok(&wanted))
            .ok_or(NotAdded::NoTable)
    }
}

/// Where each line ends that looks like `[site]`.
fn headers(text: &str) -> impl Iterator<Item = usize> {
    let ends = text.split_inclusive('\n').scan(0, |end, line| {
        *end += line.len();
        Some((line, *end))
    });
    ends.filter(|(line, _)| is_header(line)).map(|(_, end)| end)
}

/// Whether `line` is `[site]`, perhaps with spaces and a comment.
fn is_header(line: &str) -> bool {
    let code = line.split_once('#').map_or(line, |(code, _)| code).trim();
    let inner = code.strip_prefix('[').and_then(|c| c.strip_suffix(']'));
    inner.map(str::trim) == Some(SITE)
}

/// `text` with the setting at `at`, where a line ends, with the line end that this line has.
fn added(text: &str, at: usize, id: &ExtensionId) -> String {
    let (before, after) = text.split_at(at);
    let line = format!("{THEME} = \"{id}\"");
    if before.ends_with("\r\n") {
        format!("{before}{line}\r\n{after}")
    } else if before.ends_with('\n') {
        format!("{before}{line}\n{after}")
    } else {
        format!("{before}\n{line}{after}")
    }
}
