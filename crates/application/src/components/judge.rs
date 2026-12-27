//! What a body asks when only its mistakes are of interest.

use std::collections::{BTreeMap, HashSet};

use domain::content::{LinkTarget, PatternName};
use domain::html::AddressUse;
use domain::media::Library;

use crate::configuration::walk::shown;
use crate::content::Wanted;
use crate::markup::{ContentMarkup, LinkAnswer, MarkupRules, Source};

/// Answers a body so that every value which can never lead anywhere is a mistake.
pub(crate) struct Judge<'a, M> {
    /// The file of the body, from the top of the repository.
    pub(crate) file: String,
    /// The bodies of the patterns.
    pub(crate) patterns: &'a BTreeMap<PatternName, String>,
    /// The files of all items of the site, if it matters whether one is there.
    pub(crate) items: Option<&'a HashSet<String>>,
    /// Whether visitors get a file in `media/`, which is always so if it does not matter.
    pub(crate) has_media: M,
    /// The sources of media of the site, if it matters whether one is there.
    pub(crate) library: Option<&'a Library>,
    /// The media that are not there, each by what is said of it.
    pub(crate) gone: &'a mut BTreeMap<String, Wanted>,
}

impl<M> Judge<'_, M> {
    /// The answer for `wanted`, which is not there and is `written` so.
    fn gone(&mut self, written: &str, wanted: Wanted) -> LinkAnswer {
        let reason = format!("names `{}`, which is not there", shown(written));
        self.gone.insert(reason.clone(), wanted);
        LinkAnswer::Refused(reason)
    }
}

impl<M: Fn(&str) -> bool> Source for Judge<'_, M> {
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
            Ok(LinkTarget::Media { path, .. }) if !(self.has_media)(path.as_str()) => {
                self.gone(written, Wanted::File(path.as_str().to_owned()))
            }
            Ok(LinkTarget::Library { source, name, .. })
                if self.library.is_some_and(|library| !library.has(&source)) =>
            {
                self.gone(written, Wanted::Library(source, name))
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
            has_media: |_: &str| true,
            library: None,
            gone: &mut BTreeMap::new(),
        };
        let rendered = markup.render(body, rules, judge);
        rendered.map_or(0, |rendered| rendered.problems.len())
    });
    wrong.sum()
}
