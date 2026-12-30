//! One commit's site at one moment: what a whole answer is made from (specs/025-theme-runtime
//! FR-013).

use std::borrow::Borrow;
use std::sync::{Arc, OnceLock};

use domain::address::{PageNumber, Target};
use domain::component::Components;
use domain::configuration::SiteConfiguration;
use domain::content::{ContentId, ContentKind, VisibleFrom};
use domain::discovery::SiteIcon;
use domain::html::RenderedContent;
use domain::media::Library;
use domain::search::{SearchTerms, Typed};
use domain::template::Value;
use jiff::Timestamp;

use super::ports::{AnswerError, Kept, KeptPrepared, Prepared, RenderedItems, Validity};
use crate::content::SiteRules;
use crate::index::{Among, ContentIndex, IndexError, IndexedItem};
use crate::markup::ContentMarkup;
use crate::menus;
use crate::places::{Places, Turn};
use crate::proposals::InsertionMarkup;
use crate::regions;
use crate::search::{SearchError, SearchPage, SearchQuestion, search, searched_kinds};
use crate::telemetry::catalogue::CONTENT_RENDERS;
use crate::telemetry::{Label, Metrics};
use crate::visibility::{ItemDates, Visitors};

/// Where what is made of a site is read, which decides how its addresses are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reader {
    /// On the site: addresses begin with `/`.
    #[default]
    Visitor,
    /// In a feed, anywhere: addresses are whole, each item has its identity and a summary, and only as
    /// much text as feeds have (specs/031-feeds research R7).
    Subscriber,
}

/// What templates and handlers are told of one site as a whole. It is the same for every page, so it is made
/// once and kept: one of these belongs to one index and one configuration.
///
/// ```
/// let about = application::serving::AboutSite::default();
/// ```
#[derive(Debug, Default)]
pub struct AboutSite {
    /// For pages.
    visitor: OnceLock<Value>,
    /// For feeds.
    subscriber: OnceLock<Value>,
    /// The dates that feeds need of items with parents.
    pub(crate) dates: ItemDates,
}

impl AboutSite {
    /// What is kept for `reader`, which `make` makes the first time.
    pub(crate) fn of(&self, reader: Reader, make: impl FnOnce() -> Value) -> Value {
        let kept = match reader {
            Reader::Visitor => &self.visitor,
            Reader::Subscriber => &self.subscriber,
        };
        kept.get_or_init(make).clone()
    }
}

/// What visitors see of a site at one moment, with what helps to show it.
#[derive(Debug)]
pub struct SiteView<'a, I, K, P, M, Q: Places> {
    /// The index of the commit.
    pub index: &'a I,
    /// The configuration of the commit.
    pub site: &'a SiteConfiguration,
    /// The components of the plugins that are loaded.
    pub components: &'a Components,
    /// The sources of media that the site names.
    pub library: &'a Library,
    /// What is told of it as a whole.
    pub about: &'a AboutSite,
    /// What was rendered and counted before.
    pub rendered: &'a K,
    /// Reads the bodies of items.
    pub markup: &'a P,
    /// Where everything is counted.
    pub metrics: &'a M,
    /// When its searches may run.
    pub turn: Turn<'a, Q>,
    /// The moment.
    pub moment: Timestamp,
    /// Where it is read.
    pub reader: Reader,
    /// Whether search engines are asked not to list it.
    pub kept_out: bool,
    /// Its icon.
    pub icon: Option<&'a SiteIcon>,
}

/// The field of a form that holds what is searched for, on the search page.
pub const SEARCH_FIELD: &str = "q";

/// What the search page shows for a search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    /// What was typed.
    pub typed: Typed,
    /// Which page it is.
    pub page: PageNumber,
    /// What was found.
    pub found: SearchPage,
}

/// What came of a request for the search page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Searching {
    /// There is such a page, also when nothing was found on the first.
    Page(Searched),
    /// The search has fewer pages, or the site has no search.
    NoPage,
    /// Too many others are searching.
    Busy,
}

impl<I, K, P, M, Q> SiteView<'_, I, K, P, M, Q>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// `path` as it is written for who reads it.
    pub(crate) fn written(&self, path: String) -> String {
        match self.reader {
            Reader::Visitor => path,
            Reader::Subscriber => self.site.base_address().origin() + &path,
        }
    }

    /// What visitors see.
    #[must_use]
    pub const fn visitors(&self) -> Visitors<'_, I> {
        Visitors::new(self.index, self.moment)
    }

    /// The menus of the site's assigned locations, and the widgets of its regions: what was kept, or else
    /// prepared now.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn prepared(&self) -> Result<Arc<Prepared>, IndexError>
    where
        P: InsertionMarkup,
    {
        let site = self.site;
        if site.menus().assigned().is_empty() && site.regions().all().is_empty() {
            return Ok(Arc::default());
        }
        self.rendered.get_or_prepare(self.moment, || {
            let visitors = self.visitors();
            let menus = menus::prepare(&visitors, site)?;
            let (regions, validity) = regions::prepare(&visitors, site, self.markup)?;
            let menus::KeptMenus {
                menus,
                validity: until,
            } = menus;
            Ok(KeptPrepared {
                prepared: Arc::new(Prepared { menus, regions }),
                validity: validity.and(until),
            })
        })
    }

    /// The content of the item `id` as [`Visitors::render`] gives it: what was kept, or what the index
    /// stores once its moment has come, or else rendered now. `None` for an item that visitors do not
    /// see, as for one that does not exist.
    ///
    /// # Errors
    ///
    /// [`AnswerError::Index`], and [`AnswerError::Excess`].
    pub fn rendered(&self, id: &ContentId) -> Result<Option<Arc<RenderedContent>>, AnswerError> {
        self.rendered_from(id, || self.visitors().described(id))
    }

    /// The content of `id` as [`Self::rendered`] gives it, for which `item` gives the item if visitors
    /// see it. Who has it already spares reading it again. Its body is of no use here: what has to be rendered is
    /// read with it then.
    pub(crate) fn rendered_from<T: Borrow<IndexedItem>>(
        &self,
        id: &ContentId,
        item: impl FnOnce() -> Result<Option<T>, IndexError>,
    ) -> Result<Option<Arc<RenderedContent>>, AnswerError> {
        let mut outcome = "reused";
        // `None` is an item that visitors do not see, which is not kept.
        let fresh = || {
            item()
                .map_err(|error| Some(error.into()))
                .and_then(|item| item.ok_or(None))
                .and_then(|item| {
                    let item = item.borrow();
                    let stored = self.stored(id, item.visible_from);
                    let (kept, how) = match stored.map_err(|error| Some(error.into())) {
                        Ok(Some(kept)) => (Ok(kept), "stored"),
                        Ok(None) => (self.made(id), "made"),
                        Err(error) => (Err(error), "stored"),
                    };
                    outcome = how;
                    kept
                })
        };
        match self.rendered.get_or_make(id, self.moment, fresh) {
            Ok((content, _)) => {
                let labels = [Label::new("outcome", outcome)];
                self.metrics.add(&CONTENT_RENDERS, 1, &labels);
                Ok(Some(content))
            }
            Err(None) => Ok(None),
            Err(Some(error)) => Err(error),
        }
    }

    /// What the index stores of the item `id`, seen from `visible_from` on, if it is right now.
    fn stored(
        &self,
        id: &ContentId,
        visible_from: VisibleFrom,
    ) -> Result<Option<Kept>, IndexError> {
        self.index.content(id).map(|stored| {
            stored
                .map(|stored| Kept {
                    content: Arc::new(stored.content),
                    validity: Validity::of(visible_from, self.moment).and(Validity {
                        from: stored.from,
                        until: None,
                    }),
                })
                .filter(|kept| kept.validity.holds(self.moment))
        })
    }

    /// The content of the visible item `id`, rendered now.
    fn made(&self, id: &ContentId) -> Result<Kept, Option<AnswerError>> {
        let item = self.visitors().item(id);
        let item = item
            .map_err(|error| Some(error.into()))
            .and_then(|item| item.ok_or(None))?;
        self.visitors()
            .render_noting(
                self.markup,
                SiteRules::of(self.site)
                    .with_components(self.components)
                    .with_library(self.library),
                &item,
            )
            .map_err(|error| Some(error.into()))
            .and_then(|rendering| {
                let validity = rendering.validity;
                rendering
                    .content
                    .map(|content| Kept {
                        content: Arc::new(content),
                        validity,
                    })
                    .map_err(|excess| Some(AnswerError::Excess(excess)))
            })
    }

    /// The kinds that a search of the whole site finds: all but those that the site leaves out.
    #[must_use]
    pub fn searched_kinds(&self) -> Vec<ContentKind> {
        searched_kinds(self.index.build(), self.site)
    }

    /// Page `page` of the search page for a request with `query`, whose first `q` is what is searched for.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn searched(&self, query: Option<&str>, page: PageNumber) -> Result<Searching, IndexError> {
        let typed = query.and_then(|query| Typed::of_form(query, SEARCH_FIELD));
        let typed = typed.unwrap_or_default();
        let build = self.index.build();
        let question = SearchQuestion {
            terms: &SearchTerms::read(&typed, build.language.as_ref()),
            kinds: &self.searched_kinds(),
            among: Among::All,
            by_date: false,
            page,
            size: build.permalinks.per_page.get(),
            hurried: false,
        };
        match search(&self.visitors(), &question, self.turn, self.metrics) {
            Ok(found) if page == PageNumber::FIRST || u64::from(page.get()) <= found.pages => {
                Ok(Searching::Page(Searched { typed, page, found }))
            }
            Ok(_) | Err(SearchError::Off) => Ok(Searching::NoPage),
            Err(SearchError::Busy) => Ok(Searching::Busy),
            Err(SearchError::Index(error)) => Err(error),
        }
    }

    /// How many items of `kind` visitors see in the listing or archive `target`, as
    /// [`Visitors::count`] says: counted once, and then reused until an item becomes visible.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn count(&self, target: &Target, kind: ContentKind) -> Result<u64, IndexError> {
        let visitors = self.visitors();
        self.rendered.get_or_count(target, kind, self.moment, || {
            visitors.count(target, kind).and_then(|number| {
                visitors.next_change().map(|until| {
                    let from = Some(self.moment);
                    (number, Validity { from, until })
                })
            })
        })
    }
}
