//! The pages that a new instance has to show before visitors get it (specs/040-blue-green-swaps research R6).

use std::fmt;

use domain::address::Address;
use domain::configuration::SiteConfiguration;
use domain::content::{ContentKind, TaxonomySlug};
use jiff::Timestamp;

use super::{Answer, AnswerError, Answers};
use crate::configuration::redirects::site_path;
use crate::extensions::RequestFacts;
use crate::index::{ContentIndex, IndexError};
use crate::visibility::Visitors;

/// What sort of page a sample is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SampleKind {
    /// What is at the home address.
    Front,
    /// A listing at another address.
    Listing,
    /// An item of this type.
    Item(ContentKind),
    /// The archive of a term of this taxonomy.
    Archive(TaxonomySlug),
    /// The search page.
    Search,
    /// What a visitor gets where nothing is.
    NotFound,
}

impl fmt::Display for SampleKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Front => formatter.write_str("the front page"),
            Self::Listing => formatter.write_str("a listing"),
            Self::Item(kind) => write!(formatter, "an item of `{}`", kind.folder()),
            Self::Archive(taxonomy) => write!(formatter, "an archive of `{taxonomy}`"),
            Self::Search => formatter.write_str("the search page"),
            Self::NotFound => formatter.write_str("the page for an address where nothing is"),
        }
    }
}

/// One page of a kind that a site has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// The kind.
    pub kind: SampleKind,
    /// The path that a visitor asks for.
    pub path: String,
}

/// A page that is not shown.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}, `{}`, is not shown: {reason}", sample.kind, sample.path)]
pub struct Unshown {
    /// Which.
    pub sample: Sample,
    /// Why, for the log: nothing of the page.
    pub reason: String,
    /// Whether the site could not be read, which can pass; otherwise it is the theme that fails.
    pub passing: bool,
}

/// Where nothing is, unless somebody means to.
const NOWHERE: &str = "whisper-sample-of-an-address-where-nothing-is";

/// One page of each kind that `visitors` of this `site` can see: the first of its kind. A site that names no theme has none,
/// as the built-in pages are what it wants. Terms and types without a visible item have none.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn samples(
    visitors: &Visitors<'_, impl ContentIndex>,
    site: &SiteConfiguration,
) -> Result<Vec<Sample>, IndexError> {
    if site.theme().is_none() {
        return Ok(Vec::new());
    }
    let base = site.base_address();
    let build = visitors.index().build();
    let addresses = build.addresses();
    let home = Address::home();
    let sample = |kind, address: &Address| Sample {
        kind,
        path: site_path(address, base),
    };
    let mut all = vec![sample(SampleKind::Front, &home)];
    let mut listings = build
        .types
        .kinds()
        .filter_map(|kind| addresses.listing(kind));
    let listing = listings.find(|address| *address != home);
    all.extend(listing.map(|address| sample(SampleKind::Listing, &address)));
    for kind in build.types.kinds() {
        let first = visitors.items(kind, 0, 1)?.pop();
        let first = first.map_or(Ok(None), |id| visitors.item(&id))?;
        let address = first.and_then(|item| item.address);
        all.extend(address.map(|address| sample(SampleKind::Item(kind), &address)));
    }
    for taxonomy in build.taxonomies.iter() {
        for term in visitors.index().terms(taxonomy.slug())? {
            let id = term.term.id();
            let mut kinds = taxonomy.kinds().iter();
            let held = kinds.try_fold(false, |held, kind| {
                let held = held || !visitors.archive(id, *kind, 0, 1)?.is_empty();
                Ok::<_, IndexError>(held)
            });
            if held? {
                let kind = SampleKind::Archive(taxonomy.slug().clone());
                all.push(sample(kind, &term.address));
                break;
            }
        }
    }
    all.extend({ addresses.search() }.map(|address| sample(SampleKind::Search, &address)));
    all.push(Sample {
        kind: SampleKind::NotFound,
        path: format!("{}{NOWHERE}/", base.path()),
    });
    Ok(all)
}

/// Whether the `new` site shows its samples at `moment`: gives those that it does not show, and that the `old` one does
/// not either, of the same kind. No plugin is asked or told.
///
/// # Errors
///
/// The first that only the old one shows, or that the new one cannot read.
pub fn try_pages<N: Answers, O: Answers>(
    (new, samples): (&N, &[Sample]),
    (old, former): (&O, &[Sample]),
    moment: Timestamp,
) -> Result<Vec<Unshown>, Unshown> {
    let mut neither = Vec::new();
    for sample in samples {
        let Err(unshown) = shown(new, sample, moment) else {
            continue;
        };
        let before = former.iter().find(|one| one.kind == sample.kind);
        if unshown.passing || before.is_some_and(|before| shown(old, before, moment).is_ok()) {
            return Err(unshown);
        }
        neither.push(unshown);
    }
    Ok(neither)
}

/// Whether the theme of `site` shows `sample` at `moment`, or leads elsewhere from there.
fn shown(site: &impl Answers, sample: &Sample, moment: Timestamp) -> Result<(), Unshown> {
    let path = &sample.path;
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: path.clone(),
        query: None,
        headers: Vec::new(),
    };
    let answered =
        { site.find(path, None, moment) }.and_then(|finding| site.sample(finding, asked, moment));
    let unshown = |reason: String, passing| Unshown {
        sample: sample.clone(),
        reason,
        passing,
    };
    match answered {
        Ok(Answer::BuiltIn(_)) => {
            let reason = "the theme failed, so there would be the built-in page; the log says why";
            Err(unshown(reason.to_owned(), false))
        }
        Ok(Answer::ThemeFailed { reason }) => Err(unshown(reason, false)),
        Ok(Answer::NotFound | Answer::Malformed) => {
            Err(unshown("nothing is there".to_owned(), false))
        }
        Ok(Answer::ThemeUnavailable { .. }) => {
            Err(unshown("the theme cannot run now".to_owned(), true))
        }
        // Pages, and what leads to others. Whoever is busy says nothing about the commit.
        Ok(_) => Ok(()),
        Err(error) => {
            let passing = !matches!(error, AnswerError::Excess(_));
            Err(unshown(error.to_string(), passing))
        }
    }
}
