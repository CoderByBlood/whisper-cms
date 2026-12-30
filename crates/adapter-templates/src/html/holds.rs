//! What the attributes of HTML hold.

use domain::html::{HtmxUse, htmx_use};

/// What an attribute holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Holds {
    Plain,
    Url,
    Srcset,
    Css,
    Script,
    /// What HTMX runs.
    Htmx,
}

/// Attributes that hold an address.
const URLS: [&str; 10] = [
    "href",
    "src",
    "action",
    "formaction",
    "cite",
    "poster",
    "data",
    "background",
    "ping",
    "xlink:href",
];

/// What the attribute `attribute` of the element `tag` holds.
pub(super) fn holds(tag: &str, attribute: &str) -> Holds {
    let animation = tag.starts_with("animate") || tag == "set";
    match htmx_use(attribute) {
        Some(HtmxUse::Code) => return Holds::Htmx,
        Some(HtmxUse::Address) => return Holds::Url,
        None => {}
    }
    if attribute.starts_with("on")
        || attribute == "srcdoc"
        || (animation && ["values", "to", "from", "by", "attributename"].contains(&attribute))
    {
        Holds::Script
    } else if attribute == "style" {
        Holds::Css
    } else if URLS.contains(&attribute) {
        Holds::Url
    } else if attribute == "srcset" || attribute == "imagesrcset" {
        Holds::Srcset
    } else {
        Holds::Plain
    }
}
