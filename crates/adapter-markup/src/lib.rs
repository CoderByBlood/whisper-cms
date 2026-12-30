//! The markup adapter: turns the Markdown of an item's body into safe HTML behind the
//! `ContentMarkup` port (specs/016-content-rendering research R4), and says what of a plugin's HTML
//! may be put into a page, and where, behind the `InsertionMarkup` port. It also checks finished feeds, behind the
//! `FeedMarkup` port, and reads the width and height of pictures, behind the `PictureReader` port.
//!
//! 1. `markdown` converts Markdown to HTML. Only this step knows Markdown.
//! 2. `limits` refuses HTML that takes out of proportion long to read, and `finish` resolves its
//!    addresses and gives its headings anchors.
//! 3. `sanitize` removes what is not permitted, until reading the result again changes nothing.
//!    Nothing changes the HTML after it.
//!
//! `components` puts the forms of components, and patterns, in their places, between the first step and the second.

mod components;
mod feed;
mod finish;
mod insertion;
mod limits;
mod markdown;
mod pictures;
mod sanitize;
mod tags;

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::markup::{ContentMarkup, Excess, MarkupReport, MarkupRules, Rendered, Source};
use application::proposals::{InsertionMarkup, PagePlaces};
use components::Paired;
use domain::component::Components;
use domain::configuration::TimeZoneName;
use domain::feed::FeedFormat;
use domain::html::{PermittedHtml, RenderedContent};

use tags::Token;

pub use feed::Feeds;
pub use insertion::Insertions;

/// Markdown as `CommonMark` defines it, with GitHub's tables, task lists, strikethrough, and bare
/// addresses, and with footnotes.
///
/// ```
/// use adapter_markup::Markdown;
/// use application::markup::{ContentMarkup, LinkAnswer, MarkupRules};
/// use domain::html::PermittedHtml;
///
/// let content = Markdown.render(
///     "## Team\n\nWrite to [us](us.md).<script>alert(1)</script>",
///     MarkupRules::html(&PermittedHtml::built_in()),
///     |_: &str, _| LinkAnswer::Leads("/us/".into()),
/// )?;
/// assert_eq!(
///     content.content.html,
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

    fn check_rest(&self, rest: &str, rules: &FeedRules<'_>) -> Result<(), FeedFault> {
        Feeds.check_rest(rest, rules)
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

/// A body that is within the limits.
enum Read<'a> {
    /// One without components.
    Plain(Vec<Token>),
    /// One with some, and what the site has.
    Components(Paired, (&'a Components, &'a TimeZoneName)),
}

/// Reads `body` by `rules`.
fn read<'a>(body: &str, rules: MarkupRules<'a>) -> Result<Read<'a>, Excess> {
    let document = markdown::convert(body, rules.components.is_some())?;
    if let Some(site) = rules.components.filter(|_| !document.tags.is_empty()) {
        components::excess(&document, rules.html)?;
        return Ok(Read::Components(components::paired(document, site.0), site));
    }
    limits::check(&document.html, &document.tokens, rules.html)?;
    Ok(Read::Plain(document.tokens))
}

impl ContentMarkup for Markdown {
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport {
        markdown::inspect(body, rules)
    }

    fn render(
        &self,
        body: &str,
        rules: MarkupRules<'_>,
        mut source: impl Source,
    ) -> Result<Rendered, Excess> {
        let permitted = rules.html;
        let tokens = match read(body, rules)? {
            Read::Components(document, site) => {
                return Ok(components::render(
                    body,
                    &document,
                    rules,
                    site,
                    &mut source,
                ));
            }
            Read::Plain(tokens) => tokens,
        };
        let mut answers = finish::Answers {
            document: None,
            source: &mut source,
        };
        let resolved = finish::resolve(tokens, permitted, &mut answers);
        let (html, outline) = sanitize::sanitize(&resolved, permitted);
        Ok(Rendered {
            content: RenderedContent {
                html,
                outline,
                uses: Vec::new(),
            },
            problems: Vec::new(),
        })
    }
}
