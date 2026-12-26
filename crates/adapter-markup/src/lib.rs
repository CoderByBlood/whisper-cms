//! The markup adapter: turns the Markdown of an item's body into safe HTML behind the
//! `ContentMarkup` port (specs/016-content-rendering research R4), and says what of a plugin's HTML
//! may be put into a page, and where, behind the `InsertionMarkup` port. It also checks finished feeds, behind the
//! `FeedMarkup` port.
//!
//! 1. `markdown` converts Markdown to HTML. Only this step knows Markdown.
//! 2. `limits` refuses HTML that takes out of proportion long to read, and `finish` resolves its
//!    addresses and gives its headings anchors.
//! 3. `sanitize` removes what is not permitted, until reading the result again changes nothing.
//!    Nothing changes the HTML after it.

mod feed;
mod finish;
mod insertion;
mod limits;
mod markdown;
mod sanitize;
mod tags;

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupReport};
use application::proposals::{InsertionMarkup, PagePlaces};
use domain::feed::FeedFormat;
use domain::html::{AddressUse, PermittedHtml, RenderedContent};

pub use feed::Feeds;
pub use insertion::Insertions;

/// Markdown as `CommonMark` defines it, with GitHub's tables, task lists, strikethrough, and bare
/// addresses, and with footnotes.
///
/// ```
/// use adapter_markup::Markdown;
/// use application::markup::{ContentMarkup, LinkAnswer};
/// use domain::html::PermittedHtml;
///
/// let content = Markdown.render(
///     "## Team\n\nWrite to [us](us.md).<script>alert(1)</script>",
///     &PermittedHtml::built_in(),
///     |_, _| LinkAnswer::Leads("/us/".into()),
/// )?;
/// assert_eq!(
///     content.html,
///     "<h2 id=\"team\">Team</h2>\n<p>Write to <a href=\"/us/\">us</a>.</p>\n"
/// );
/// # Ok::<(), application::markup::Excess>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Markdown;

/// What makes pages also checks feeds, as [`Feeds`] does.
impl FeedMarkup for Markdown {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        Feeds.check(text, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        Feeds.feed_places(feed, format)
    }
}

/// What an owner writes into a widget, as [`Insertions`] does it.
impl InsertionMarkup for Markdown {
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String> {
        Insertions.snippet(html, permitted)
    }

    fn places(&self, page: &str) -> PagePlaces {
        Insertions.places(page)
    }
}

impl ContentMarkup for Markdown {
    fn inspect(&self, body: &str, permitted: &PermittedHtml) -> MarkupReport {
        markdown::inspect(body, permitted)
    }

    fn render(
        &self,
        body: &str,
        permitted: &PermittedHtml,
        mut answer: impl FnMut(&str, AddressUse) -> LinkAnswer,
    ) -> Result<RenderedContent, Excess> {
        let html = markdown::convert(body)?;
        let tokens = tags::read(&html);
        limits::check(&html, &tokens, permitted)?;
        let mut asked = |written: &str, used| answer(written, used);
        let resolved = finish::resolve(tokens, permitted, &mut asked);
        let (html, outline) = sanitize::sanitize(&resolved, permitted);
        Ok(RenderedContent { html, outline })
    }
}
