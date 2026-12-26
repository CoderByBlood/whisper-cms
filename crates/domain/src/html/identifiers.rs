//! Identifiers in cleaned HTML (specs/035-theme-regions-widgets research R7).

use super::text::tag;

/// Whether an element of `cleaned`, HTML that the sanitizer has written, has an `id`. One that is only in
/// a text or in the value of another attribute does not count.
///
/// ```
/// use domain::html::has_identifiers;
///
/// assert!(has_identifiers("<p id=\"main\">a</p>"));
/// assert!(!has_identifiers("<p title=\"an id=1\">id=\"main\"</p>"));
/// ```
#[must_use]
pub fn has_identifiers(cleaned: &str) -> bool {
    let mut rest = cleaned;
    while let Some(at) = rest.find('<') {
        rest = rest.get(at..).unwrap_or_default();
        let length = tag(rest);
        // Between quotes are values, and before each the name that it is of.
        let mut names = rest.get(..length).unwrap_or_default().split('"').step_by(2);
        if names.any(|name| name.ends_with(" id=")) {
            return true;
        }
        rest = rest.get(length..).unwrap_or_default();
    }
    false
}
