//! HTML that a plugin puts into a page: whether it is permitted, and where it goes
//! (specs/026-plugin-response-proposals research R3, R5).

use std::cell::{Cell, RefCell};

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::proposals::{InsertionMarkup, PagePlaces};
use domain::feed::FeedFormat;
use domain::html::PermittedHtml;
use html5ever::buffer_queue::BufferQueue;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    Tag, TagKind, Token as Read, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

use crate::feed::Feeds;
use crate::finish::permits_input;
use crate::tags::{Pair, Token, raw_kind, read, scan, tag_end};
use crate::{limits, sanitize};

/// Snippets are cleaned as the HTML of content is, but one with anything that is not permitted is
/// refused as a whole. Pages are read by the tokenizer of a browser.
///
/// ```
/// use adapter_markup::Insertions;
/// use application::proposals::InsertionMarkup;
/// use domain::html::PermittedHtml;
///
/// let permitted = PermittedHtml::built_in();
/// let snippet = Insertions.snippet("<p>Closed on <b>Monday", &permitted);
/// assert_eq!(snippet.as_deref(), Some("<p>Closed on <b>Monday</b></p>"));
/// assert_eq!(Insertions.snippet("<script>alert(1)</script>", &permitted), None);
///
/// let page = "<head><title></head></title></head>";
/// assert_eq!(Insertions.places(page).head_end, Some(28));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insertions;

/// The most attributes on one tag of a page that is read: the tokenizer compares each with all
/// others of its tag.
const MAX_ATTRIBUTES: usize = 1_000;

/// What is put into feeds, as [`Feeds`] does it.
impl FeedMarkup for Insertions {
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

impl InsertionMarkup for Insertions {
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String> {
        let scanned = scan(html);
        // The tokens leave this tag out, as all that follows it would be text.
        let plain = html.to_ascii_lowercase().contains("<plaintext");
        if plain
            || scanned.unfinished.is_some()
            || scanned.unclosed.is_some()
            || scanned.open_comment
            || scanned.most_attributes > limits::MAX_ATTRIBUTES
        {
            return None;
        }
        let tokens = read(html);
        let allowed = tokens.iter().all(|token| match token {
            Token::Open(name, attributes) => permits(permitted, name, attributes),
            _ => true,
        });
        (allowed && limits::check(html, &tokens, permitted).is_ok())
            .then(|| sanitize::whole(&tokens, permitted))
    }

    fn places(&self, page: &str) -> PagePlaces {
        if scan(page).most_attributes > MAX_ATTRIBUTES {
            return PagePlaces::default();
        }
        let tokenizer = Tokenizer::new(Finder::default(), TokenizerOpts::default());
        let queue = BufferQueue::default();
        let mut fed = 0;
        for start in candidates(page) {
            queue.push_back(StrTendril::from(page.get(fed..start).unwrap_or_default()));
            let _ = tokenizer.feed(&queue);
            let pending = &tokenizer.sink.pending;
            pending.set(pending.get().or(Some(start)));
            fed = start;
        }
        queue.push_back(StrTendril::from(page.get(fed..).unwrap_or_default()));
        let _ = tokenizer.feed(&queue);
        tokenizer.end();
        let found = tokenizer.sink.found.into_inner();
        let all = |wanted: Mark| {
            let starts = found.iter().filter(move |(mark, _)| *mark == wanted);
            starts.map(|(_, start)| *start)
        };
        let (head_start, head_end) = (all(Mark::Head).next(), all(Mark::HeadEnd).next());
        // A head may end without its tag: where the body begins.
        let end = head_end.or(all(Mark::Body).next()).unwrap_or(page.len());
        let in_head = head_start.map_or(0..0, |start| start..end);
        let links = all(Mark::Canonical).filter(|at| in_head.contains(at));
        let canonical = links.filter_map(|at| tag_end(page, at).map(|end| at..end));
        PagePlaces {
            canonical: canonical.collect(),
            head_start: head_start.and_then(|at| tag_end(page, at)),
            head_end,
            body_start: all(Mark::Body).next().and_then(|at| tag_end(page, at)),
            body_end: all(Mark::BodyEnd).next_back(),
        }
    }
}

/// Whether the element `name` with `attributes` is permitted, and every address and property of
/// style in them. A property in capitals is not: the sanitizer would leave it out.
fn permits(permitted: &PermittedHtml, name: &str, attributes: &[Pair]) -> bool {
    permitted.permits(name)
        && (name != "input" || permits_input(permitted, attributes))
        && attributes.iter().all(|(attribute, value)| {
            sanitize::stays(permitted, name, attribute, value)
                && (attribute != "style"
                    || sanitize::styles(value).all(PermittedHtml::permits_style))
        })
}

/// A tag at which a place is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Head,
    HeadEnd,
    Body,
    BodyEnd,
    /// A link whose only relation is `canonical`.
    Canonical,
}

/// Where the text of `page` looks like a tag of the head or the body, or like a link, in any case.
fn candidates(page: &str) -> impl Iterator<Item = usize> {
    page.match_indices('<').map(|(at, _)| at).filter(move |at| {
        let rest = page.as_bytes().get(at + 1..).unwrap_or_default();
        let name = rest.strip_prefix(b"/").unwrap_or(rest);
        let name = name.get(..4).unwrap_or_default();
        [b"head", b"body", b"link"]
            .iter()
            .any(|one| name.eq_ignore_ascii_case(*one))
    })
}

/// Whether the only relation of the link `tag` is `canonical`.
fn is_canonical(tag: &Tag) -> bool {
    let mut attributes = tag.attrs.iter();
    let relation = attributes.find(|one| &*one.name.local == "rel");
    relation.is_some_and(|one| one.value.trim_ascii().eq_ignore_ascii_case("canonical"))
}

/// Finds the tags of the head and the body, and links. The tokenizer does not say where a token begins, so the
/// page is fed to it in parts that begin at the [`candidates`]. The first of them since the token
/// before is where such a tag begins.
#[derive(Default)]
struct Finder {
    /// The first candidate since the last token.
    pending: Cell<Option<usize>>,
    /// How many drawings and formulas are open: in them, a title or a style is read as HTML.
    foreign: Cell<usize>,
    found: RefCell<Vec<(Mark, usize)>>,
}

impl TokenSink for Finder {
    type Handle = ();

    fn process_token(&self, token: Read, _line: u64) -> TokenSinkResult<()> {
        // An error comes before the token it is in.
        if matches!(token, Read::ParseError(_)) {
            return TokenSinkResult::Continue;
        }
        let pending = self.pending.take();
        let Read::TagToken(tag) = token else {
            return TokenSinkResult::Continue;
        };
        let opens = tag.kind == TagKind::StartTag;
        let mark = match (&*tag.name, opens) {
            ("head", true) => Some(Mark::Head),
            ("head", false) => Some(Mark::HeadEnd),
            ("body", true) => Some(Mark::Body),
            ("body", false) => Some(Mark::BodyEnd),
            ("link", true) if is_canonical(&tag) => Some(Mark::Canonical),
            _ => None,
        };
        self.found.borrow_mut().extend(mark.zip(pending));
        if matches!(&*tag.name, "svg" | "math") && !tag.self_closing {
            let open = self.foreign.get();
            self.foreign.set(if opens {
                open + 1
            } else {
                open.saturating_sub(1)
            });
        }
        raw_kind(&tag.name)
            .filter(|_| opens && self.foreign.get() == 0)
            .map_or(TokenSinkResult::Continue, TokenSinkResult::RawData)
    }
}
