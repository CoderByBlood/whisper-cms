//! The menus of the site, as a theme's code sees them.

use serde::{Deserialize, Serialize};

/// Whether a location of the theme has a menu, and how much is in it, as [`Request::menus`](super::Request::menus)
/// tells it for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuState {
    /// Whether the site assigned a menu to it.
    pub assigned: bool,
    /// How many entries are at the top, those that plugins add included.
    pub entries: usize,
}

/// An entry of a menu, as [`Site::menu`](super::Site::menu) gives it and as templates have it.
///
/// ```
/// use whispercms::Recorder;
/// use whispercms::theme::{MenuEntry, Site};
///
/// let about = MenuEntry {
///     label: "About".to_owned(),
///     address: Some("/about/".to_owned()),
///     ..MenuEntry::default()
/// };
/// let site = Recorder::new().with_menu("primary", vec![about.clone()]);
/// assert_eq!(site.menu("primary"), Ok(Some(vec![about])));
/// assert_eq!(site.menu("footer"), Ok(None));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuEntry {
    /// What visitors read.
    pub label: String,
    /// Where it leads; `None` for a heading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Whether it leads to the page that is shown.
    pub current: bool,
    /// Whether an entry below it does.
    pub above_current: bool,
    /// The entries below it.
    pub below: Vec<Self>,
}
