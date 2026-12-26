//! What visitors see of the placed widgets at a moment (research R5).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;

use domain::address::{Address, ArchiveDate, Target};
use domain::configuration::SiteConfiguration;
use domain::content::{ContentDate, ContentKind, TaxonomySlug, TermId};
use domain::html::RenderedContent;
use domain::template::CleanedHtml;
use domain::widget::{
    Heading, Kind, Link, Periods, Regions, Shown, ShownDate, ShownItem, ShownPeriod, ShownTag,
    ShownTerm, Widget, WidgetHtml, sizes,
};
use jiff::Timestamp;
use tracing::Span;

use super::not_shown::{WhyNotShown, cleaned};
use super::{HOST_LANGUAGE, Placed, PreparedRegions, PreparedWidget, ShownTitle};
use crate::configuration::redirects::site_path;
use crate::index::{ContentIndex, IndexError, IndexedItem, IndexedTerm};
use crate::menus::Finding;
use crate::proposals::InsertionMarkup;
use crate::serving::Validity;
use crate::visibility::Visitors;

/// The most terms in a list of categories, as entries in a menu.
const MAX_TERMS: usize = 500;

/// The widgets that `site` has placed, as `visitors` see them, and the moments at which they see the same. HTML
/// of the owner is cleaned by `markup`. Everything is found only among what visitors see, so nothing that is
/// hidden can be told from what is not there.
///
/// Runs in the span `whisper.regions.prepare`, with the number of regions and of widgets.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn prepare<I: ContentIndex, X: InsertionMarkup>(
    visitors: &Visitors<'_, I>,
    site: &SiteConfiguration,
    markup: &X,
) -> Result<(PreparedRegions, Validity), IndexError> {
    let regions = site.regions();
    if regions.all().is_empty() {
        return Ok((PreparedRegions::default(), Validity::default()));
    }
    prepare_span(regions).in_scope(|| {
        let mut preparing = Preparing::new(visitors, site, markup);
        let mut prepared = BTreeMap::new();
        for (region, widgets) in regions.all() {
            let mut placed = Vec::new();
            for widget in widgets {
                placed.extend(preparing.placed(widget)?);
            }
            prepared.insert(region.clone(), placed);
        }
        Ok((PreparedRegions(prepared), preparing.finding.validity))
    })
}

/// The span of preparing `regions`; not generic, so it is made once whatever the index.
fn prepare_span(regions: &Regions) -> Span {
    let widgets = regions.all().values();
    tracing::info_span!(
        "whisper.regions.prepare",
        regions = regions.all().len(),
        widgets = widgets.map(Vec::len).sum::<usize>(),
    )
}

/// Finds out what visitors see of widgets.
pub(super) struct Preparing<'a, I, X> {
    visitors: &'a Visitors<'a, I>,
    site: &'a SiteConfiguration,
    markup: &'a X,
    /// Finds what menus show, and has the moments at which everything found is the same.
    finding: Finding<'a, I>,
}

impl<'a, I: ContentIndex, X: InsertionMarkup> Preparing<'a, I, X> {
    /// Nothing found yet of what `visitors` of `site` see.
    pub(super) fn new(
        visitors: &'a Visitors<'a, I>,
        site: &'a SiteConfiguration,
        markup: &'a X,
    ) -> Self {
        Self {
            visitors,
            site,
            markup,
            finding: Finding::new(visitors, site),
        }
    }

    /// `widget` at its place; `None` if it has nothing to show.
    fn placed(&mut self, widget: &'a Widget) -> Result<Option<Placed>, IndexError> {
        if let Kind::Plugin(name) = &widget.kind {
            let place = Arc::new((widget.heading.clone(), name.clone()));
            return Ok(Some(Placed::Plugin(place)));
        }
        let shown = self.shown(&widget.kind)?.ok();
        Ok(shown.map(|shown| {
            let title = title(widget, self.site);
            let marked = marked(self.site);
            let base = self.site.base_address();
            Placed::Core(Arc::new(PreparedWidget::new(shown, title, marked, base)))
        }))
    }

    /// What visitors see of a widget of `kind`, or why they do not see it. Of one of a plugin they see nothing
    /// but what that gives for a page.
    pub(super) fn shown(
        &mut self,
        kind: &'a Kind,
    ) -> Result<Result<Shown, WhyNotShown>, IndexError> {
        let mut why = WhyNotShown::NothingToList;
        let shown = match kind {
            Kind::RecentPosts {
                kind,
                term,
                count,
                dates,
            } => {
                let term = term.as_ref();
                let items = self.recent(*kind, term, u64::from(count.get()), *dates)?;
                let gone = term.filter(|_| items.is_empty());
                let gone = gone.map(|term| self.visitors.index().term(term));
                if gone.transpose()?.is_some_and(|term| term.is_none()) {
                    why = WhyNotShown::Missing;
                }
                Some(Shown::RecentPosts(items))
            }
            Kind::Categories {
                taxonomy,
                counts,
                nested,
            } => Some(Shown::Categories(
                self.categories(taxonomy, *counts, *nested)?,
            )),
            Kind::TagCloud { taxonomy, count } => {
                let tags = self.tags(taxonomy, usize::from(count.get()))?;
                Some(Shown::TagCloud(tags))
            }
            Kind::Archives { by, count, counts } => {
                let periods = self.archives(*by, usize::from(count.get()), *counts)?;
                Some(Shown::Archives(periods))
            }
            Kind::Search => {
                why = WhyNotShown::NoSearch;
                let address = self.visitors.index().build().addresses().search();
                address.map(|address| Shown::Search(self.path(&address)))
            }
            Kind::Html(html) => {
                why = WhyNotShown::Html;
                self.html(html)
            }
            Kind::Menu(name) => {
                why = WhyNotShown::EmptyMenu;
                let menu = self.site.menus().all().get(name);
                let entries = menu.map(|menu| self.finding.shown(menu)).transpose()?;
                entries.map(Shown::Menu)
            }
            Kind::Plugin(_) => None,
        };
        Ok(shown.filter(|shown| !shown.is_empty()).ok_or(why))
    }

    /// Where `address` is on the site.
    fn path(&self, address: &Address) -> String {
        site_path(address, self.site.base_address())
    }

    /// Takes into account that a list may change with any item that appears.
    fn follow_content(&mut self) -> Result<(), IndexError> {
        let until = self.visitors.next_change()?;
        let from = Some(self.visitors.moment());
        self.finding.validity = self.finding.validity.and(Validity { from, until });
        Ok(())
    }

    /// The newest `count` items of `kind`, or of those with `term`.
    fn recent(
        &mut self,
        kind: ContentKind,
        term: Option<&TermId>,
        count: u64,
        dates: bool,
    ) -> Result<Vec<ShownItem>, IndexError> {
        self.follow_content()?;
        let ids = match term {
            Some(term) => self.visitors.archive(term, kind, 0, count),
            None => self.visitors.newest(kind, count),
        };
        let mut items = Vec::new();
        for id in ids? {
            let item = self.visitors.item(&id)?;
            items.extend(item.and_then(|item| self.item(&item, dates)));
        }
        Ok(items)
    }

    /// `item` in a list; `None` if it has no address.
    fn item(&self, item: &IndexedItem, dates: bool) -> Option<ShownItem> {
        let details = item.item.details();
        let date = details.dates.date().filter(|_| dates).map(|date| {
            let instant = date.instant();
            let zoned = self.site.time_zone().zone().to_datetime(instant);
            ShownDate {
                instant: instant.to_string(),
                day: zoned.date().to_string(),
            }
        });
        item.address.as_ref().map(|address| ShownItem {
            link: Link {
                name: details.title.as_str().to_owned(),
                address: self.path(address),
            },
            date,
        })
    }

    /// How many items the archive of `term` has.
    fn held(&self, term: &IndexedTerm) -> Result<u64, IndexError> {
        let target = Target::Term(term.term.id().clone());
        let kinds = self.visitors.kinds(&target).into_iter();
        kinds.map(|kind| self.visitors.count(&target, kind)).sum()
    }

    /// The link to the archive of `term`.
    fn term(&self, term: &IndexedTerm) -> Link {
        Link {
            name: term.term.name().as_str().to_owned(),
            address: self.path(&term.address),
        }
    }

    /// The first [`MAX_TERMS`] terms of `taxonomy` that have items, each below its parent if they are `nested`.
    fn categories(
        &mut self,
        taxonomy: &TaxonomySlug,
        counts: bool,
        nested: bool,
    ) -> Result<Vec<ShownTerm>, IndexError> {
        self.follow_content()?;
        let mut terms = self.visitors.index().terms(taxonomy)?;
        // Every term is followed by those below it, which the order of the paths as texts does not give.
        terms.sort_by(|one, other| levels(one).cmp(levels(other)));
        let mut found: Vec<(usize, ShownTerm)> = Vec::new();
        for term in terms {
            if found.len() == MAX_TERMS {
                break;
            }
            let held = self.held(&term)?;
            if held > 0 {
                let depth = if nested {
                    term.term.id().path().depth()
                } else {
                    1
                };
                let link = self.term(&term);
                let count = counts.then_some(held);
                let below = Vec::new();
                found.push((depth, ShownTerm { link, count, below }));
            }
        }
        Ok(tree(found))
    }

    /// The `count` terms of `taxonomy` with the most items, by their names.
    fn tags(&mut self, taxonomy: &TaxonomySlug, count: usize) -> Result<Vec<ShownTag>, IndexError> {
        self.follow_content()?;
        let mut found = Vec::new();
        for term in self.visitors.index().terms(taxonomy)? {
            let held = self.held(&term)?;
            if held > 0 {
                let link = self.term(&term);
                // Capital letters make no difference, and equal names have different addresses.
                found.push(((link.name.to_lowercase(), link.address.clone()), held, link));
            }
        }
        found.sort_by(|(one, many, _), (other, most, _)| {
            (Reverse(many), one).cmp(&(Reverse(most), other))
        });
        found.truncate(count);
        found.sort_by(|(one, ..), (other, ..)| one.cmp(other));
        let counts: Vec<u64> = found.iter().map(|(_, count, _)| *count).collect();
        let tags = found.into_iter().zip(sizes(&counts));
        Ok(tags
            .map(|((_, count, link), size)| ShownTag { link, count, size })
            .collect())
    }

    /// The newest `count` periods with posts, from the newest post backwards, so that those without cost nothing.
    fn archives(
        &mut self,
        by: Periods,
        count: usize,
        counts: bool,
    ) -> Result<Vec<ShownPeriod>, IndexError> {
        self.follow_content()?;
        let index = self.visitors.index();
        let (moment, kind) = (self.visitors.moment(), ContentKind::Post);
        let zone = self.site.time_zone();
        let mut until = Timestamp::MAX;
        let mut periods = Vec::new();
        while periods.len() < count {
            let newest = index.between(moment, kind, Timestamp::MIN, until, 0, 1)?;
            let item = newest.first().map(|id| self.visitors.item(id));
            let item = item.transpose()?.flatten();
            let instant = item.and_then(|item| {
                let date = item.item.details().dates.date();
                date.map(ContentDate::instant)
            });
            let period = instant.and_then(|instant| {
                let day = zone.zone().to_datetime(instant).date();
                let month = (by == Periods::Month).then(|| day.month());
                ArchiveDate::new(day.year(), month, None).ok()
            });
            let found = period.and_then(|date| {
                let target = Target::Date { kind, date };
                let address = index.build().addresses().target(&target);
                address.map(|address| (date, target, address))
            });
            let Some((date, target, address)) = found else {
                break;
            };
            let count = counts.then(|| self.visitors.count(&target, kind));
            periods.push(ShownPeriod {
                year: date.year(),
                month: date.month(),
                address: self.path(&address),
                count: count.transpose()?,
            });
            (until, _) = date.range(zone);
        }
        Ok(periods)
    }

    /// The owner's `html`, if all of it is permitted.
    fn html(&self, html: &WidgetHtml) -> Option<Shown> {
        let html = cleaned(self.markup, html, self.site.html()).ok()?;
        let outline = Vec::new();
        Some(Shown::Html(CleanedHtml::from(RenderedContent {
            html,
            outline,
            uses: Vec::new(),
        })))
    }
}

/// The slugs of the path of `term`, from the top.
fn levels(term: &IndexedTerm) -> std::str::Split<'_, char> {
    term.term.id().path().as_str().split('/')
}

/// The terms of `found`, each with its depth, as a tree. Each is followed by those below it, and none is deeper
/// than one below the term before it, as every parent of a term with items has them too.
fn tree(found: Vec<(usize, ShownTerm)>) -> Vec<ShownTerm> {
    // From the last to the first, what is deeper than a term is below it.
    let mut below: Vec<(usize, ShownTerm)> = Vec::new();
    for (depth, mut term) in found.into_iter().rev() {
        while let Some((_, child)) = below.pop_if(|(deeper, _)| *deeper > depth) {
            term.below.push(child);
        }
        below.push((depth, term));
    }
    below.into_iter().rev().map(|(_, term)| term).collect()
}

/// The language that marks WhisperCMS's own words on `site`; `None` if it is in the same, or says none.
pub(super) fn marked(site: &SiteConfiguration) -> Option<&'static str> {
    let language = site.language()?.as_str().split('-').next();
    (language != Some(HOST_LANGUAGE)).then_some(HOST_LANGUAGE)
}

/// The title of `widget` on `site`: the owner's, or the usual one of its kind.
pub(super) fn title(widget: &Widget, site: &SiteConfiguration) -> Option<ShownTitle> {
    let own = |text: &str| ShownTitle {
        text: text.to_owned(),
        own: true,
    };
    let named = |text: &str| ShownTitle {
        text: text.to_owned(),
        own: false,
    };
    let taxonomy = |slug: &TaxonomySlug| {
        if *slug == TaxonomySlug::categories() {
            Some(own("Categories"))
        } else if *slug == TaxonomySlug::tags() {
            Some(own("Tags"))
        } else {
            let declared = site.taxonomies().get(slug);
            declared.map(|taxonomy| named(taxonomy.name().as_str()))
        }
    };
    match &widget.heading {
        Heading::Own(title) => return Some(named(title.as_str())),
        Heading::None => return None,
        Heading::Usual => {}
    }
    match &widget.kind {
        Kind::RecentPosts {
            kind: ContentKind::Post,
            ..
        } => Some(own("Recent posts")),
        Kind::RecentPosts { kind, .. } => {
            let declared = site.content_types().get(*kind);
            declared.map(|declared| named(declared.name().as_str()))
        }
        Kind::Categories { taxonomy: slug, .. } | Kind::TagCloud { taxonomy: slug, .. } => {
            taxonomy(slug)
        }
        Kind::Search => Some(own("Search")),
        Kind::Archives { .. } => Some(own("Archives")),
        Kind::Html(_) | Kind::Menu(_) | Kind::Plugin(_) => None,
    }
}
