//! What themes and plugins ask the host for (specs/025-theme-runtime contracts/host-interface.md,
//! specs/038-sitemaps-discovery research R6). It is the one place that decides what they can find: what visitors
//! see at one moment.

use domain::address::{RequestPath, Resolution, Target};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentKind, ContentType, Decimal, FieldText, FieldType, FieldValue,
    TaxonomySlug, TermId, TermPath, WrittenDate,
};
use domain::extension::Phase;
use domain::feed::Identity;
use domain::search::{SearchTerms, Typed};
use domain::template::Value;
use domain::theme::{
    Contents, Lookup, LookupCondition, LookupItems, LookupLimits, LookupProblem, LookupTest,
    LookupValue, Selection, SitePath, to_json,
};

use crate::extensions::LookupRefusal;
use crate::index::{
    Among, Around, Condition, ContentIndex, Direction, FieldQuery, IndexError, QueryError, Test,
};
use crate::markup::ContentMarkup;
use crate::menus::PageMenus;
use crate::places::Places;
use crate::search::{SearchError, SearchQuestion, search};
use crate::serving::{AnswerError, Reader, RenderedItems, SiteView};
use crate::telemetry::catalogue::EXTENSION_LOOKUPS;
use crate::telemetry::{Label, Metrics};
use crate::themes::facts::{Listed, Room, fields};

/// What one call asked so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    /// How many lookups were answered.
    lookups: usize,
    /// The bytes that all of them gave, bodies and texts included.
    spent: usize,
    /// Whether it is a call about the sitemap, which may ask more.
    filter: bool,
    /// Why the site could not be read. What the call makes is then of no use.
    failed: Option<AnswerError>,
}

impl Asked {
    /// That of a call in `phase`, which has asked nothing so far.
    #[must_use]
    pub fn during(phase: Phase) -> Self {
        Self {
            filter: phase == Phase::Sitemap,
            ..Self::default()
        }
    }

    /// How many lookups were answered.
    #[must_use]
    pub const fn lookups(&self) -> usize {
        self.lookups
    }

    /// Why the site could not be read, if it could not.
    #[must_use]
    pub const fn failed(&self) -> Option<&AnswerError> {
        self.failed.as_ref()
    }

    /// Counts the answer to a lookup, of so many `bytes`.
    pub const fn answered(&mut self, bytes: usize) {
        self.lookups += 1;
        self.spent += bytes;
    }

    /// Takes note that the site could not be read.
    pub fn fail(&mut self, error: AnswerError) {
        self.failed = Some(error);
    }

    /// Whether the call has had as much as it may.
    #[must_use]
    pub const fn enough(&self) -> bool {
        let most = if self.filter {
            LookupLimits::LOOKUPS_OF_FILTERS
        } else {
            LookupLimits::LOOKUPS
        };
        self.lookups >= most || self.spent > LookupLimits::BODY_BYTES
    }
}

/// Who asks.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Asker<'a> {
    /// The handler of a theme, whose locations show these menus, if it has any.
    Theme(Option<&'a PageMenus>),
    /// A plugin.
    Plugin,
    /// A theme or a plugin that is asked about the sitemap.
    Filter,
}

impl Asker<'_> {
    /// How its lookups are counted.
    const fn label(self) -> &'static str {
        match self {
            Self::Theme(_) => "theme",
            Self::Plugin => "plugin",
            Self::Filter => "sitemap",
        }
    }
}

/// The items that a call may ask for as those that are shown.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ShownItems<'a> {
    /// That of the page, if it shows one.
    Page(Option<&'a ContentId>),
    /// Those that the entries lead to which a filter is asked about.
    Entries(&'a [Option<ContentId>]),
}

impl<'a> ShownItems<'a> {
    /// The item of the `entry` with this number, or without one that of the page.
    fn item(self, entry: Option<usize>) -> Option<&'a ContentId> {
        match (self, entry) {
            (Self::Page(shown), None) => shown,
            (Self::Entries(items), Some(entry)) => items.get(entry).and_then(Option::as_ref),
            _ => None,
        }
    }
}

/// What answers the lookups of one call, all at the same moment.
#[derive(Debug)]
pub(crate) struct Asking<'a, I, K, P, M, Q: Places> {
    view: &'a SiteView<'a, I, K, P, M, Q>,
    asker: Asker<'a>,
    shown: ShownItems<'a>,
}

/// The answer to `lookup` of a plugin, or of a filter if it is about entries, as JSON, where the items `shown` are, and of
/// a call that has `asked` so far, which counts it.
pub(crate) fn look_up_for_plugin<I, K, P, M, Q>(
    view: &SiteView<'_, I, K, P, M, Q>,
    shown: ShownItems<'_>,
    lookup: &[u8],
    asked: &mut Asked,
) -> Result<String, LookupRefusal>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    let by = match shown {
        ShownItems::Page(_) => Asker::Plugin,
        ShownItems::Entries(_) => Asker::Filter,
    };
    let asking = Asking::new(view, by, shown);
    // There is no HTML in what a plugin gets that would need its place.
    let written = |found: Option<&Found>| {
        found.map_or_else(|| "null".to_owned(), |found| to_json(&found.value, ""))
    };
    asking.find(lookup, asked, written).map(|(json, _)| json)
}

/// Why a lookup gives nothing.
enum Stop {
    /// It is refused.
    Refused(LookupRefusal),
    /// The site cannot be read.
    Failed(AnswerError),
}

impl From<AnswerError> for Stop {
    fn from(error: AnswerError) -> Self {
        Self::Failed(error)
    }
}

impl From<IndexError> for Stop {
    fn from(error: IndexError) -> Self {
        Self::Failed(error.into())
    }
}

/// The refusal of the conditions or the order of a lookup.
const FIELDS: Stop = Stop::Refused(LookupRefusal::Bad(LookupProblem::Field {
    field: "fields",
    expected: "conditions on fields of the type that are declared queryable, each with a value and a \
               test that the field can have",
}));

impl<'a, I, K, P, M, Q> Asking<'a, I, K, P, M, Q>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// For `asker`, where the items `shown` are.
    pub(crate) const fn new(
        view: &'a SiteView<'a, I, K, P, M, Q>,
        asker: Asker<'a>,
        shown: ShownItems<'a>,
    ) -> Self {
        Self { view, asker, shown }
    }

    /// What `lookup` finds, of a call that has `asked` so far, which counts it. `written` makes the answer of
    /// that. If the site cannot be read, nothing is found, and `asked` has why.
    pub(crate) fn find(
        &self,
        lookup: &[u8],
        asked: &mut Asked,
        written: impl FnOnce(Option<&Found>) -> String,
    ) -> Result<(String, Option<Found>), LookupRefusal> {
        let mut looking = Looking {
            asking: self,
            asked,
            identities: Vec::new(),
        };
        let (outcome, result) = match looking.look_up(lookup) {
            Ok(value) => {
                let identities = std::mem::take(&mut looking.identities);
                let found = value.map(|value| Found { value, identities });
                let outcome = if found.is_some() { "found" } else { "nothing" };
                let text = written(found.as_ref());
                asked.answered(text.len());
                (outcome, Ok((text, found)))
            }
            Err(Stop::Refused(refusal)) => ("refused", Err(refusal)),
            Err(Stop::Failed(error)) => {
                asked.fail(error);
                ("failed", Ok((written(None), None)))
            }
        };
        let labels = [
            Label::new("asker", self.asker.label()),
            Label::new("outcome", outcome),
        ];
        self.view.metrics.add(&EXTENSION_LOOKUPS, 1, &labels);
        result
    }
}

/// What a lookup found.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub(crate) value: Value,
    /// The identities of the items in it, for a feed.
    pub(crate) identities: Vec<Identity>,
}

/// One lookup.
struct Looking<'a, 'b, I, K, P, M, Q: Places> {
    asking: &'b Asking<'a, I, K, P, M, Q>,
    asked: &'b mut Asked,
    identities: Vec<Identity>,
}

impl<'a, I, K, P, M, Q> Looking<'a, '_, I, K, P, M, Q>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// What `lookup` finds.
    fn look_up(&mut self, lookup: &[u8]) -> Result<Option<Value>, Stop> {
        let lookup =
            Lookup::parse(lookup).map_err(|problem| Stop::Refused(LookupRefusal::Bad(problem)))?;
        let Asking { asker, shown, .. } = *self.asking;
        let theirs = matches!(asker, Asker::Theme(_));
        let refused = (!theirs).then(|| lookup.problem_of_plugins());
        if let Some(problem) = refused.flatten() {
            return Err(Stop::Refused(LookupRefusal::Bad(problem)));
        }
        self.enough()?;
        match lookup {
            Lookup::Shown { entry, content } => {
                // Only a filter has entries.
                let shown = shown.item(entry);
                let shown = shown.map_or_default(std::slice::from_ref);
                self.first(shown, content)
            }
            Lookup::Item { address, content } => {
                let id = self.id_at(&address)?;
                self.first(id.as_slice(), content)
            }
            Lookup::Items(items) => self.items(&items),
            Lookup::Around(address) => self.around(&address),
            Lookup::Listings => self.listings(),
            Lookup::Menu(name) => {
                let menus = match asker {
                    Asker::Theme(menus) => menus,
                    Asker::Plugin | Asker::Filter => None,
                };
                Ok(menus.and_then(|menus| menus.entries(&name)).cloned())
            }
        }
    }

    /// The site.
    const fn view(&self) -> &'a SiteView<'a, I, K, P, M, Q> {
        self.asking.view
    }

    /// Refuses more when the call has had enough.
    const fn enough(&self) -> Result<(), Stop> {
        if self.asked.enough() {
            Err(Stop::Refused(LookupRefusal::Enough))
        } else {
            Ok(())
        }
    }

    /// The item that visitors find at `address`, also when they are redirected to it.
    fn id_at(&self, address: &SitePath) -> Result<Option<ContentId>, Stop> {
        let Some(request) = self.request(address) else {
            return Ok(None);
        };
        let target = match self.view().visitors().resolve(&request)? {
            Resolution::Found { target, .. } => Some(target),
            Resolution::Redirect { target, .. } => target,
            Resolution::File(_) | Resolution::NotFound => None,
        };
        Ok(target.and_then(|paged| match paged.target {
            Target::Item(id) => Some(id),
            _ => None,
        }))
    }

    /// `address` as a request for it, if it can be one.
    fn request(&self, address: &SitePath) -> Option<RequestPath> {
        RequestPath::parse(address.as_str(), self.view().site.base_address()).ok()
    }

    /// The first of the items `ids`, if visitors see it, with what is wanted of its `content`.
    fn first(&mut self, ids: &[ContentId], content: Contents) -> Result<Option<Value>, Stop> {
        self.given(ids, content)
            .map(|items| items.into_iter().next())
    }

    /// The items before and after the one at `address`, if visitors find one of a dated kind there.
    fn around(&mut self, address: &SitePath) -> Result<Option<Value>, Stop> {
        let view = self.view();
        let dated =
            |id: &ContentId| view.index.build().types.is_hierarchical(id.kind()) == Some(false);
        let Some(id) = self.id_at(address)?.filter(dated) else {
            return Ok(None);
        };
        let Around { older, newer } = view.index.around(view.moment, &id)?;
        let mut one = |id: Option<ContentId>| self.first(id.as_slice(), Contents::default());
        let around = [("older", one(older)?), ("newer", one(newer)?)];
        Ok(Some(fields(around)))
    }

    /// The name and address of each listing that visitors see.
    fn listings(&self) -> Result<Option<Value>, Stop> {
        let visitors = self.view().visitors();
        let posts = visitors.posts_page()?;
        let posts = posts.map(|page| page.item.details().title.clone());
        let build = self.view().index.build();
        let mut listings = Vec::new();
        for declared in build.types.kinds().filter_map(|kind| build.types.get(kind)) {
            let kind = declared.kind();
            // The listing of the posts has the name of the page where it is.
            let own = posts.as_ref().filter(|_| kind == ContentKind::Post);
            let name = own.map_or_else(|| declared.name().as_str(), |title| title.as_str());
            let address = visitors.address_of(&Target::Listing(kind))?;
            listings.extend(address.map(|address| {
                Value::fields([
                    ("type", Value::text(kind.name())),
                    ("name", Value::text(name)),
                    ("address", self.view().address(&address)),
                ])
            }));
        }
        Ok(Some(Value::list(listings)))
    }

    /// The items `ids` that visitors see, with what is wanted of their `contents`.
    fn given(&mut self, ids: &[ContentId], contents: Contents) -> Result<Vec<Value>, Stop> {
        let view = self.view();
        let seen = ids
            .iter()
            .filter_map(|id| view.visitors().item(id).transpose());
        seen.map(|item| {
            let mut room = Room {
                contents,
                left: usize::MAX,
            };
            let item = item?;
            let wanted = contents != Contents::default();
            let value = view.item(&item, wanted.then_some(&mut room))?;
            if view.reader == Reader::Subscriber {
                let base = view.site.base_address();
                self.identities
                    .push(Identity::of_item(base, &item.item.id()));
            }
            self.asked.spent += usize::MAX - room.left;
            self.enough().map(|()| value)
        })
        .collect()
    }

    /// The listing that `asked` asks for; nothing for a type or a term that visitors do not know.
    fn items(&mut self, asked: &LookupItems) -> Result<Option<Value>, Stop> {
        let build = self.view().index.build();
        let size = asked.size(build.permalinks.per_page.get());
        if let Some(words) = &asked.words {
            return self.matching(asked, words, size);
        }
        let Some(declared) = asked.kind.and_then(|kind| build.types.get(kind)) else {
            return Ok(None);
        };
        let kind = declared.kind();
        let target = match &asked.selection {
            Selection::All => Target::Listing(kind),
            Selection::Author(name) => Target::Author {
                kind,
                name: name.clone(),
            },
            Selection::Date(date) => Target::Date { kind, date: *date },
            Selection::Below(address) => return self.below(asked, declared, address, size),
            Selection::Term { taxonomy, term } => match self.term(taxonomy, term)? {
                Some(term) => Target::Term(term),
                None => return Ok(None),
            },
            Selection::Fields { conditions, order } => {
                let query = query(declared, &build.zone, conditions, order.as_ref());
                let query = query.ok_or(FIELDS)?;
                let offset = asked.page.offset(size);
                let window = |offset, limit| {
                    let found = self.view().visitors().query(kind, &query, offset, limit);
                    found.map_err(|error| match error {
                        QueryError::Index(error) => error.into(),
                        _ => FIELDS,
                    })
                };
                let total = u64::try_from(window(0, u64::MAX)?.len()).unwrap_or(u64::MAX);
                let listed = Listed {
                    items: window(offset, u64::from(size))?,
                    total,
                    pages: total.div_ceil(u64::from(size.max(1))),
                };
                return self.listing(asked, &listed);
            }
        };
        let listed = self.view().listed(&target, &[kind], asked.page, size)?;
        self.listing(asked, &listed)
    }

    /// The listing of what is directly below the item at `address`, or at the top for the home address,
    /// with `size` items on a page; nothing if visitors find no item of the type there.
    fn below(
        &mut self,
        asked: &LookupItems,
        declared: &ContentType,
        address: &SitePath,
        size: u8,
    ) -> Result<Option<Value>, Stop> {
        if !declared.hierarchical() {
            return Err(Stop::Refused(LookupRefusal::Bad(LookupProblem::BELOW)));
        }
        let kind = declared.kind();
        let home = |request: RequestPath| request.address().segments().is_empty();
        let top = address.as_str() == "/" || self.request(address).is_some_and(home);
        let above = if top { None } else { self.id_at(address)? };
        let above = above.filter(|id| id.kind() == kind);
        if !top && above.is_none() {
            return Ok(None);
        }
        let visitors = self.view().visitors();
        let all = visitors.visible_children(kind, above.as_ref().map(ContentId::path))?;
        let total = u64::try_from(all.len()).unwrap_or(u64::MAX);
        let skip = usize::try_from(asked.page.offset(size)).unwrap_or(usize::MAX);
        let items = all.into_iter().skip(skip).take(usize::from(size));
        let listed = Listed {
            items: items.collect(),
            total,
            pages: total.div_ceil(u64::from(size.max(1))),
        };
        self.listing(asked, &listed)
    }

    /// The term `term` of `taxonomy`, if visitors see one: one that only hidden items hold is like one
    /// that there is not.
    fn term(&self, taxonomy: &TaxonomySlug, term: &str) -> Result<Option<TermId>, Stop> {
        let Ok(path) = TermPath::new(term) else {
            return Ok(None);
        };
        let term = TermId::new(taxonomy.clone(), path);
        let shown = self
            .view()
            .visitors()
            .address_of(&Target::Term(term.clone()))?;
        Ok(shown.map(|_| term))
    }

    /// The listing of what `asked` asks for that has `words`, with `size` items on a page; nothing for a
    /// type or a term that visitors do not know.
    fn matching(
        &mut self,
        asked: &LookupItems,
        words: &Typed,
        size: u8,
    ) -> Result<Option<Value>, Stop> {
        let view = self.view();
        let build = view.index.build();
        let declared = asked.kind.map(|kind| build.types.get(kind));
        let term;
        let mut query_of = FieldQuery::default();
        let among = match &asked.selection {
            // What is below another is never asked for by words.
            Selection::All | Selection::Below(_) => Some(Among::All),
            Selection::Author(name) => Some(Among::Author(name)),
            Selection::Date(date) => {
                let (from, until) = date.range(&build.zone);
                Some(Among::Between(from, until))
            }
            Selection::Term {
                taxonomy,
                term: name,
            } => {
                term = self.term(taxonomy, name)?;
                term.as_ref().map(Among::Term)
            }
            Selection::Fields { conditions, .. } => {
                if let Some(declared) = declared.flatten() {
                    query_of = query(declared, &build.zone, conditions, None)
                        .filter(|query| query.check(declared).is_ok())
                        .ok_or(FIELDS)?;
                }
                Some(Among::Fields(&query_of.conditions))
            }
        };
        let kinds = match declared {
            None => view.searched_kinds(),
            Some(declared) => declared.into_iter().map(ContentType::kind).collect(),
        };
        let question = SearchQuestion {
            terms: &SearchTerms::read(words, build.language.as_ref()),
            kinds: &kinds,
            among: among.unwrap_or_default(),
            by_date: asked.by_date,
            page: asked.page,
            size,
            hurried: true,
        };
        let found = search(&view.visitors(), &question, view.turn, view.metrics);
        let found = found.map_err(|error| match error {
            SearchError::Off => Stop::Refused(LookupRefusal::NoSearch),
            SearchError::Busy => Stop::Refused(LookupRefusal::Busy),
            SearchError::Index(error) => error.into(),
        })?;
        if among.is_none() || matches!(declared, Some(None)) {
            return Ok(None);
        }
        let listed = Listed {
            items: found.items.into_iter().map(|(id, _)| id).collect(),
            total: found.total,
            pages: found.pages,
        };
        self.listing(asked, &listed)
    }

    /// `listed` as a value.
    fn listing(&mut self, asked: &LookupItems, listed: &Listed) -> Result<Option<Value>, Stop> {
        let items = self.given(&listed.items, asked.contents)?;
        let values = listed.values(asked.page, items);
        let there = values
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, value)));
        let name = asked.kind.map(|kind| ("type", Value::text(kind.name())));
        Ok(Some(Value::fields(there.chain(name))))
    }
}

/// The query for `conditions` in `order`, if each value is one that its field can have.
fn query(
    declared: &ContentType,
    zone: &TimeZoneName,
    conditions: &[LookupCondition],
    order: Option<&(domain::content::FieldName, bool)>,
) -> Option<FieldQuery> {
    let conditions = conditions
        .iter()
        .map(|condition| {
            let field = declared.field(&condition.field)?;
            let value = value(field.field_type(), &condition.value, zone)?;
            let test = match condition.test {
                LookupTest::Equal => Test::Equals(value),
                LookupTest::Contains => Test::Contains(value),
                LookupTest::AtLeast => Test::Between {
                    from: Some(value),
                    to: None,
                },
                LookupTest::AtMost => Test::Between {
                    from: None,
                    to: Some(value),
                },
            };
            Some(Condition {
                field: condition.field.clone(),
                test,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let sort = order.map(|(field, ascending)| {
        let direction = if *ascending {
            Direction::Ascending
        } else {
            Direction::Descending
        };
        (field.clone(), direction)
    });
    Some(FieldQuery { conditions, sort })
}

/// `given` as a value of a field of type `wanted`.
fn value(wanted: FieldType, given: &LookupValue, zone: &TimeZoneName) -> Option<FieldValue> {
    match (wanted, given) {
        (FieldType::Text, LookupValue::Text(text)) => {
            FieldText::new(text).ok().map(FieldValue::Text)
        }
        (FieldType::Choice, LookupValue::Text(text)) => Some(FieldValue::Choice(text.clone())),
        (FieldType::Date, LookupValue::Text(text)) => WrittenDate::parse(text)
            .and_then(|written| ContentDate::new(written, zone))
            .ok()
            .map(FieldValue::Date),
        (FieldType::Integer, LookupValue::Integer(number)) => Some(FieldValue::Integer(*number)),
        (FieldType::Decimal, LookupValue::Integer(number)) => {
            number.to_string().parse().ok().and_then(decimal)
        }
        (FieldType::Decimal, LookupValue::Decimal(number)) => decimal(number.get()),
        (FieldType::Boolean, LookupValue::Bool(truth)) => Some(FieldValue::Boolean(*truth)),
        _ => None,
    }
}

/// `number` as a value of a field.
fn decimal(number: f64) -> Option<FieldValue> {
    Decimal::new(number).ok().map(FieldValue::Decimal)
}
