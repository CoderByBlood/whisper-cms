//! The markup adapter: turns the Markdown of an item's body into safe HTML behind the
//! `ContentMarkup` port (specs/016-content-rendering research R4), and says what of a plugin's HTML
//! may be put into a page, and where, behind the `InsertionMarkup` port.
//!
//! 1. `markdown` converts Markdown to HTML. Only this step knows Markdown.
//! 2. `limits` refuses HTML that takes out of proportion long to read, and `finish` resolves its
//!    addresses and gives its headings anchors.
//! 3. `sanitize` removes what is not permitted, until reading the result again changes nothing.
//!    Nothing changes the HTML after it.

mod finish;
mod insertion;
mod limits;
mod markdown;
mod sanitize;
mod tags;

use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupReport};
use domain::html::{AddressUse, PermittedHtml, RenderedContent};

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
