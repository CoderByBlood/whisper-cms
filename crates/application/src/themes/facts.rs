//! What a theme gets of a site: the site itself, items, listings, and archives, as values
//! (specs/025-theme-runtime/data-model.md *The data that a theme gets*).
//!
//! Whatever visitors do not see is left out exactly as what does not exist. A value that is not set is
//! not there.

use std::collections::BTreeMap;

use domain::address::{Address, ArchiveDate, PageNumber, Paged, Target};
use domain::configuration::FeedText;
use domain::content::{
    ContentId, ContentItem, ContentKind, FeaturedImage, FieldValue, LinkTarget, TermId, TermPath,
};
use domain::feed::{Feed, FeedFormat, FeedLimits, FeedOf, Identity, xml_length};
use domain::template::{CleanedHtml, Decimal, Value};
use domain::theme::PageKind;
use domain::theme::hierarchy::Step;

use crate::configuration::redirects::site_path;
use crate::feeds::Found;
use crate::index::{ContentIndex, IndexError, IndexedItem, IndexedTerm};
use crate::markup::ContentMarkup;
use crate::serving::{AnswerError, Reader, RenderedItems, SEARCH_FIELD, Searched, SiteView};
use crate::telemetry::Metrics;

/// The words of an excerpt that is made of an item's text.
const EXCERPT: usize = 55;

/// The most items above one that its page is told of.
const MOST_ABOVE: usize = 100;

/// A value that may not be there, with its name.
pub(crate) type Named<'a> = (&'a str, Option<Value>);

/// The fields of `named` that are there.
pub(crate) fn fields<'a>(named: impl IntoIterator<Item = Named<'a>>) -> Value {
    let there = named
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)));
    Value::fields(there)
}

/// The text `text`.
#[expect(
    clippy::unnecessary_wraps,
    reason = "it stands beside values that may not be there"
)]
pub(crate) fn text(text: &str) -> Option<Value> {
    Some(Value::text(text))
}

/// The whole number `number`.
fn number(number: impl TryInto<i64>) -> Option<Value> {
    number.try_into().ok().map(Value::Integer)
}

/// One page of a listing.
pub(super) struct Listed {
    /// The items that are on it.
    pub(super) items: Vec<ContentId>,
    /// How many there are on all pages.
    pub(super) total: u64,
    /// How many pages there are.
    pub(super) pages: u64,
}

impl Listed {
    /// Its values, with `items` for its items.
    pub(super) fn values(&self, page: PageNumber, items: Vec<Value>) -> [Named<'static>; 4] {
        [
            ("items", Some(Value::list(items))),
            ("page", number(page.get())),
            ("pages", number(self.pages)),
            ("total", number(self.total)),
        ]
    }
}

impl<I, K, P, M> SiteView<'_, I, K, P, M>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// The site.
    pub(super) fn about(&self) -> Value {
        let base = self.site.base_address();
        let description = self.site.description();
        let language = self.site.language();
        let search = self.index.build().addresses().search();
        fields([
            ("title", text(self.site.title().as_str())),
            (
                "description",
                description.and_then(|one| text(one.as_str())),
            ),
            ("address", text(base.as_str())),
            ("home", text(&self.written(base.path().to_owned()))),
            ("time_zone", text(self.site.time_zone().as_str())),
            ("language", language.and_then(|one| text(one.as_str()))),
            ("search", search.map(|address| self.address(&address))),
            ("feeds", self.feeds(&FeedOf::Posts)),
        ])
    }

    /// The addresses of the feeds of `of`, if the site has feeds.
    pub(crate) fn feeds(&self, of: &FeedOf) -> Option<Value> {
        let addresses = self.index.build().addresses();
        let [rss, atom] = FeedFormat::ALL.map(|format| {
            let feed = Feed {
                of: of.clone(),
                format,
            };
            addresses.feed(&feed).map(|address| self.address(&address))
        });
        rss.zip(atom)
            .map(|(rss, atom)| Value::fields([("rss", rss), ("atom", atom)]))
    }

    /// What is at an address that shows `found`, which is of `kind`. What only themes show is looked up
    /// if it is `for_theme`.
    pub(super) fn found(
        &self,
        kind: &PageKind,
        found: &Paged,
        for_theme: bool,
    ) -> Result<Found, AnswerError> {
        let Paged { target, page } = found;
        let (name, about) = match target {
            Target::Item(id) => return self.shown_item(kind, id, for_theme),
            Target::Term(term) => ("archive", vec![("term", self.term(term)?)]),
            Target::Listing(kind @ ContentKind::Custom(_)) => {
                ("listing", vec![("type", text(kind.name()))])
            }
            Target::Listing(kind) => {
                let mut about = vec![("type", text(kind.name()))];
                about.extend(self.where_posts_are(*page)?);
                ("home", about)
            }
            Target::Date { date, .. } => ("date-archive", vec![("date", Some(period(*date)))]),
            Target::Author { name, .. } => {
                let author = text(name.as_str());
                ("author-archive", vec![("author", author)])
            }
            Target::Feed(feed) => return self.feed(feed),
            Target::Search => return self.found_by(&Searched::default()),
        };
        let front = { about.iter() }.any(|(name, value)| *name == "front" && value.is_some());
        let kinds = self.visitors().kinds(target);
        let size = self.index.build().permalinks.per_page.get();
        let listed = self.listed(target, &kinds, *page, size)?;
        let items = self.items(&listed.items)?;
        let around = self.around(target, *page, listed.pages, "")?;
        let values = listed.values(*page, items);
        let feeds = FeedOf::of(target).and_then(|of| self.feeds(&of));
        let named = [("kind", text(name)), ("feeds", feeds)]
            .into_iter()
            .chain(about);
        let step = Step::of(Some(target)).map(|step| step.at_front(front));
        let found = Found::from(fields(named.chain(values).chain(around)));
        Ok(found.at(step))
    }

    /// What tells the listing of the posts at the home address, or that on the posts page, whose text is
    /// above the first `page` of the posts.
    fn where_posts_are(&self, page: PageNumber) -> Result<[Named<'static>; 2], AnswerError> {
        let posts = self.visitors().posts_page()?;
        let at_front = posts.is_none() && page == PageNumber::FIRST;
        let posts = posts.map(|posts| {
            let mut room = usize::MAX;
            let room = (page == PageNumber::FIRST).then_some(&mut room);
            let item = self.item(&posts, room)?;
            let part = |name| (name, item.part(name).cloned());
            Ok::<_, AnswerError>(fields(["title", "address", "body"].map(part)))
        });
        Ok([
            ("front", at_front.then_some(Value::Bool(true))),
            ("posts_page", posts.transpose()?),
        ])
    }

    /// What the search page shows for `searched`.
    pub(super) fn found_by(&self, searched: &Searched) -> Result<Found, AnswerError> {
        let Searched { typed, page, found } = searched;
        let listed = Listed {
            items: found.items.iter().map(|(id, _)| id.clone()).collect(),
            total: found.total,
            pages: found.pages,
        };
        let items = self.items(&listed.items)?;
        let words = Some(typed.text()).filter(|typed| !typed.is_empty());
        let named = [("kind", text("search")), ("search", words.and_then(text))];
        let query = format!("?{}", typed.as_form(SEARCH_FIELD));
        let values = listed.values(*page, items);
        self.around(&Target::Search, *page, found.pages, &query)
            .map(|around| {
                let found = Found::from(fields(named.into_iter().chain(values).chain(around)));
                found.at(Step::of(Some(&Target::Search)))
            })
            .map_err(AnswerError::from)
    }

    /// The addresses of the pages before and after page `page` of the `pages` of `target`, and where there
    /// is one, of the first and the last, each with `query` after it.
    fn around(
        &self,
        target: &Target,
        page: PageNumber,
        pages: u64,
        query: &str,
    ) -> Result<[Named<'static>; 4], IndexError> {
        let next = u64::from(page.get()) < pages;
        let previous = page.get().checked_sub(1).filter(|page| *page > 0);
        let last = u32::try_from(pages).ok().filter(|_| next);
        let numbers = [
            ("first", previous.map(|_| 1)),
            ("previous", previous),
            ("next", next.then(|| page.get() + 1)),
            ("last", last),
        ];
        let addresses = self.index.build().addresses();
        self.visitors().address_now(target).map(|address| {
            numbers.map(|(name, page)| {
                let page = page.and_then(|page| PageNumber::parse(&page.to_string()));
                let link = address.clone().zip(page).map(|(address, page)| {
                    let address = addresses.paged(address, page);
                    let path = site_path(&address, self.site.base_address());
                    Value::text(&(self.written(path) + query))
                });
                (name, link)
            })
        })
    }

    /// The item `id`, which a page of `kind` shows, with [`Self::more`] if it is `for_theme`.
    fn shown_item(
        &self,
        kind: &PageKind,
        id: &ContentId,
        for_theme: bool,
    ) -> Result<Found, AnswerError> {
        let item = self.visitors().item(id)?;
        let slug = item.as_ref().map(|item| &item.item.details().slug);
        let address = item.as_ref().and_then(|item| item.address.as_ref());
        let front = address.is_some_and(|address| address.segments().is_empty());
        let chosen = { item.as_ref() }.and_then(|item| item.item.details().template.clone());
        let step = slug.map(|slug| {
            let step = Step::item(id.kind(), slug.clone()).at_front(front);
            step.with_offered(chosen)
        });
        let item = item
            .map(|item| {
                let more = for_theme.then(|| self.more(&item)).transpose()?;
                let more = more.into_iter().flatten();
                self.item_with(&item, Some(&mut usize::MAX.clone()), more)
            })
            .transpose()?;
        let kind = if matches!(kind, PageKind::Item(_)) {
            "item".to_owned()
        } else {
            kind.to_string()
        };
        let front = front.then_some(Value::Bool(true));
        let named = [("kind", text(&kind)), ("front", front), ("item", item)];
        Ok(Found::from(fields(named)).at(step))
    }

    /// Page `page`, of `size` items of each of `kinds`, of the listing or archive `target`.
    pub(super) fn listed(
        &self,
        target: &Target,
        kinds: &[ContentKind],
        page: PageNumber,
        size: u8,
    ) -> Result<Listed, IndexError> {
        let first = Listed {
            items: Vec::new(),
            total: 0,
            pages: 0,
        };
        kinds.iter().try_fold(first, |mut listed, kind| {
            let offset = page.offset(size);
            let items = self
                .visitors()
                .held(target, *kind, offset, u64::from(size))?;
            let count = self.count(target, *kind)?;
            listed.items.extend(items);
            listed.total += count;
            listed.pages = listed.pages.max(count.div_ceil(u64::from(size.max(1))));
            Ok(listed)
        })
    }

    /// The items `ids`, without their bodies.
    fn items(&self, ids: &[ContentId]) -> Result<Vec<Value>, AnswerError> {
        ids.iter()
            .filter_map(|id| self.visitors().item(id).transpose())
            .map(|item| {
                item.map_err(AnswerError::from)
                    .and_then(|item| self.item(&item, None))
            })
            .collect()
    }

    /// `address` as a link to it has it.
    pub(crate) fn address(&self, address: &Address) -> Value {
        Value::text(&self.written(site_path(address, self.site.base_address())))
    }

    /// The visible `item`, with its body if there is `room` for that many bytes, which are then taken
    /// off. Without any room, its text is not looked at.
    pub(crate) fn item(
        &self,
        item: &IndexedItem,
        room: Option<&mut usize>,
    ) -> Result<Value, AnswerError> {
        self.item_with(item, room, [])
    }

    /// What the visible `item` has only on its own page: the address of the listing of its author, if
    /// visitors see one, and the items that it is below, the highest first.
    fn more(&self, item: &IndexedItem) -> Result<[Named<'static>; 2], IndexError> {
        let kind = item.item.kind();
        let name = item.item.details().author.clone();
        let author = self.visitors().address_of(&Target::Author { kind, name })?;
        let above = |item: &IndexedItem| match &item.item {
            ContentItem::Page(page) => page.parent().map(|path| ContentId::new(kind, path.clone())),
            ContentItem::Post(_) => None,
        };
        let mut parents = Vec::new();
        let mut next = above(item);
        // No item is below itself, so that there is an end; a limit makes sure of it.
        while let Some(id) = next.filter(|_| parents.len() < MOST_ABOVE) {
            let parent = self.visitors().item(&id)?;
            next = parent.as_ref().and_then(above);
            parents.extend(parent.map(|parent| self.link(&parent)));
        }
        parents.reverse();
        Ok([
            (
                "author_address",
                author.map(|address| self.address(&address)),
            ),
            (
                "parents",
                (!parents.is_empty()).then(|| Value::list(parents)),
            ),
        ])
    }

    /// [`Self::item`], with `more` of what is known of it.
    fn item_with(
        &self,
        item: &IndexedItem,
        room: Option<&mut usize>,
        more: impl IntoIterator<Item = Named<'static>>,
    ) -> Result<Value, AnswerError> {
        let subscriber = self.reader == Reader::Subscriber;
        let texts = !subscriber || self.site.feeds().text == FeedText::Full;
        let room = room.filter(|_| texts);
        let details = item.item.details();
        let given = details.excerpt.as_ref();
        let id = item.item.id();
        let content = if room.is_some() || given.is_none() {
            self.rendered_from(&id, || Ok(Some(item)))?
        } else {
            None
        };
        let content = content.as_deref();
        let excerpt = given.map_or_else(
            || content.map(|content| content.first_words(EXCERPT)),
            |given| Some(given.as_str().to_owned()),
        );
        let base = self.site.base_address();
        let own = item.address.as_ref().map(|one| site_path(one, base));
        let own = own.map(|path| self.written(path));
        let html = content.zip(room).and_then(|(content, room)| {
            let (html, size) = if subscriber {
                let own = own.as_deref().unwrap_or_default();
                let html = CleanedHtml::whole(content, &base.origin(), own);
                let size = xml_length(html.as_str());
                (html, size)
            } else {
                (CleanedHtml::from(content), content.html.len())
            };
            *room = room.checked_sub(size)?;
            Some(Value::Html(html))
        });
        let summary = excerpt.as_deref().filter(|_| subscriber).map(summary);
        let identity = subscriber.then(|| Identity::of_item(base, &id));
        let its_type = item.item.kind();
        let kind = match &its_type {
            ContentKind::Custom(_) => "item",
            other => other.name(),
        };
        let date = |date: Option<&domain::content::ContentDate>| {
            date.and_then(|date| text(&date.instant().to_string()))
        };
        let (sticky, parent) = match &item.item {
            ContentItem::Post(post) => (Some(Value::Bool(post.sticky())), None),
            ContentItem::Page(page) => {
                let parent = page
                    .parent()
                    .map(|path| self.linked(&ContentId::new(page.kind(), path.clone())));
                (None, parent.transpose()?.flatten())
            }
        };
        let image = details.featured_image.as_ref();
        let known: [Named<'_>; 17] = [
            ("kind", text(kind)),
            ("type", text(its_type.name())),
            ("title", text(details.title.as_str())),
            ("address", own.as_deref().and_then(text)),
            ("slug", text(details.slug.as_str())),
            ("date", date(details.dates.date())),
            ("updated", date(details.dates.updated())),
            ("author", text(details.author.as_str())),
            ("excerpt", excerpt.and_then(|excerpt| text(&excerpt))),
            ("sticky", sticky),
            ("image", image.map(|image| self.image(image))),
            ("parent", parent),
            ("terms", Some(self.terms(&item.terms)?)),
            ("fields", Some(self.custom_fields(item)?)),
            ("identity", identity.and_then(|one| text(one.as_str()))),
            ("summary", summary),
            ("body", html),
        ];
        Ok(fields(known.into_iter().chain(more)))
    }

    /// The title and address of the item `id`, if visitors see it.
    fn linked(&self, id: &ContentId) -> Result<Option<Value>, IndexError> {
        let item = self.visitors().item(id);
        item.map(|item| item.map(|item| self.link(&item)))
    }

    /// The title and address of the visible `item`.
    fn link(&self, item: &IndexedItem) -> Value {
        let address = item.address.as_ref();
        fields([
            ("title", text(item.item.details().title.as_str())),
            ("address", address.map(|address| self.address(address))),
        ])
    }

    /// Where `image` is.
    fn image(&self, image: &FeaturedImage) -> Value {
        match image {
            FeaturedImage::Media(path) => {
                let base = self.site.base_address();
                Value::text(&self.written(LinkTarget::image_address(path, base)))
            }
            FeaturedImage::Address(address) => Value::text(address),
        }
    }

    /// The terms `ids`, by their taxonomies.
    fn terms(&self, ids: &[TermId]) -> Result<Value, IndexError> {
        let mut taxonomies: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for id in ids {
            let term = self.index.term(id)?;
            let terms = taxonomies.entry(id.taxonomy().as_str()).or_default();
            terms.extend(term.map(|term| self.named(&term)));
        }
        let taxonomies = taxonomies.into_iter();
        Ok(Value::fields(
            taxonomies.map(|(taxonomy, terms)| (taxonomy, Value::list(terms))),
        ))
    }

    /// The name and address of `term`.
    fn named(&self, term: &IndexedTerm) -> Value {
        let path = term.term.id().path();
        Value::fields([
            ("name", Value::text(term.term.name().as_str())),
            ("slug", Value::text(path.last())),
            ("path", Value::text(path.as_str())),
            ("address", self.address(&term.address)),
        ])
    }

    /// The term `id`, with those above it, the highest first.
    pub(crate) fn term(&self, id: &TermId) -> Result<Option<Value>, IndexError> {
        let above: Vec<&str> = id.path().with_ancestors().skip(1).collect();
        let above = above.into_iter().rev().map(TermPath::of_ancestor);
        let parents = above
            .map(|path| self.index.term(&TermId::new(id.taxonomy().clone(), path)))
            .filter_map(Result::transpose)
            .map(|term| term.map(|term| self.named(&term)))
            .collect::<Result<Vec<_>, _>>()?;
        let term = self.index.term(id)?;
        Ok(term.map(|term| {
            let description = term.term.description();
            fields([
                ("taxonomy", text(id.taxonomy().as_str())),
                ("name", text(term.term.name().as_str())),
                ("slug", text(id.path().last())),
                ("path", text(id.path().as_str())),
                (
                    "description",
                    description.and_then(|description| text(description.as_str())),
                ),
                ("address", Some(self.address(&term.address))),
                ("parents", Some(Value::list(parents))),
            ])
        }))
    }

    /// The declared fields of `item`, those it does not give with their defaults.
    fn custom_fields(&self, item: &IndexedItem) -> Result<Value, IndexError> {
        let given = self.visitors().completed(item);
        let named = given
            .iter()
            .map(|(name, value)| self.field(value).map(|value| (name.as_str(), value)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(fields(named))
    }

    /// The value `value` of a field. A reference to an item that visitors do not see has none.
    fn field(&self, value: &FieldValue) -> Result<Option<Value>, IndexError> {
        Ok(match value {
            FieldValue::Text(one) | FieldValue::LongText(one) => text(one.as_str()),
            FieldValue::Integer(number) => Some(Value::Integer(*number)),
            FieldValue::Decimal(number) => Decimal::new(number.get()).ok().map(Value::Decimal),
            FieldValue::Boolean(truth) => Some(Value::Bool(*truth)),
            FieldValue::Date(date) => text(&date.instant().to_string()),
            FieldValue::Choice(one) | FieldValue::Address(one) => text(one),
            FieldValue::Media(image) => Some(self.image(image)),
            FieldValue::Reference(id) => self.linked(id)?,
            FieldValue::List(values) => {
                let values = values
                    .iter()
                    .filter_map(|value| self.field(value).transpose())
                    .collect::<Result<Vec<_>, _>>()?;
                Some(Value::list(values))
            }
        })
    }
}

/// `excerpt` as HTML for a feed, no longer than one that an author may write.
fn summary(excerpt: &str) -> Value {
    let mut rest = excerpt.chars();
    let mut text: String = rest.by_ref().take(FeedLimits::SUMMARY - 1).collect();
    // The last one that fits, unless there are more after it.
    match (rest.next(), rest.next()) {
        (Some(_), Some(_)) => text.push('…'),
        (last, _) => text.extend(last),
    }
    Value::Html(CleanedHtml::paragraph(&text))
}

/// The year, month, and day of `date`, as far as it has them.
fn period(date: ArchiveDate) -> Value {
    fields([
        ("year", number(date.year())),
        ("month", date.month().and_then(number)),
        ("day", date.day().and_then(number)),
    ])
}
