//! What a body asks when only its mistakes are of interest.

use std::collections::{BTreeMap, HashSet};

use domain::content::{LinkTarget, PatternName};
use domain::html::AddressUse;

use crate::markup::{ContentMarkup, LinkAnswer, MarkupRules, Source};

/// Answers a body so that every value which can never lead anywhere is a mistake.
pub(crate) struct Judge<'a> {
    /// The file of the body, from the top of the repository.
    pub(crate) file: String,
    /// The bodies of the patterns.
    pub(crate) patterns: &'a BTreeMap<PatternName, String>,
    /// The files of all items of the site, if it matters whether one is there.
    pub(crate) items: Option<&'a HashSet<String>>,
}

impl Source for Judge<'_> {
    fn address(
        &mut self,
        document: Option<&PatternName>,
        written: &str,
        used: AddressUse,
    ) -> LinkAnswer {
        let file = document.map(PatternName::file);
        let target = LinkTarget::in_file(file.as_ref().unwrap_or(&self.file), written, used);
        let is_there = |path: &str| self.items.is_none_or(|items| items.contains(path));
        match target {
            Err(error) => LinkAnswer::Refused(error.to_string()),
            Ok(LinkTarget::ContentFile { path, .. }) if !is_there(path.as_str()) => {
                LinkAnswer::Refused("names no item of the site".to_owned())
            }
            Ok(_) => LinkAnswer::Leads(written.to_owned()),
        }
    }

    fn pattern(&mut self, name: &PatternName) -> Option<String> {
        self.patterns.get(name).cloned()
    }
}

/// How many mistakes `patterns` have themselves in what they use, as `markup` reads them under `rules`. One that shows
/// only where a pattern is used counts there.
pub(crate) fn wrong_in_patterns(
    markup: &impl ContentMarkup,
    rules: MarkupRules<'_>,
    patterns: &BTreeMap<PatternName, String>,
) -> usize {
    let wrong = patterns.iter().map(|(name, body)| {
        let judge = Judge {
            file: name.file(),
            patterns,
            items: None,
        };
        let rendered = markup.render(body, rules, judge);
        rendered.map_or(0, |rendered| rendered.problems.len())
    });
    wrong.sum()
}
