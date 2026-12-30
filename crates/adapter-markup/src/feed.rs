//! Finished feeds: whether one may be sent (specs/031-feeds research R11).

mod check;
mod places;
mod short;

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use domain::feed::FeedFormat;
use roxmltree::Node;

/// The namespace of Atom.
const ATOM: &str = "http://www.w3.org/2005/Atom";
/// The namespace of `content:encoded`.
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";

/// The namespace, or nothing, and the name of an element.
type Name<'a> = (&'a str, &'a str);

/// Reads feeds as strictly as the XML standard asks for, and the HTML in their texts as a browser does.
///
/// ```
/// use adapter_markup::Feeds;
/// use application::feeds::{FeedMarkup, FeedRule, FeedRules, Given};
/// use domain::address::Address;
/// use domain::configuration::BaseAddress;
/// use domain::feed::{FeedFormat, Identity};
/// use domain::html::PermittedHtml;
///
/// let site = BaseAddress::parse("https://example.com/")?;
/// let given = Given::new(Identity::of_address(&site, &Address::home()));
/// let permitted = PermittedHtml::built_in();
/// let rules = FeedRules { format: FeedFormat::Rss, given: &given, permitted: &permitted };
/// let fault = Feeds.check("<rss>".to_owned(), &rules).unwrap_err();
/// assert_eq!((fault.rule, fault.line), (FeedRule::Xml, 1));
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Feeds;

impl FeedMarkup for Feeds {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        check::check(&text, rules).map(|(entries, places)| CheckedFeed::new(text, entries, places))
    }

    fn check_rest(&self, rest: &str, rules: &FeedRules<'_>) -> Result<(), FeedFault> {
        check::check_rest(rest, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        places::places(feed, format)
    }
}

/// The name of `node`.
fn name<'a>(node: Node<'a, '_>) -> Name<'a> {
    let name = node.tag_name();
    (name.namespace().unwrap_or_default(), name.name())
}

/// The children of `node` with the name `wanted`.
fn children<'a, 'i: 'a>(
    node: Node<'a, 'i>,
    wanted: Name<'a>,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |child| child.is_element() && name(*child) == wanted)
}
