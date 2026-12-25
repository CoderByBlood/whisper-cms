//! The elements that a plugin can add to feeds (specs/031-feeds/contracts/host-interface.md, *Elements*).

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde_json::{Map, Value, json};

use crate::proposal::{Entry, sealed};

/// What says where an [`Element`] belongs: among what a feed says about itself, in its entries, or both.
pub trait Belongs: sealed::Sealed {}

/// What belongs among what a feed says about itself.
pub trait OfFeed: Belongs {}

/// What belongs in the entries of a feed.
pub trait OfEntry: Belongs {}

/// Belongs among what a feed says about itself only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InFeed {}

/// Belongs in entries only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InEntry {}

/// Belongs among what a feed says about itself, and in entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Anywhere {}

impl sealed::Sealed for InFeed {}
impl Belongs for InFeed {}
impl OfFeed for InFeed {}
impl sealed::Sealed for InEntry {}
impl Belongs for InEntry {}
impl OfEntry for InEntry {}
impl sealed::Sealed for Anywhere {}
impl Belongs for Anywhere {}
impl OfFeed for Anywhere {}
impl OfEntry for Anywhere {}

/// An element of a feed, with a function for each that the host takes. `P` says where it belongs, which the
/// functions decide. WhisperCMS writes it as the format of the feed has it, and leaves out one that the format
/// does not have.
///
/// ```
/// use whispercms::{Element, Host, Insert, Recorder};
///
/// let sound = Element::enclosure("/media/boats.mp3", 1_234, "audio/mpeg");
/// assert_eq!(Recorder::new().propose(Insert::entry(sound)), Ok(()));
/// let ada = Element::podcast_person("Ada").attribute("role", "guest");
/// assert_eq!(Recorder::new().propose(Insert::feed(ada)), Ok(()));
/// ```
///
/// Without what it needs, or at a place where it does not belong, it does not compile:
///
/// ```compile_fail
/// let _ = whispercms::Element::enclosure("/media/boats.mp3");
/// ```
///
/// ```compile_fail
/// use whispercms::{Element, Insert};
///
/// let _ = Insert::feed(Element::enclosure("/media/boats.mp3", 1_234, "audio/mpeg"));
/// ```
///
/// ```compile_fail
/// use whispercms::{Element, Insert};
///
/// let _ = Insert::entry(Element::ttl(60));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Element<P> {
    name: &'static str,
    text: Option<String>,
    attributes: BTreeMap<&'static str, String>,
    child: Option<Box<Self>>,
    place: PhantomData<P>,
}

impl<P> Element<P> {
    const fn named(name: &'static str) -> Self {
        Self {
            name,
            text: None,
            attributes: BTreeMap::new(),
            child: None,
            place: PhantomData,
        }
    }

    fn text(mut self, text: &impl ToString) -> Self {
        self.text = Some(text.to_string());
        self
    }

    /// The same element, with the attribute `name`, one of those that the documentation lists for it.
    #[must_use]
    pub fn attribute(self, name: &'static str, value: &str) -> Self {
        self.with(name, &value)
    }

    fn with(mut self, name: &'static str, value: &impl ToString) -> Self {
        self.attributes.insert(name, value.to_string());
        self
    }

    /// Its fields in a proposal.
    fn fields(self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("element".to_owned(), Value::from(self.name));
        if let Some(text) = self.text {
            fields.insert("text".to_owned(), Value::String(text));
        }
        if !self.attributes.is_empty() {
            fields.insert("attributes".to_owned(), json!(self.attributes));
        }
        if let Some(child) = self.child {
            let children = vec![Value::Object(child.fields())];
            fields.insert("children".to_owned(), Value::Array(children));
        }
        fields
    }
}

impl<P> sealed::Sealed for Element<P> {}

impl<P> Entry for Element<P> {
    fn describe(self, fields: &mut Map<String, Value>) {
        fields.extend(self.fields());
    }
}

/// The functions for the elements that belong at a place.
macro_rules! elements {
    ($place:ty: $(
        $(#[doc = $about:literal])+
        $function:ident($($text:ident: $of:ty)?; $($attribute:ident: $sort:ty = $key:literal),*) = $name:literal;
    )+) => {
        impl Element<$place> {
            $(
                $(#[doc = $about])+
                #[must_use]
                pub fn $function($($text: $of,)? $($attribute: $sort),*) -> Self {
                    Self::named($name)$(.text(&$text))?$(.with($key, &$attribute))*
                }
            )+
        }
    };
}

elements! { InFeed:
    /// Whose the content is; `rights` in Atom.
    copyright(text: &str;) = "copyright";
    /// The picture of the feed; `logo` in Atom.
    image(; url: &str = "url") = "image";
    /// How many minutes readers may keep it. RSS only.
    ttl(minutes: u64;) = "ttl";
    /// How often it changes: `hourly`, `daily`, `weekly`, `monthly`, or `yearly`.
    update_period(period: &str;) = "sy:updatePeriod";
    /// How many times it changes in each period.
    update_frequency(times: u64;) = "sy:updateFrequency";
    /// A category of Apple's list. Podcasts are in RSS only.
    itunes_category(; text: &str = "text") = "itunes:category";
    /// `episodic` or `serial`.
    itunes_type(kind: &str;) = "itunes:type";
    /// Where the podcast is from now on.
    itunes_new_feed_url(url: &str;) = "itunes:new-feed-url";
    /// The UUID of the podcast.
    podcast_guid(uuid: &str;) = "podcast:guid";
    /// What the podcast is, such as `podcast` or `music`.
    podcast_medium(medium: &str;) = "podcast:medium";
}

impl Element<InFeed> {
    /// Where the feed's hub is, which tells readers about changes.
    #[must_use]
    pub fn hub(href: &str) -> Self {
        Self::named("link").with("rel", &"hub").with("href", &href)
    }

    /// A category of Apple's list and one inside it, such as `Leisure` and `Hobbies`.
    #[must_use]
    pub fn itunes_subcategory(text: &str, inner: &str) -> Self {
        Self {
            child: Some(Box::new(Self::itunes_category(inner))),
            ..Self::itunes_category(text)
        }
    }

    /// That no more episodes come.
    #[must_use]
    pub fn itunes_complete() -> Self {
        Self::named("itunes:complete").text(&"Yes")
    }

    /// Whether other platforms may not import the podcast.
    #[must_use]
    pub fn podcast_locked(locked: bool) -> Self {
        Self::named("podcast:locked").text(&if locked { "yes" } else { "no" })
    }
}

elements! { InEntry:
    /// The file of the entry, such as the sound of an episode, with its length in bytes.
    enclosure(; url: &str = "url", length: u64 = "length", media_type: &str = "type") = "enclosure";
    /// A file of the entry.
    media_content(; url: &str = "url") = "media:content";
    /// A small picture of the entry.
    media_thumbnail(; url: &str = "url") = "media:thumbnail";
    /// What the files show.
    media_description(text: &str;) = "media:description";
    /// Who made the files.
    media_credit(text: &str;) = "media:credit";
    /// How long the episode is: seconds, or `[h:]mm:ss`.
    itunes_duration(duration: &str;) = "itunes:duration";
    /// The number of the episode.
    itunes_episode(number: u64;) = "itunes:episode";
    /// The number of the season.
    itunes_season(number: u64;) = "itunes:season";
    /// `full`, `trailer`, or `bonus`.
    itunes_episode_type(kind: &str;) = "itunes:episodeType";
    /// Where what is said is written.
    podcast_transcript(; url: &str = "url", media_type: &str = "type") = "podcast:transcript";
    /// Where the chapters are.
    podcast_chapters(; url: &str = "url", media_type: &str = "type") = "podcast:chapters";
    /// The number of the season, which can have the attribute `name`.
    podcast_season(number: u64;) = "podcast:season";
    /// The number of the episode, such as `3` or `3.5`, which can have the attribute `display`.
    podcast_episode(number: &str;) = "podcast:episode";
}

elements! { Anywhere:
    /// A link with the relation `alternate`, `related`, `license`, `payment`, or `via`.
    link(; rel: &str = "rel", href: &str = "href") = "link";
    /// What it is about.
    category(words: &str;) = "category";
    /// Who made it.
    creator(text: &str;) = "dc:creator";
    /// What it is about, as Dublin Core has it.
    subject(text: &str;) = "dc:subject";
    /// Whose it is.
    rights(text: &str;) = "dc:rights";
    /// Who made it. Podcasts are in RSS only.
    itunes_author(text: &str;) = "itunes:author";
    /// The title for podcasts.
    itunes_title(text: &str;) = "itunes:title";
    /// The subtitle for podcasts.
    itunes_subtitle(text: &str;) = "itunes:subtitle";
    /// The summary for podcasts.
    itunes_summary(text: &str;) = "itunes:summary";
    /// The picture for podcasts.
    itunes_image(; href: &str = "href") = "itunes:image";
    /// Whether it is not for children.
    itunes_explicit(explicit: bool;) = "itunes:explicit";
    /// Where to support it.
    podcast_funding(text: &str; url: &str = "url") = "podcast:funding";
    /// Who takes part.
    podcast_person(name: &str;) = "podcast:person";
    /// Where it is about, or made.
    podcast_location(name: &str;) = "podcast:location";
    /// Its licence.
    podcast_license(name: &str;) = "podcast:license";
    /// Text for machines.
    podcast_txt(text: &str;) = "podcast:txt";
}

impl Element<Anywhere> {
    /// That it is not listed in Apple's directory.
    #[must_use]
    pub fn itunes_block() -> Self {
        Self::named("itunes:block").text(&"Yes")
    }
}
