//! What a child theme and its parent are together, read plainly from the rules of specs/033-child-themes: the
//! definition that the host's resolving is checked against (SC-004). It shares no code with `domain`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::random_answers::{below, one};

/// Files that a theme may have. Two of them are one name but for capitals.
const FILES: [&str; 12] = [
    "templates/layout.html",
    "templates/index.html",
    "templates/single.html",
    "templates/parts/footer.html",
    "templates/parts/Footer.html",
    "templates/category-news.html",
    "templates/wide.html",
    "assets/site.css",
    "assets/Site.css",
    "assets/img/logo.svg",
    "assets/site.js",
    "assets/print.css",
];

/// Templates that a theme may offer.
const OFFERED: [&str; 3] = ["wide", "single", "gone"];

/// The kinds of items that they may be offered for.
const KINDS: [&str; 3] = ["post", "page", "item"];

/// The rules of what a theme accepts.
const RULES: [&str; 5] = ["status", "redirect", "headers", "content_policy", "scripts"];

/// Names of settings.
const SETTINGS: [&str; 5] = ["accent", "motto", "columns", "note", "tone"];

/// A theme, as the rules know it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlainTheme {
    /// The text of each file.
    pub files: BTreeMap<String, String>,
    /// The kind that each template is offered for.
    pub offers: BTreeMap<String, String>,
    /// What it says that it accepts.
    pub accepts: BTreeMap<String, bool>,
    /// The settings that it declares, each a text.
    pub settings: BTreeSet<String>,
    /// What it gives the settings of its parent.
    pub defaults: BTreeMap<String, String>,
}

impl PlainTheme {
    /// The tables of its manifest.
    #[must_use]
    pub fn tables(&self) -> String {
        let mut text = String::new();
        if !self.defaults.is_empty() {
            text.push_str("[defaults]\n");
        }
        for (name, value) in &self.defaults {
            let _ = writeln!(text, "{name} = \"{value}\"");
        }
        for name in &self.settings {
            let _ = writeln!(text, "[settings.{name}]\ntype = \"text\"");
        }
        if !self.settings.is_empty() {
            text.push_str("[capabilities.read-settings]\nneed = \"optional\"\n");
        }
        if !self.accepts.is_empty() {
            text.push_str("[accepts]\n");
        }
        for (rule, accepted) in &self.accepts {
            let _ = writeln!(text, "{rule} = {accepted}");
        }
        for (template, kind) in &self.offers {
            let _ = writeln!(
                text,
                "[templates.offers.{template}]\nname = \"One\"\nkinds = [\"{kind}\"]"
            );
        }
        text
    }

    /// Whether it has the template `name`.
    fn has(&self, name: &str) -> bool {
        self.files.contains_key(&format!("templates/{name}.html"))
    }
}

/// A child theme and its parent as one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlainResolved {
    /// The text of each file, and whether it is the child's.
    pub files: BTreeMap<String, (String, bool)>,
    /// The kind that each template is offered for.
    pub offers: BTreeMap<String, String>,
    /// What is refused.
    pub refused: BTreeSet<String>,
}

/// What `child` and its `parent` are together; `None` when they do not fit.
#[must_use]
pub fn plain_theme(child: &PlainTheme, parent: &PlainTheme) -> Option<PlainResolved> {
    // Two names that differ only in capitals.
    for file in child.files.keys() {
        for other in parent.files.keys() {
            if file != other && file.to_lowercase() == other.to_lowercase() {
                return None;
            }
        }
    }
    // An offer of a template that neither has.
    if child
        .offers
        .keys()
        .any(|name| !child.has(name) && !parent.has(name))
    {
        return None;
    }
    // A setting of both, and a value for one that the parent does not have.
    if !child.settings.is_disjoint(&parent.settings) {
        return None;
    }
    if child
        .defaults
        .keys()
        .any(|name| !parent.settings.contains(name))
    {
        return None;
    }
    let mut both = PlainResolved::default();
    for file in FILES {
        if let Some(text) = child.files.get(file) {
            both.files.insert(file.to_owned(), (text.clone(), true));
        } else if let Some(text) = parent.files.get(file) {
            both.files.insert(file.to_owned(), (text.clone(), false));
        }
    }
    for template in OFFERED {
        let kind = child.offers.get(template).or(parent.offers.get(template));
        both.offers
            .extend(kind.map(|kind| (template.to_owned(), kind.clone())));
    }
    for rule in RULES {
        let said = child.accepts.get(rule).or(parent.accepts.get(rule));
        if said == Some(&false) {
            both.refused.insert(rule.to_owned());
        }
    }
    Some(both)
}

/// A random theme that works by itself; one in `out_of` has each part.
fn theme(state: &mut u64, out_of: usize, name: &str) -> PlainTheme {
    let mut theme = PlainTheme::default();
    let has = |state: &mut u64| below(state, out_of) == 0;
    for file in FILES {
        let twin = |other: &String| other.to_lowercase() == file.to_lowercase();
        if has(state) && !theme.files.keys().any(twin) {
            theme
                .files
                .insert(file.to_owned(), format!("{file} of {name}"));
        }
    }
    for rule in RULES {
        if has(state) {
            theme.accepts.insert(rule.to_owned(), below(state, 2) == 0);
        }
    }
    for setting in SETTINGS {
        if has(state) {
            theme.settings.insert(setting.to_owned());
        }
    }
    theme
}

/// The random child and parent number `seed`. About half of the pairs fit.
#[must_use]
pub fn random_pair(seed: u64) -> (PlainTheme, PlainTheme) {
    let state = &mut (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut parent = theme(state, 2, "parent");
    for template in OFFERED {
        if parent.has(template) && below(state, 2) == 0 {
            let kind = one(state, &KINDS).to_owned();
            parent.offers.insert(template.to_owned(), kind);
        }
    }
    let mut child = theme(state, 5, "child");
    let clash = below(state, 8) == 0;
    child
        .settings
        .retain(|name| clash || !parent.settings.contains(name));
    let offered = one(state, &OFFERED);
    if below(state, 3) == 0 {
        let kind = one(state, &KINDS).to_owned();
        child.offers.insert(offered.to_owned(), kind);
    }
    let given = one(state, &SETTINGS);
    if below(state, 6) == 0 || parent.settings.contains(given) {
        child.defaults.insert(given.to_owned(), "given".to_owned());
    }
    (child, parent)
}
