//! What a feed is made from, for the handler of a theme and for the built-in templates
//! (specs/031-feeds research R5 and R7).

use domain::address::Address;
use domain::content::{ContentDate, ContentKind};
use domain::feed::{Feed, FeedFormat, FeedLimits, FeedOf, Identity};
use domain::template::{CleanedHtml, Value};

use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::places::Places;
use crate::serving::{AnswerError, RenderedItems, SiteView};
use crate::telemetry::Metrics;
use domain::theme::PageKind;
use domain::theme::hierarchy::Step;

use crate::themes::facts::{Named, Room, fields, text};

/// What was found at an address, for a theme and for the built-in templates.
#[derive(Clone, Debug)]
pub(crate) struct Found {
    /// Its value.
    pub(crate) value: Value,
    /// What its feed is compared with, if it is one.
    pub(crate) feed: Option<Handed>,
    /// Its step in the template hierarchy, if it is a page of the site.
    pub(crate) step: Option<Step>,
}

impl Found {
    /// This, at `step` of the hierarchy.
    pub(crate) fn at(self, step: Option<Step>) -> Self {
        Self { step, ..self }
    }
}

/// What WhisperCMS handed over for a feed, besides the texts in its values.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Handed {
    /// The format.
    pub(crate) format: FeedFormat,
    /// The identity of the feed.
    pub(crate) identity: Identity,
    /// The kind of the page that it belongs to, if there is such a page.
    pub(crate) page: Option<PageKind>,
    /// The identities of its entries.
    pub(crate) entries: Vec<Identity>,
}

impl From<Value> for Found {
    fn from(value: Value) -> Self {
        Self {
            value,
            feed: None,
            step: None,
        }
    }
}

impl<I, K, P, M, Q> SiteView<'_, I, K, P, M, Q>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// What is at the address of `feed`: what it lists, and its entries, the newest first. Their texts
    /// are there until they fill the feed; one that is too large is left out, and those after it that
    /// fit are there.
    pub(crate) fn feed(&self, feed: &Feed) -> Result<Found, AnswerError> {
        let build = self.index.build();
        let addresses = build.addresses();
        let (page, own) = (feed.of.page(), addresses.feed(feed));
        let kind = PageKind::of(Some(&page));
        let page = addresses.target(&page);
        let limit = u64::from(self.site.feeds().entries.get());
        let entries = self
            .visitors()
            .entries(&feed.of, limit, &self.about.dates)?;
        let updated = entries.iter().flat_map(|entry| {
            let dates = &entry.item.details().dates;
            [dates.date(), dates.updated()].into_iter().flatten()
        });
        let updated = updated.map(ContentDate::instant).max();
        let mut room = Room::bodies(FeedLimits::TEXTS);
        let items = entries
            .iter()
            .map(|entry| self.item(entry, Some(&mut room)))
            .collect::<Result<Vec<_>, _>>()?;
        let base = self.site.base_address();
        let identity = Identity::of_feed(base, &feed.of);
        let entries = { entries.iter() }.map(|entry| Identity::of_item(base, &entry.item.id()));
        let entries = entries.collect();
        let named = [
            ("kind", text("feed")),
            ("format", text(feed.format.as_str())),
            ("address", page.map(|address| self.address(&address))),
            ("self", own.map(|address| self.address(&address))),
            ("feeds", self.feeds(&feed.of)),
            ("identity", text(identity.as_str())),
            ("updated", updated.and_then(|date| text(&date.to_string()))),
            ("items", Some(Value::list(items))),
        ];
        let value = fields(named.into_iter().chain(self.listed_by(&feed.of)?));
        let feed = Some(Handed {
            format: feed.format,
            identity,
            page: Some(kind),
            entries,
        });
        Ok(Found {
            feed,
            ..value.into()
        })
    }

    /// What is known of the feed in `format` that a theme has at its own `address`.
    pub(crate) fn own_feed(&self, format: FeedFormat, address: &Address) -> Found {
        let identity = Identity::of_address(self.site.base_address(), address);
        let value = fields([
            ("kind", text("feed")),
            ("format", text(format.as_str())),
            ("of", text("address")),
            ("self", Some(self.address(address))),
            ("identity", text(identity.as_str())),
        ]);
        let feed = Some(Handed {
            format,
            identity,
            page: None,
            entries: Vec::new(),
        });
        Found {
            feed,
            ..value.into()
        }
    }

    /// What the feed of `of` lists, with its title and its description, which readers take for HTML; without
    /// one, it is the title, as RSS needs one.
    fn listed_by(&self, of: &FeedOf) -> Result<Vec<Named<'static>>, AnswerError> {
        let (mut named, title, description) = match of {
            FeedOf::Posts => {
                let description = self.site.description();
                let description = description.map(|one| one.as_str().to_owned());
                let title = self.site.title().as_str().to_owned();
                (vec![("of", text("site"))], Some(title), description)
            }
            FeedOf::Type(slug) => {
                let declared = self.index.build().types.get(ContentKind::Custom(*slug));
                let title = declared.map(|one| one.name().as_str().to_owned());
                let named = vec![("of", text("type")), ("type", text(slug.as_str()))];
                (named, title, None)
            }
            FeedOf::Term(id) => {
                let term = self.term(id)?;
                let part = |name| match term.as_ref().and_then(|term| term.part(name)) {
                    Some(Value::Text(text)) => Some(text.to_string()),
                    _ => None,
                };
                let (title, description) = (part("name"), part("description"));
                (
                    vec![("of", text("term")), ("term", term)],
                    title,
                    description,
                )
            }
            FeedOf::Author(name) => {
                let named = vec![("of", text("author")), ("author", text(name.as_str()))];
                (named, Some(name.as_str().to_owned()), None)
            }
        };
        let description = description.as_ref().or(title.as_ref());
        let description = description.map(|one| Value::Html(CleanedHtml::plain(one)));
        named.push(("description", description));
        named.push(("title", title.as_deref().and_then(text)));
        Ok(named)
    }
}
